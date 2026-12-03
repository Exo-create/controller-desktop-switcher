//! Lecture passive des manettes sous Linux (evdev).

mod decode;
mod device;
mod hotplug;
pub mod sysfs;

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub use decode::{decode_events, RawEvent, EVENT_SIZE};
pub use device::{monotonic_ms, wait_readable, AbsInfo, PassiveDevice};
pub use hotplug::HotplugWatcher;
pub use sysfs::{SysfsInfo, UsbInfo};

use crate::codes;

/// Tout ce qu'on sait d'un nœud `/dev/input/eventN`.
#[derive(Debug, Clone)]
pub struct DeviceInfo {
    pub path: PathBuf,
    pub sysfs: SysfsInfo,
    pub is_virtual: bool,
    pub is_gamepad: bool,
    /// Lisible par l'utilisateur courant (droits suffisants).
    pub readable: bool,
    /// Propriété udev `ID_INPUT_JOYSTICK` (qui donne l'accès `uaccess`), si connue.
    pub udev_joystick: Option<bool>,
    /// Plages des axes, si le nœud a pu être ouvert.
    pub abs_info: Vec<AbsInfo>,
}

impl DeviceInfo {
    pub fn display_name(&self) -> String {
        self.sysfs.name.clone().unwrap_or_else(|| "(sans nom)".into())
    }

    /// Identité stable pour retrouver la même manette après un débranchement.
    pub fn identity(&self) -> DeviceIdentity {
        DeviceIdentity {
            name: self.sysfs.name.clone(),
            vendor: self.sysfs.vendor,
            product: self.sysfs.product,
            uniq: self.sysfs.uniq.clone(),
        }
    }

    pub fn event_number(&self) -> Option<u32> {
        event_number(&self.path)
    }
}

/// Identité utilisée pour la reconnexion automatique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceIdentity {
    pub name: Option<String>,
    pub vendor: u16,
    pub product: u16,
    pub uniq: Option<String>,
}

fn event_number(path: &Path) -> Option<u32> {
    path.file_name()?.to_str()?.strip_prefix("event")?.parse().ok()
}

/// Une manette se reconnaît à ses boutons de manette ou de joystick.
pub fn looks_like_gamepad(keys: &[u16]) -> bool {
    keys.iter().any(|&k| codes::is_gamepad_key(k))
}

/// Inspecte un nœud sans le capturer. Les infos d'identité viennent de sysfs et
/// sont disponibles même sans droit de lecture.
pub fn inspect(path: &Path) -> DeviceInfo {
    let n = event_number(path);
    let class_dir = PathBuf::from(format!("/sys/class/input/event{}", n.unwrap_or(u32::MAX)));
    let sysfs = sysfs::read_sysfs(&class_dir);
    let is_virtual = sysfs::is_virtual(&sysfs.canonical, sysfs.bustype);
    let is_gamepad = looks_like_gamepad(&sysfs.keys);

    let udev_joystick = fs::metadata(path).ok().and_then(|m| {
        let rdev = m.rdev();
        let props = sysfs::udev_properties(libc::major(rdev), libc::minor(rdev));
        (!props.is_empty()).then(|| props.iter().any(|(k, v)| k == "ID_INPUT_JOYSTICK" && v == "1"))
    });

    let (readable, abs_info) = match PassiveDevice::open(path) {
        Ok(dev) => {
            let abs = sysfs.abs.iter().filter_map(|&c| dev.abs_info(c).ok()).collect();
            (true, abs)
        }
        Err(_) => (false, Vec::new()),
    };

    DeviceInfo { path: path.to_path_buf(), sysfs, is_virtual, is_gamepad, readable, udev_joystick, abs_info }
}

/// Liste tous les nœuds `/dev/input/eventN`, triés par numéro.
pub fn enumerate() -> Vec<DeviceInfo> {
    let mut paths: Vec<PathBuf> = fs::read_dir("/dev/input")
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| event_number(p).is_some()).collect())
        .unwrap_or_default();
    paths.sort_by_key(|p| event_number(p));
    paths.iter().map(|p| inspect(p)).collect()
}

/// Résout ce que l'utilisateur a tapé : `/dev/input/event5`, `event5` ou `5`.
pub fn resolve_device_arg(arg: &str) -> PathBuf {
    if arg.starts_with('/') {
        PathBuf::from(arg)
    } else if arg.starts_with("event") {
        PathBuf::from("/dev/input").join(arg)
    } else {
        PathBuf::from(format!("/dev/input/event{arg}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_arg_forms() {
        assert_eq!(resolve_device_arg("5"), PathBuf::from("/dev/input/event5"));
        assert_eq!(resolve_device_arg("event12"), PathBuf::from("/dev/input/event12"));
        assert_eq!(resolve_device_arg("/dev/input/event3"), PathBuf::from("/dev/input/event3"));
    }

    #[test]
    fn event_numbers() {
        assert_eq!(event_number(Path::new("/dev/input/event17")), Some(17));
        assert_eq!(event_number(Path::new("/dev/input/js0")), None);
        assert_eq!(event_number(Path::new("/dev/input/by-id")), None);
    }

    #[test]
    fn gamepad_detection() {
        assert!(looks_like_gamepad(&[0x130, 0x13e]));
        assert!(looks_like_gamepad(&[0x120]));
        assert!(!looks_like_gamepad(&[0x110, 0x111, 0x112]));
        assert!(!looks_like_gamepad(&[]));
    }

    #[test]
    fn enumerate_without_dev_input_is_empty_not_panic() {
        // Dans l'environnement de test sans /dev/input, la liste est simplement vide.
        let list = enumerate();
        if !Path::new("/dev/input").exists() {
            assert!(list.is_empty());
        }
    }
}
