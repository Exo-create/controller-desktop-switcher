//! Noms des codes evdev (linux/input-event-codes.h).
//!
//! Ces noms décrivent ce que le pilote annonce, pas la position physique du
//! bouton : selon le pilote, le même code peut correspondre à des boutons
//! différents. Seule la calibration fait foi.

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_ABS: u16 = 0x03;
pub const EV_MSC: u16 = 0x04;
pub const SYN_DROPPED: u16 = 3;

pub const BTN_SOUTH: u16 = 0x130;
pub const BTN_EAST: u16 = 0x131;
pub const BTN_NORTH: u16 = 0x133;
pub const BTN_WEST: u16 = 0x134;
pub const BTN_TL: u16 = 0x136;
pub const BTN_TR: u16 = 0x137;
pub const BTN_SELECT: u16 = 0x13a;
pub const BTN_START: u16 = 0x13b;
pub const BTN_MODE: u16 = 0x13c;
pub const BTN_THUMBL: u16 = 0x13d;
pub const BTN_THUMBR: u16 = 0x13e;
pub const KEY_RECORD: u16 = 167;

pub const ABS_Z: u16 = 0x02;
pub const ABS_RZ: u16 = 0x05;
pub const ABS_GAS: u16 = 0x09;
pub const ABS_BRAKE: u16 = 0x0a;

const KEY_NAMES: &[(u16, &str)] = &[
    (113, "KEY_MUTE"),
    (114, "KEY_VOLUMEDOWN"),
    (115, "KEY_VOLUMEUP"),
    (116, "KEY_POWER"),
    (139, "KEY_MENU"),
    (158, "KEY_BACK"),
    (167, "KEY_RECORD"),
    (172, "KEY_HOMEPAGE"),
    (0x110, "BTN_LEFT"),
    (0x111, "BTN_RIGHT"),
    (0x112, "BTN_MIDDLE"),
    (0x120, "BTN_TRIGGER"),
    (0x121, "BTN_THUMB"),
    (0x122, "BTN_THUMB2"),
    (0x123, "BTN_TOP"),
    (0x124, "BTN_TOP2"),
    (0x125, "BTN_PINKIE"),
    (0x126, "BTN_BASE"),
    (0x127, "BTN_BASE2"),
    (0x128, "BTN_BASE3"),
    (0x129, "BTN_BASE4"),
    (0x12a, "BTN_BASE5"),
    (0x12b, "BTN_BASE6"),
    (0x12f, "BTN_DEAD"),
    (0x130, "BTN_SOUTH"),
    (0x131, "BTN_EAST"),
    (0x132, "BTN_C"),
    (0x133, "BTN_NORTH"),
    (0x134, "BTN_WEST"),
    (0x135, "BTN_Z"),
    (0x136, "BTN_TL"),
    (0x137, "BTN_TR"),
    (0x138, "BTN_TL2"),
    (0x139, "BTN_TR2"),
    (0x13a, "BTN_SELECT"),
    (0x13b, "BTN_START"),
    (0x13c, "BTN_MODE"),
    (0x13d, "BTN_THUMBL"),
    (0x13e, "BTN_THUMBR"),
    (0x145, "BTN_TOOL_FINGER"),
    (0x14a, "BTN_TOUCH"),
    (0x220, "BTN_DPAD_UP"),
    (0x221, "BTN_DPAD_DOWN"),
    (0x222, "BTN_DPAD_LEFT"),
    (0x223, "BTN_DPAD_RIGHT"),
];

/// Alias acceptés en saisie (noms historiques).
const KEY_ALIASES: &[(&str, u16)] = &[
    ("BTN_A", 0x130),
    ("BTN_B", 0x131),
    ("BTN_X", 0x133),
    ("BTN_Y", 0x134),
    ("BTN_GAMEPAD", 0x130),
    ("BTN_JOYSTICK", 0x120),
];

const ABS_NAMES: &[(u16, &str)] = &[
    (0x00, "ABS_X"),
    (0x01, "ABS_Y"),
    (0x02, "ABS_Z"),
    (0x03, "ABS_RX"),
    (0x04, "ABS_RY"),
    (0x05, "ABS_RZ"),
    (0x06, "ABS_THROTTLE"),
    (0x07, "ABS_RUDDER"),
    (0x08, "ABS_WHEEL"),
    (0x09, "ABS_GAS"),
    (0x0a, "ABS_BRAKE"),
    (0x10, "ABS_HAT0X"),
    (0x11, "ABS_HAT0Y"),
    (0x12, "ABS_HAT1X"),
    (0x13, "ABS_HAT1Y"),
    (0x14, "ABS_HAT2X"),
    (0x15, "ABS_HAT2Y"),
    (0x16, "ABS_HAT3X"),
    (0x17, "ABS_HAT3Y"),
    (0x18, "ABS_PRESSURE"),
    (0x19, "ABS_DISTANCE"),
    (0x1a, "ABS_TILT_X"),
    (0x1b, "ABS_TILT_Y"),
    (0x1c, "ABS_TOOL_WIDTH"),
    (0x20, "ABS_VOLUME"),
    (0x28, "ABS_MISC"),
    (0x2f, "ABS_MT_SLOT"),
    (0x35, "ABS_MT_POSITION_X"),
    (0x36, "ABS_MT_POSITION_Y"),
];

const TRIGGER_HAPPY_FIRST: u16 = 0x2c0;
const TRIGGER_HAPPY_LAST: u16 = 0x2e7;

/// Nom d'un code de type EV_KEY. Les codes inconnus sont affichés en hexadécimal.
pub fn key_name(code: u16) -> String {
    if let Some((_, n)) = KEY_NAMES.iter().find(|(c, _)| *c == code) {
        return (*n).to_string();
    }
    if (TRIGGER_HAPPY_FIRST..=TRIGGER_HAPPY_LAST).contains(&code) {
        return format!("BTN_TRIGGER_HAPPY{}", code - TRIGGER_HAPPY_FIRST + 1);
    }
    format!("KEY_0x{code:03x}")
}

/// Nom d'un code de type EV_ABS.
pub fn abs_name(code: u16) -> String {
    ABS_NAMES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| (*n).to_string())
        .unwrap_or_else(|| format!("ABS_0x{code:02x}"))
}

fn parse_number(s: &str) -> Option<u16> {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u16::from_str_radix(hex, 16).ok()
    } else {
        s.parse().ok()
    }
}

/// Lit un code EV_KEY : nom (`BTN_THUMBR`, `BTN_A`, `KEY_RECORD`,
/// `BTN_TRIGGER_HAPPY5`, `KEY_0x2c4`), ou nombre (`318`, `0x13e`).
pub fn parse_key_code(s: &str) -> Option<u16> {
    let s = s.trim();
    let upper = s.to_ascii_uppercase();
    if let Some((c, _)) = KEY_NAMES.iter().find(|(_, n)| *n == upper) {
        return Some(*c);
    }
    if let Some((_, c)) = KEY_ALIASES.iter().find(|(n, _)| *n == upper) {
        return Some(*c);
    }
    if let Some(n) = upper.strip_prefix("BTN_TRIGGER_HAPPY") {
        let n: u16 = n.parse().ok()?;
        let code = TRIGGER_HAPPY_FIRST.checked_add(n.checked_sub(1)?)?;
        return (code <= TRIGGER_HAPPY_LAST).then_some(code);
    }
    if let Some(hex) = upper.strip_prefix("KEY_0X") {
        return u16::from_str_radix(hex, 16).ok();
    }
    parse_number(s)
}

/// Lit un code EV_ABS : nom (`ABS_Z`) ou nombre.
pub fn parse_abs_code(s: &str) -> Option<u16> {
    let upper = s.trim().to_ascii_uppercase();
    if let Some((c, _)) = ABS_NAMES.iter().find(|(_, n)| *n == upper) {
        return Some(*c);
    }
    if let Some(hex) = upper.strip_prefix("ABS_0X") {
        return u16::from_str_radix(hex, 16).ok();
    }
    parse_number(s.trim())
}

/// Nom lisible du type de bus (`input_id.bustype`).
pub fn bus_name(bustype: u16) -> &'static str {
    match bustype {
        0x03 => "USB",
        0x05 => "Bluetooth",
        0x06 => "virtual",
        0x11 => "i8042",
        0x18 => "I2C",
        0x19 => "built-in",
        _ => "other",
    }
}

/// Codes qui identifient une manette ou un joystick.
pub fn is_gamepad_key(code: u16) -> bool {
    (0x120..=0x12f).contains(&code)
        || (0x130..=0x13e).contains(&code)
        || (TRIGGER_HAPPY_FIRST..=TRIGGER_HAPPY_LAST).contains(&code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_common_buttons() {
        assert_eq!(key_name(0x13e), "BTN_THUMBR");
        assert_eq!(key_name(0x13d), "BTN_THUMBL");
        assert_eq!(key_name(167), "KEY_RECORD");
        assert_eq!(key_name(0x2c0), "BTN_TRIGGER_HAPPY1");
        assert_eq!(key_name(0x2c4), "BTN_TRIGGER_HAPPY5");
        assert_eq!(key_name(0x2e7), "BTN_TRIGGER_HAPPY40");
        assert_eq!(key_name(0x2e8), "KEY_0x2e8");
        assert_eq!(abs_name(0x05), "ABS_RZ");
        assert_eq!(abs_name(0x3f), "ABS_0x3f");
    }

    #[test]
    fn parsing_round_trips() {
        for code in [113u16, 167, 0x120, 0x12f, 0x130, 0x13e, 0x220, 0x2c0, 0x2d5, 0x2e7, 0x2e8, 0x1ff] {
            assert_eq!(parse_key_code(&key_name(code)), Some(code), "{}", key_name(code));
        }
        for code in [0u16, 2, 5, 0x10, 0x28, 0x3f] {
            assert_eq!(parse_abs_code(&abs_name(code)), Some(code));
        }
    }

    #[test]
    fn parsing_aliases_and_numbers() {
        assert_eq!(parse_key_code("btn_a"), Some(0x130));
        assert_eq!(parse_key_code("BTN_X"), Some(0x133));
        assert_eq!(parse_key_code("0x13e"), Some(0x13e));
        assert_eq!(parse_key_code("318"), Some(0x13e));
        assert_eq!(parse_key_code("BTN_TRIGGER_HAPPY0"), None);
        assert_eq!(parse_key_code("BTN_TRIGGER_HAPPY41"), None);
        assert_eq!(parse_key_code("nimporte"), None);
        assert_eq!(parse_abs_code("abs_z"), Some(2));
    }

    #[test]
    fn gamepad_keys() {
        assert!(is_gamepad_key(0x13e));
        assert!(is_gamepad_key(0x120));
        assert!(is_gamepad_key(0x2c3));
        assert!(!is_gamepad_key(0x110));
        assert!(!is_gamepad_key(167));
    }
}
