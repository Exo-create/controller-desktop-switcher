//! Informations lues dans sysfs et dans la base udev, sans ouvrir le périphérique.

use std::fs;
use std::path::{Path, PathBuf};

/// Décode un masque de capacités sysfs (`capabilities/key`, `capabilities/abs`) :
/// mots hexadécimaux séparés par des espaces, le plus significatif en premier,
/// chacun de `word_bits` bits (taille d'un `long` du noyau).
pub fn parse_bitmap(s: &str, word_bits: u32) -> Vec<u16> {
    let words: Vec<&str> = s.split_whitespace().collect();
    let mut codes = Vec::new();
    for (i, word) in words.iter().rev().enumerate() {
        let Ok(value) = u64::from_str_radix(word, 16) else { continue };
        for bit in 0..word_bits.min(64) {
            if value & (1u64 << bit) != 0 {
                let code = i as u64 * u64::from(word_bits) + u64::from(bit);
                if let Ok(code) = u16::try_from(code) {
                    codes.push(code);
                }
            }
        }
    }
    codes.sort_unstable();
    codes
}

/// Un périphérique est virtuel s'il est créé par logiciel (uinput : manette
/// virtuelle de Steam Input, InputPlumber…) plutôt que par un vrai matériel.
pub fn is_virtual(canonical_sysfs: &str, bustype: u16) -> bool {
    canonical_sysfs.contains("/devices/virtual/") || bustype == 0x06
}

fn read_trim(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn read_hex_u16(path: &Path) -> Option<u16> {
    read_trim(path).and_then(|s| u16::from_str_radix(&s, 16).ok())
}

/// Infos USB du périphérique physique (descripteurs du dongle ou de la manette).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsbInfo {
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial_present: bool,
    /// Chemin du port, par exemple `3-2` ou `1-4.1`.
    pub port: Option<String>,
    pub speed_mbps: Option<String>,
}

/// Infos sysfs d'un nœud `eventN`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SysfsInfo {
    pub name: Option<String>,
    pub phys: Option<String>,
    pub uniq: Option<String>,
    pub bustype: u16,
    pub vendor: u16,
    pub product: u16,
    pub version: u16,
    pub canonical: String,
    pub driver: Option<String>,
    pub keys: Vec<u16>,
    pub abs: Vec<u16>,
    pub usb: Option<UsbInfo>,
}

fn driver_of(dir: &Path) -> Option<String> {
    fs::canonicalize(dir.join("driver"))
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
}

/// Remonte l'arborescence jusqu'au périphérique USB (dossier contenant `idVendor`).
fn find_usb(start: &Path) -> Option<UsbInfo> {
    let mut dir = Some(start);
    while let Some(d) = dir {
        if d.join("idVendor").exists() {
            return Some(UsbInfo {
                manufacturer: read_trim(&d.join("manufacturer")),
                product: read_trim(&d.join("product")),
                serial_present: d.join("serial").exists(),
                port: d.file_name().map(|n| n.to_string_lossy().into_owned()),
                speed_mbps: read_trim(&d.join("speed")),
            });
        }
        if d == Path::new("/sys/devices") {
            break;
        }
        dir = d.parent();
    }
    None
}

/// Lit les infos du nœud `/sys/class/input/<event>`.
pub fn read_sysfs(class_dir: &Path) -> SysfsInfo {
    let dev = class_dir.join("device");
    let canonical = fs::canonicalize(class_dir).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let word_bits = usize::BITS;
    let parent = fs::canonicalize(dev.join("device")).ok();
    SysfsInfo {
        name: read_trim(&dev.join("name")),
        phys: read_trim(&dev.join("phys")),
        uniq: read_trim(&dev.join("uniq")),
        bustype: read_hex_u16(&dev.join("id/bustype")).unwrap_or(0),
        vendor: read_hex_u16(&dev.join("id/vendor")).unwrap_or(0),
        product: read_hex_u16(&dev.join("id/product")).unwrap_or(0),
        version: read_hex_u16(&dev.join("id/version")).unwrap_or(0),
        driver: parent.as_deref().and_then(driver_of),
        keys: read_trim(&dev.join("capabilities/key")).map(|s| parse_bitmap(&s, word_bits)).unwrap_or_default(),
        abs: read_trim(&dev.join("capabilities/abs")).map(|s| parse_bitmap(&s, word_bits)).unwrap_or_default(),
        usb: parent.as_deref().and_then(find_usb),
        canonical,
    }
}

/// Propriétés udev (`E:CLE=valeur`) d'un nœud de caractères, si udev les a enregistrées.
pub fn udev_properties(major: u32, minor: u32) -> Vec<(String, String)> {
    let path = PathBuf::from(format!("/run/udev/data/c{major}:{minor}"));
    parse_udev_data(&fs::read_to_string(path).unwrap_or_default())
}

pub fn parse_udev_data(content: &str) -> Vec<(String, String)> {
    content
        .lines()
        .filter_map(|l| l.strip_prefix("E:"))
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitmap_xbox_like_keys() {
        // Mots de 64 bits, le plus significatif en premier : mot 4 = codes 0x100..0x13f, mot 2 = codes 128..191.
        let low = (0x30..=0x3eu64).fold(0u64, |acc, b| acc | (1 << b));
        let s = format!("{:x} 0 {:x} 0 0", low, 1u64 << (167 - 128));
        let codes = parse_bitmap(&s, 64);
        assert!(codes.contains(&167));
        assert!(codes.contains(&0x13e));
        assert!(codes.contains(&0x130));
        assert_eq!(codes.len(), 1 + 15);
    }

    #[test]
    fn bitmap_32_bit_words() {
        assert_eq!(parse_bitmap("1 80000000", 32), vec![31, 32]);
        assert_eq!(parse_bitmap("", 64), Vec::<u16>::new());
        assert_eq!(parse_bitmap("zz 3", 64), vec![0, 1]);
    }

    #[test]
    fn bitmap_abs_triggers() {
        // ABS_X, ABS_Y, ABS_Z, ABS_RX, ABS_RY, ABS_RZ, ABS_HAT0X, ABS_HAT0Y = 0x3003f
        assert_eq!(parse_bitmap("3003f", 64), vec![0, 1, 2, 3, 4, 5, 0x10, 0x11]);
    }

    #[test]
    fn virtual_device_is_flagged() {
        let steam = "/sys/devices/virtual/input/input42/event21";
        let real = "/sys/devices/pci0000:00/0000:00:14.0/usb3/3-2/3-2:1.0/input/input23/event19";
        assert!(is_virtual(steam, 0x03));
        assert!(!is_virtual(real, 0x03));
        assert!(is_virtual(real, 0x06));
    }

    #[test]
    fn udev_data_parsing() {
        let data = "I:123\nE:ID_INPUT=1\nE:ID_INPUT_JOYSTICK=1\nG:uaccess\nE:ID_BUS=usb\n";
        let props = parse_udev_data(data);
        assert!(props.contains(&("ID_INPUT_JOYSTICK".into(), "1".into())));
        assert!(props.contains(&("ID_BUS".into(), "usb".into())));
        assert_eq!(props.len(), 3);
    }
}
