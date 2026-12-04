//! Raw Input (Windows, HID) : lecture des manettes que XInput ne voit pas
//! (PlayStation, manettes HID génériques), ou quand XInput ne lit pas en arrière-plan.
//!
//! Lecture passive : une fenêtre cachée (jamais affichée) s'inscrit avec
//! `RIDEV_INPUTSINK` pour recevoir les rapports HID même sans le premier plan.
//! `RIDEV_NOLEGACY` (qui priverait les autres programmes) n'est jamais utilisé,
//! et rien n'est jamais écrit vers la manette.
//!
//! Les rapports HID sont convertis en état « façon XInput » (`PadState`) : le
//! reste du programme (gestes, codes evdev, configuration) ne change pas.
//! La conversion est pure et testée sur toutes les plateformes.

use crate::xinput::PadState;

/// Masques `XINPUT_GAMEPAD_*`.
const DPAD_UP: u16 = 0x0001;
const DPAD_DOWN: u16 = 0x0002;
const DPAD_LEFT: u16 = 0x0004;
const DPAD_RIGHT: u16 = 0x0008;
const MENU: u16 = 0x0010;
const VIEW: u16 = 0x0020;
const L3: u16 = 0x0040;
const R3: u16 = 0x0080;
const LB: u16 = 0x0100;
const RB: u16 = 0x0200;
const A: u16 = 0x1000;
const B: u16 = 0x2000;
const X: u16 = 0x4000;
const Y: u16 = 0x8000;

/// Fabricants reconnus.
pub const VENDOR_MICROSOFT: u16 = 0x045e;
pub const VENDOR_SONY: u16 = 0x054c;

/// Pages et usages HID utilisés.
pub const PAGE_GENERIC_DESKTOP: u16 = 0x01;
pub const PAGE_BUTTON: u16 = 0x09;
pub const USAGE_JOYSTICK: u16 = 0x04;
pub const USAGE_GAMEPAD: u16 = 0x05;
pub const USAGE_Z: u16 = 0x32;
pub const USAGE_HAT: u16 = 0x39;

/// Ordre des boutons HID selon le fabricant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Manettes Xbox vues en HID : 1 A, 2 B, 3 X, 4 Y, 5 LB, 6 RB, 7 View, 8 Menu, 9 L3, 10 R3 ;
    /// les deux gâchettes partagent l'axe Z.
    Xbox,
    /// DualShock 4 / DualSense : 1 Carré, 2 Croix, 3 Rond, 4 Triangle, 5 L1, 6 R1, 7 L2, 8 R2,
    /// 9 Share / Create, 10 Options, 11 L3, 12 R3.
    PlayStation,
    /// Autres manettes : même ordre que Xbox, le plus répandu.
    Generic,
}

impl Layout {
    pub fn for_vendor(vendor: u16) -> Layout {
        match vendor {
            VENDOR_MICROSOFT => Layout::Xbox,
            VENDOR_SONY => Layout::PlayStation,
            _ => Layout::Generic,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Layout::Xbox => "Xbox layout",
            Layout::PlayStation => "PlayStation layout",
            Layout::Generic => "generic layout",
        }
    }
}

/// Bouton HID (numéroté à partir de 1) → masque XInput ; 0 si ce bouton n'a pas d'équivalent.
pub fn button_mask(layout: Layout, button: u16) -> u16 {
    match layout {
        Layout::PlayStation => match button {
            1 => X,
            2 => A,
            3 => B,
            4 => Y,
            5 => LB,
            6 => RB,
            9 => VIEW,
            10 => MENU,
            11 => L3,
            12 => R3,
            _ => 0,
        },
        Layout::Xbox | Layout::Generic => match button {
            1 => A,
            2 => B,
            3 => X,
            4 => Y,
            5 => LB,
            6 => RB,
            7 => VIEW,
            8 => MENU,
            9 => L3,
            10 => R3,
            _ => 0,
        },
    }
}

/// Valeur d'un axe HID avec ses bornes logiques.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Axis {
    pub value: i32,
    pub min: i32,
    pub max: i32,
}

/// Croix directionnelle (« hat ») : 8 directions à partir de `min` (0 = haut, dans le sens
/// des aiguilles d'une montre) ; toute autre valeur = relâchée.
pub fn hat_mask(hat: Axis) -> u16 {
    const DIRECTIONS: [u16; 8] = [
        DPAD_UP,
        DPAD_UP | DPAD_RIGHT,
        DPAD_RIGHT,
        DPAD_DOWN | DPAD_RIGHT,
        DPAD_DOWN,
        DPAD_DOWN | DPAD_LEFT,
        DPAD_LEFT,
        DPAD_UP | DPAD_LEFT,
    ];
    let index = hat.value - hat.min;
    if hat.max - hat.min < 7 || !(0..8).contains(&index) {
        return 0;
    }
    DIRECTIONS[index as usize]
}

/// Gâchettes Xbox en HID : un seul axe Z, au centre au repos, d'un côté pour LT, de l'autre
/// pour RT. Renvoie (gauche, droite) en 0 / 255 au-delà d'un quart de la course.
pub fn shared_z_triggers(z: Axis) -> (u8, u8) {
    let span = i64::from(z.max) - i64::from(z.min);
    if span <= 0 {
        return (0, 0);
    }
    let center = i64::from(z.min) + span / 2;
    let threshold = span / 4;
    let v = i64::from(z.value);
    let full = u8::MAX;
    if v > center + threshold {
        (full, 0)
    } else if v < center - threshold {
        (0, full)
    } else {
        (0, 0)
    }
}

/// Ce qu'un rapport HID contient d'utile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Boutons enfoncés (numéros HID à partir de 1).
    pub buttons: Vec<u16>,
    pub hat: Option<Axis>,
    pub z: Option<Axis>,
}

/// Rapport HID → état façon XInput.
pub fn to_pad(layout: Layout, report: &Report) -> PadState {
    let mut pad = PadState::default();
    for &b in &report.buttons {
        pad.buttons |= button_mask(layout, b);
        if layout == Layout::PlayStation {
            // L2 / R2 existent aussi en boutons : gâchettes tout ou rien.
            match b {
                7 => pad.left_trigger = u8::MAX,
                8 => pad.right_trigger = u8::MAX,
                _ => {}
            }
        }
    }
    if let Some(hat) = report.hat {
        pad.buttons |= hat_mask(hat);
    }
    if layout == Layout::Xbox {
        if let Some(z) = report.z {
            (pad.left_trigger, pad.right_trigger) = shared_z_triggers(z);
        }
    }
    pad
}

/// Bornes logiques corrigées : certains descripteurs annoncent un maximum « négatif »
/// (valeur non signée lue comme signée) ; on le recalcule d'après la taille en bits.
pub fn fix_range(min: i32, max: i32, bits: u16) -> (i32, i32) {
    if max >= min || bits == 0 || bits >= 32 {
        (min, max)
    } else {
        (min.max(0), ((1u64 << bits) - 1) as i32)
    }
}

#[cfg(windows)]
mod ffi;
#[cfg(windows)]
pub use ffi::{list_devices, DeviceSummary, RawInputSource};

#[cfg(test)]
mod tests {
    use super::*;

    fn report(buttons: &[u16]) -> Report {
        Report { buttons: buttons.to_vec(), ..Report::default() }
    }

    #[test]
    fn playstation_face_buttons_by_position() {
        let ps = Layout::for_vendor(VENDOR_SONY);
        assert_eq!(to_pad(ps, &report(&[2])).buttons, A, "Cross is the bottom button, like A");
        assert_eq!(to_pad(ps, &report(&[3])).buttons, B, "Circle is on the right, like B");
        assert_eq!(to_pad(ps, &report(&[1])).buttons, X, "Square is on the left, like X");
        assert_eq!(to_pad(ps, &report(&[4])).buttons, Y);
        assert_eq!(to_pad(ps, &report(&[9, 10])).buttons, VIEW | MENU, "Share / Create and Options");
        assert_eq!(to_pad(ps, &report(&[12])).buttons, R3);
        let triggers = to_pad(ps, &report(&[7, 8]));
        assert_eq!((triggers.left_trigger, triggers.right_trigger), (255, 255));
        assert_eq!(to_pad(ps, &report(&[13, 14])), PadState::default(), "PS and touchpad: no XInput equivalent");
    }

    #[test]
    fn xbox_and_generic_order() {
        for layout in [Layout::for_vendor(VENDOR_MICROSOFT), Layout::for_vendor(0x2dc8)] {
            assert_eq!(to_pad(layout, &report(&[1])).buttons, A);
            assert_eq!(to_pad(layout, &report(&[7, 8])).buttons, VIEW | MENU);
            assert_eq!(to_pad(layout, &report(&[10])).buttons, R3);
            assert_eq!(to_pad(layout, &report(&[11, 12])).buttons, 0);
        }
        assert_eq!(Layout::for_vendor(0x2dc8), Layout::Generic);
    }

    #[test]
    fn hat_directions_and_centre() {
        let hat = |value, min, max| hat_mask(Axis { value, min, max });
        assert_eq!(hat(0, 0, 7), DPAD_UP);
        assert_eq!(hat(2, 0, 7), DPAD_RIGHT);
        assert_eq!(hat(5, 0, 7), DPAD_DOWN | DPAD_LEFT);
        assert_eq!(hat(8, 0, 7), 0, "out of range = centred (null state)");
        assert_eq!(hat(1, 1, 8), DPAD_UP, "hats numbered from 1");
        assert_eq!(hat(0, 1, 8), 0);
        assert_eq!(hat(1, 0, 3), 0, "not an 8-way hat: ignored");
    }

    #[test]
    fn shared_z_axis() {
        let z = |value| shared_z_triggers(Axis { value, min: 0, max: 65535 });
        assert_eq!(z(32767), (0, 0), "both released: centred");
        assert_eq!(z(65535), (255, 0));
        assert_eq!(z(0), (0, 255));
        assert_eq!(z(40000), (0, 0), "light touch below a quarter: nothing");
        assert_eq!(shared_z_triggers(Axis { value: 1, min: 0, max: 0 }), (0, 0));
        let generic = Report { z: Some(Axis { value: 65535, min: 0, max: 65535 }), ..Report::default() };
        assert_eq!(to_pad(Layout::Generic, &generic), PadState::default(), "Z is a stick on other pads");
    }

    #[test]
    fn negative_logical_max() {
        assert_eq!(fix_range(0, 7, 4), (0, 7));
        assert_eq!(fix_range(0, -1, 8), (0, 255));
        assert_eq!(fix_range(0, -1, 16), (0, 65535));
    }
}
