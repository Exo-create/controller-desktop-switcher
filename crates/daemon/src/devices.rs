//! Manettes suivies par le service : sélection, ouverture passive, gestes.

use std::io;
use std::path::PathBuf;

use config::Config;
use gestures::evdev::{EvdevAdapter, EvdevEvent};
use gestures::{Engine, Input, Output};
use input::codes::bus_name;
use input::linux::{DeviceInfo, PassiveDevice};

/// Pourquoi une manette n'est pas suivie (`None` = elle doit l'être).
pub fn exclusion(d: &DeviceInfo, cfg: &Config) -> Option<String> {
    if !d.is_gamepad {
        return Some("not a controller".into());
    }
    if !cfg.allows_device(d.sysfs.vendor, d.sysfs.product, d.is_virtual) {
        return Some(if d.is_virtual && cfg.ignore_virtual {
            "virtual controller (Steam Input...) ignored".into()
        } else {
            "not in [controllers] only".into()
        });
    }
    if !d.readable {
        return Some("unreadable: missing permissions (see \"cds-probe info\")".into());
    }
    None
}

/// Manettes à ouvrir lors d'un nouvel examen, et celles écartées avec leur raison.
pub fn plan_rescan<'a>(open: &[PathBuf], found: &'a [DeviceInfo], cfg: &Config) -> (Vec<&'a DeviceInfo>, Vec<(&'a DeviceInfo, String)>) {
    let mut to_open = Vec::new();
    let mut skipped = Vec::new();
    for d in found {
        if open.contains(&d.path) {
            continue;
        }
        match exclusion(d, cfg) {
            None => to_open.push(d),
            Some(why) if d.is_gamepad => skipped.push((d, why)),
            Some(_) => {}
        }
    }
    (to_open, skipped)
}

pub fn short_name(d: &DeviceInfo) -> String {
    format!(
        "{} [{:04x}:{:04x}, {}]",
        d.display_name(),
        d.sysfs.vendor,
        d.sysfs.product,
        d.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    )
}

/// Une manette ouverte en lecture seule, avec son propre moteur de gestes.
pub struct Slot {
    pub info: DeviceInfo,
    pub dev: PassiveDevice,
    adapter: EvdevAdapter,
    engine: Engine,
}

impl Slot {
    /// Ouvre la manette et prépare son moteur. Renvoie aussi les remarques à journaliser.
    pub fn open(info: &DeviceInfo, cfg: &Config) -> Result<(Slot, Vec<String>), String> {
        let dev = PassiveDevice::open(&info.path).map_err(|e| format!("cannot open: {e}"))?;
        Self::build(info, dev, cfg)
    }

    /// Prépare une manette déjà ouverte (utilisé aussi par les tests, avec un tube).
    pub fn build(info: &DeviceInfo, dev: PassiveDevice, cfg: &Config) -> Result<(Slot, Vec<String>), String> {
        match dev.is_read_only() {
            Ok(true) => {}
            _ => return Err("could not confirm read-only access: controller skipped for safety".into()),
        }
        let mut notes = Vec::new();
        let keys = &info.sysfs.keys;
        let abs = &info.sysfs.abs;
        for s in cfg.shortcuts.iter().filter(|s| cfg.is_active(s)) {
            if !s.gesture.targets().iter().all(|t| t.available(keys, abs)) {
                notes.push(format!("shortcut not available on this controller: {} (button not reported)", s.gesture.describe()));
            }
        }
        let (e1, e2) = cfg.emergency;
        let emergency = if e1.available(keys, abs) && e2.available(keys, abs) {
            Some(cfg.emergency_ids())
        } else {
            notes.push(format!("emergency combo not available on this controller ({} + {})", e1.name(), e2.name()));
            None
        };
        let axes: Vec<(u16, Option<(i32, i32)>)> = cfg
            .trigger_axes()
            .into_iter()
            .map(|c| (c, info.abs_info.iter().find(|a| a.code == c).map(|a| (a.min, a.max))))
            .collect();
        let engine = Engine::new(cfg.engine.clone(), &cfg.bindings(), emergency);
        notes.insert(0, format!("{} connection, {} driver", bus_name(info.sysfs.bustype), info.sysfs.driver.as_deref().unwrap_or("?")));
        Ok((Slot { info: info.clone(), dev, adapter: EvdevAdapter::new(&axes), engine }, notes))
    }

    /// Lit les événements disponibles. Erreur `ENODEV` : manette débranchée.
    pub fn read(&mut self, now: u64) -> io::Result<Vec<Output>> {
        let raw = self.dev.read_events()?;
        let events: Vec<EvdevEvent> =
            raw.iter().map(|e| EvdevEvent { time_ms: e.time_ms(), type_: e.type_, code: e.code, value: e.value }).collect();
        let mut out = Vec::new();
        for input in self.adapter.convert(&events, now) {
            out.extend(self.engine.feed(input));
        }
        Ok(out)
    }

    pub fn tick(&mut self, now: u64) -> Vec<Output> {
        self.engine.tick(now)
    }

    pub fn next_deadline(&self) -> Option<u64> {
        self.engine.next_deadline()
    }

    /// Débranchement : gestes en cours annulés.
    pub fn disconnect(&mut self, now: u64) -> Vec<Output> {
        self.adapter.reset();
        self.engine.feed(Input::Disconnect { t_ms: now })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use input::linux::SysfsInfo;

    fn device(n: u32, vid: u16, pid: u16, gamepad: bool, virt: bool, readable: bool) -> DeviceInfo {
        DeviceInfo {
            path: PathBuf::from(format!("/dev/input/event{n}")),
            sysfs: SysfsInfo { vendor: vid, product: pid, name: Some(format!("dev{n}")), ..Default::default() },
            is_virtual: virt,
            is_gamepad: gamepad,
            readable,
            udev_joystick: Some(true),
            abs_info: vec![],
        }
    }

    #[test]
    fn hotplug_rescan_picks_new_device() {
        let cfg = Config::from_toml("").unwrap();
        let found = vec![
            device(5, 0x046d, 0xc33f, false, false, true),  // clavier
            device(19, 0x045e, 0x028e, true, false, true),  // Mamba
            device(20, 0x045e, 0x0b12, true, false, true),  // Xbox
            device(21, 0x28de, 0x11ff, true, true, true),   // manette virtuelle Steam
            device(22, 0x054c, 0x0ce6, true, false, false), // manette illisible
        ];
        let open = vec![PathBuf::from("/dev/input/event20")];
        let (to_open, skipped) = plan_rescan(&open, &found, &cfg);
        assert_eq!(to_open.iter().map(|d| d.path.clone()).collect::<Vec<_>>(), vec![PathBuf::from("/dev/input/event19")]);
        let reasons: Vec<&str> = skipped.iter().map(|(_, r)| r.as_str()).collect();
        assert_eq!(skipped.len(), 2, "the keyboard is not listed: {reasons:?}");
        assert!(reasons[0].contains("virtual"));
        assert!(reasons[1].contains("permissions"));
    }

    #[test]
    fn only_list_restricts_devices() {
        let cfg = Config::from_toml("[controllers]\nonly = [\"045e:0b12\"]").unwrap();
        let mamba = device(19, 0x045e, 0x028e, true, false, true);
        assert!(exclusion(&mamba, &cfg).unwrap().contains("only"));
        let xbox = device(20, 0x045e, 0x0b12, true, false, true);
        assert_eq!(exclusion(&xbox, &cfg), None);
    }

    fn pipe() -> (std::fs::File, std::fs::File) {
        use std::os::fd::FromRawFd;
        let mut fds = [0; 2];
        // SAFETY: pipe2 remplit deux descripteurs valides.
        assert_eq!(unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) }, 0);
        unsafe { (std::fs::File::from_raw_fd(fds[0]), std::fs::File::from_raw_fd(fds[1])) }
    }

    fn event_bytes(ms: i64, type_: u16, code: u16, value: i32) -> Vec<u8> {
        // SAFETY: input_event est un type C simple ; on copie ses octets (flux simulé dans un tube).
        let mut ev: libc::input_event = unsafe { std::mem::zeroed() };
        ev.time.tv_sec = (ms / 1000) as _;
        ev.time.tv_usec = ((ms % 1000) * 1000) as _;
        ev.type_ = type_;
        ev.code = code;
        ev.value = value;
        unsafe { std::slice::from_raw_parts((&ev as *const libc::input_event).cast::<u8>(), std::mem::size_of::<libc::input_event>()) }.to_vec()
    }

    #[test]
    fn evdev_stream_to_logged_test_action() {
        use crate::queue::{ActionQueue, Executor, Request};
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        let cfg = config::Config::defaults();
        let mut info = device(20, 0x045e, 0x0b12, true, false, true);
        info.sysfs.keys = vec![0x13a, 0x13b, 0x13d, 0x13e, 167];
        let (r, mut w) = pipe();
        let (mut slot, notes) = Slot::build(&info, PassiveDevice::from_file(r, info.path.clone()), &cfg).unwrap();
        assert!(notes.iter().all(|n| !n.contains("not available")), "{notes:?}");

        // Double clic R3 réel : appui, relâchement 60 ms plus tard, second appui à 150 ms, relâchement à 210 ms.
        for (ms, v) in [(0, 1), (60, 0), (150, 1), (210, 0)] {
            w.write_all(&event_bytes(1_000 + ms, 1, 0x13e, v)).unwrap();
            w.write_all(&event_bytes(1_000 + ms, 0, 0, 0)).unwrap();
        }
        let outs = slot.read(5_000).unwrap();
        assert_eq!(outs, vec![gestures::Output::Gesture { binding: gestures::BindingId(0), t_ms: 5_000 }]);

        struct Never;
        impl Executor for Never {
            fn run(&mut self, _: &config::Action) -> Result<String, String> {
                panic!("dry-run must not execute anything");
            }
        }
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&lines);
        let (q, handle) = ActionQueue::start(config::Mode::DryRun, Box::new(Never), Arc::new(move |l: &str| sink.lock().unwrap().push(l.into())));
        let s = cfg.shortcuts[0];
        q.submit(Request { action: s.action, label: cfg.describe_action(&s.action), origin: format!("{} (Xbox)", s.gesture.describe()) });
        drop(q);
        handle.join().unwrap();
        assert_eq!(*lines.lock().unwrap(), vec!["[DRY-RUN] double click BTN_THUMBR (Xbox) → next workspace: not executed".to_string()]);

        // Débranchement : la lecture le signale, les gestes en cours sont annulés.
        w.write_all(&event_bytes(9_000, 1, 0x13e, 1)).unwrap();
        drop(w);
        assert!(slot.read(9_000).unwrap().is_empty());
        let err = slot.read(9_100).unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::ENODEV));
        assert!(slot.disconnect(9_100).is_empty());
    }

    #[test]
    fn missing_node_cannot_be_opened() {
        let cfg = Config::from_toml("").unwrap();
        let d = device(999, 0x045e, 0x0b12, true, false, true);
        assert!(Slot::open(&d, &cfg).is_err());
    }
}
