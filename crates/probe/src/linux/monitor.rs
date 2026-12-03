//! Affichage en direct des événements, avec reconnexion automatique.

use std::io;
use std::thread::sleep;
use std::time::Duration;

use input::codes::{abs_name, EV_ABS, EV_KEY, EV_SYN, SYN_DROPPED};
use input::linux::{enumerate, monotonic_ms, wait_readable, AbsInfo, DeviceIdentity, DeviceInfo, PassiveDevice, RawEvent};

use super::describe::key_label;

/// Ouvre en lecture seule et le vérifie auprès du noyau.
pub fn open_checked(d: &DeviceInfo) -> Result<PassiveDevice, String> {
    let dev = PassiveDevice::open(&d.path).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => format!(
            "permission denied on {}. Run \"cds-probe info {}\" to diagnose permissions.",
            d.path.display(),
            d.path.display()
        ),
        _ => format!("cannot open {}: {e}", d.path.display()),
    })?;
    match dev.is_read_only() {
        Ok(true) => Ok(dev),
        Ok(false) => Err("the device is not opened read-only: stopping for safety.".into()),
        Err(e) => Err(format!("cannot check how the device was opened: {e}")),
    }
}

pub fn is_unplugged(e: &io::Error) -> bool {
    e.raw_os_error() == Some(libc::ENODEV)
}

/// Attend que la même manette réapparaisse (scrute toutes les 500 ms, seulement pendant la déconnexion).
pub fn wait_reconnect(identity: &DeviceIdentity) -> (DeviceInfo, PassiveDevice) {
    loop {
        sleep(Duration::from_millis(500));
        for d in enumerate() {
            if &d.identity() == identity && d.readable {
                if let Ok(dev) = open_checked(&d) {
                    return (d, dev);
                }
            }
        }
    }
}

/// Une ligne lisible par événement, ou `None` pour les événements sans intérêt (SYN, MSC).
pub fn format_event(e: &RawEvent, ranges: &[AbsInfo]) -> Option<String> {
    match e.type_ {
        EV_KEY => {
            let what = match e.value {
                0 => "released",
                1 => "PRESSED",
                _ => "repeat",
            };
            Some(format!("button {:<42} {what}", key_label(e.code)))
        }
        EV_ABS => {
            let pct = ranges
                .iter()
                .find(|r| r.code == e.code)
                .filter(|r| r.max > r.min)
                .map(|r| format!(" ({:>3} %)", ((i64::from(e.value) - i64::from(r.min)) * 100 / (i64::from(r.max) - i64::from(r.min)))))
                .unwrap_or_default();
            Some(format!("axis   {:<42} {}{pct}", abs_name(e.code), e.value))
        }
        EV_SYN if e.code == SYN_DROPPED => Some("[!] events dropped by the kernel (buffer full): state resynchronised".into()),
        _ => None,
    }
}

pub fn run(d: &DeviceInfo) -> Result<(), String> {
    let mut info = d.clone();
    let mut dev = open_checked(&info)?;
    println!("Reading {} — {} (read-only confirmed, never grabbed).", info.path.display(), info.display_name());
    println!("Press some buttons. Ctrl+C to quit.\n");
    let t0 = monotonic_ms();
    loop {
        wait_readable(&[dev.fd()], -1).map_err(|e| e.to_string())?;
        match dev.read_events() {
            Ok(events) => {
                let now = monotonic_ms();
                for e in events {
                    if let Some(line) = format_event(&e, &info.abs_info) {
                        println!("{:>9.3} s  {line}", (now - t0) as f64 / 1000.0);
                    }
                }
            }
            Err(e) if is_unplugged(&e) => {
                println!("\n[!] Controller disconnected. Waiting for it to come back (Ctrl+C to quit)...");
                let identity = info.identity();
                (info, dev) = wait_reconnect(&identity);
                println!("[ok] Controller reconnected: {}\n", info.path.display());
            }
            Err(e) => return Err(format!("cannot read: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(type_: u16, code: u16, value: i32) -> RawEvent {
        RawEvent { sec: 0, usec: 0, type_, code, value }
    }

    #[test]
    fn formats_buttons_axes_and_drops() {
        let ranges = [AbsInfo { code: 5, value: 0, min: 0, max: 255, fuzz: 0, flat: 0, resolution: 0 }];
        let l = format_event(&ev(EV_KEY, 0x13e, 1), &ranges).unwrap();
        assert!(l.contains("BTN_THUMBR") && l.contains("PRESSED"), "{l}");
        let l = format_event(&ev(EV_ABS, 5, 255), &ranges).unwrap();
        assert!(l.contains("ABS_RZ") && l.contains("100 %"), "{l}");
        assert!(format_event(&ev(EV_SYN, 0, 0), &ranges).is_none());
        assert!(format_event(&ev(EV_SYN, SYN_DROPPED, 0), &ranges).unwrap().contains("dropped"));
        assert!(format_event(&ev(4, 4, 9), &ranges).is_none());
    }

    #[test]
    fn unplug_detection() {
        assert!(is_unplugged(&io::Error::from_raw_os_error(libc::ENODEV)));
        assert!(!is_unplugged(&io::Error::from_raw_os_error(libc::EIO)));
    }
}
