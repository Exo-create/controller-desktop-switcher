//! Affichage des informations d'un périphérique.

use input::codes::{abs_name, bus_name, key_name};
use input::linux::DeviceInfo;

use super::procfs;

/// Nom habituel d'un code sur une manette de type Xbox, à titre indicatif.
/// Ce n'est pas une garantie : seule l'identification (`identify`) fait foi.
pub fn usual_label(code: u16) -> Option<&'static str> {
    Some(match code {
        0x130 => "usually A",
        0x131 => "usually B",
        0x133 => "X on xpad, Triangle on PlayStation",
        0x134 => "Y on xpad, Square on PlayStation",
        0x136 => "usually LB",
        0x137 => "usually RB",
        0x138 => "digital LT",
        0x139 => "digital RT",
        0x13a => "usually View / Select",
        0x13b => "usually Menu / Start",
        0x13c => "usually Xbox / Guide",
        0x13d => "usually L3",
        0x13e => "usually R3",
        167 => "Share on xpad, Xbox Series controllers",
        _ => return None,
    })
}

pub fn usual_abs_label(code: u16) -> Option<&'static str> {
    Some(match code {
        0x00 | 0x01 => "usually left stick",
        0x03 | 0x04 => "usually right stick",
        0x02 => "usually LT (xpad)",
        0x05 => "usually RT (xpad)",
        0x09 => "trigger (GAS)",
        0x0a => "trigger (BRAKE)",
        0x10 | 0x11 => "d-pad",
        _ => return None,
    })
}

pub fn key_label(code: u16) -> String {
    match usual_label(code) {
        Some(l) => format!("{} ({l})", key_name(code)),
        None => key_name(code),
    }
}

fn kind(d: &DeviceInfo) -> &'static str {
    match (d.is_gamepad, d.is_virtual) {
        (true, true) => "VIRTUAL controller",
        (true, false) => "controller",
        (false, _) => "other",
    }
}

pub fn print_list(devices: &[DeviceInfo], all: bool) {
    let shown: Vec<&DeviceInfo> = devices.iter().filter(|d| all || d.is_gamepad).collect();
    if devices.is_empty() {
        println!("No device in /dev/input.");
        return;
    }
    if shown.is_empty() {
        println!("No controller found. Plug one in and try again. \"cds-probe list --all\" shows every device.");
        return;
    }
    println!("{:<9} {:<9} {:<10} {:<12} {:<19} NAME", "NODE", "VID:PID", "BUS", "DRIVER", "TYPE");
    for d in shown {
        let node = d.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let flags = if d.readable { "" } else { "  [unreadable: see info]" };
        println!(
            "{:<9} {:04x}:{:04x} {:<10} {:<12} {:<19} {}{}",
            node,
            d.sysfs.vendor,
            d.sysfs.product,
            bus_name(d.sysfs.bustype),
            d.sysfs.driver.as_deref().unwrap_or("?"),
            kind(d),
            d.display_name(),
            flags
        );
    }
    if devices.iter().any(|d| d.is_gamepad && d.is_virtual) {
        println!("\nA VIRTUAL controller is created by software (often Steam Input). It is ignored by default so that presses are not counted twice.");
    }
}

/// Les chemins USB sont utiles et anonymes ; les autres (Bluetooth) contiennent
/// une adresse matérielle et sont masqués.
pub fn masked_phys(phys: Option<&str>) -> String {
    match phys {
        None => "-".into(),
        Some(p) if p.starts_with("usb-") => p.to_string(),
        Some(_) => "(hidden: contains a hardware address)".into(),
    }
}

pub fn info_text(d: &DeviceInfo) -> String {
    let mut s = String::new();
    let mut line = |l: String| {
        s.push_str(&l);
        s.push('\n');
    };
    let sy = &d.sysfs;
    line(format!("Device           : {}", d.path.display()));
    line(format!("Name (driver)    : {}", d.display_name()));
    line(format!("Type             : {}", kind(d)));
    line(format!("VID:PID          : {:04x}:{:04x}  (version {:04x})", sy.vendor, sy.product, sy.version));
    line(format!("Connection       : {}", bus_name(sy.bustype)));
    line(format!("Kernel driver    : {}", sy.driver.as_deref().unwrap_or("unknown")));
    if let Some(usb) = &sy.usb {
        line(format!("USB maker        : {}", usb.manufacturer.as_deref().unwrap_or("not provided by the device")));
        line(format!("USB product      : {}", usb.product.as_deref().unwrap_or("not provided")));
        line(format!("USB port         : {}", usb.port.as_deref().unwrap_or("?")));
        if let Some(speed) = &usb.speed_mbps {
            line(format!("USB speed        : {speed} Mbit/s"));
        }
    }
    line(format!("phys             : {}", masked_phys(sy.phys.as_deref())));
    line(format!("Unique id        : {}", if sy.uniq.is_some() { "present (hidden)" } else { "none" }));
    line(format!("sysfs path       : {}", sy.canonical));
    line(format!("Virtual          : {}", if d.is_virtual { "YES (created by software)" } else { "no" }));
    line(format!(
        "Marked joystick  : {}",
        match d.udev_joystick {
            Some(true) => "yes (automatic \"uaccess\" permission)",
            Some(false) => "NO (udev does not see it as a controller)",
            None => "unknown (udev database not readable)",
        }
    ));
    line(format!("Readable         : {}", if d.readable { "yes" } else { "NO" }));
    if !d.readable {
        line(format!("  -> Missing permissions. Check with: getfacl {}", d.path.display()));
        line("     If the controller is not marked as a joystick, a udev rule limited to its VID:PID will be offered.".into());
        line("     Do not add your account to the \"input\" group: that would also give access to the keyboard.".into());
    }
    if d.sysfs.vendor == 0x045e && d.sysfs.product == 0x028e {
        line("Note             : 045e:028e is the Xbox 360 controller id. Many third-party controllers and 2.4 GHz dongles".into());
        line("                   use it in XInput mode: it is not necessarily a Microsoft controller.".into());
    }

    line(String::new());
    line(format!("Reported buttons ({}):", sy.keys.len()));
    for &k in &sy.keys {
        line(format!("  {:>5}  {}", format!("0x{k:03x}"), key_label(k)));
    }
    line(format!("Reported axes ({}):", sy.abs.len()));
    for &a in &sy.abs {
        let range = d
            .abs_info
            .iter()
            .find(|i| i.code == a)
            .map(|i| format!("  range {} to {}, rest {}, dead zone {}", i.min, i.max, i.value, i.flat))
            .unwrap_or_default();
        let label = usual_abs_label(a).map(|l| format!(" ({l})")).unwrap_or_default();
        line(format!("  {:>5}  {}{}{}", format!("0x{a:02x}"), abs_name(a), label, range));
    }
    let holders = procfs::holders(&d.path);
    line(String::new());
    if holders.is_empty() {
        line("Other programs reading this controller: none visible".into());
    } else {
        let list: Vec<String> = holders.iter().map(|h| format!("{} (pid {})", h.command, h.pid)).collect();
        line(format!("Other programs reading this controller: {}", list.join(", ")));
    }
    line("Names in brackets are only hints; \"cds-probe identify\" gives the real mapping.".into());
    s
}

pub fn print_info(d: &DeviceInfo) {
    print!("{}", info_text(d));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(key_label(0x13e), "BTN_THUMBR (usually R3)");
        assert_eq!(key_label(0x2c4), "BTN_TRIGGER_HAPPY5");
        assert!(usual_abs_label(0x05).is_some());
        assert!(usual_abs_label(0x30).is_none());
    }

    #[test]
    fn hardware_addresses_are_masked() {
        assert_eq!(masked_phys(Some("usb-0000:00:14.0-2/input0")), "usb-0000:00:14.0-2/input0");
        assert!(masked_phys(Some("a4:c3:f0:11:22:33")).contains("hidden"));
        assert_eq!(masked_phys(None), "-");
    }
}
