//! XInput (Windows) : conversion de l'état d'une manette en événements de type evdev.
//!
//! Partie pure, compilée et testée sur toutes les plateformes. Les codes sont
//! **ceux de Linux** (BTN_SOUTH, BTN_THUMBR, ABS_Z…), pour que la même
//! configuration serve sous Linux et sous Windows.
//!
//! Lecture seule : XInput est seulement interrogé (`XInputGetState`) ; aucune
//! vibration, aucune écriture (`XInputSetState` est interdit par `tests/no_grab.rs`).

use crate::codes::{
    ABS_RZ, ABS_Z, BTN_EAST, BTN_NORTH, BTN_SELECT, BTN_SOUTH, BTN_START, BTN_THUMBL, BTN_THUMBR, BTN_TL, BTN_TR, BTN_WEST,
};

pub const EV_KEY: u16 = 0x01;
pub const EV_ABS: u16 = 0x03;

pub const BTN_DPAD_UP: u16 = 0x220;
pub const BTN_DPAD_DOWN: u16 = 0x221;
pub const BTN_DPAD_LEFT: u16 = 0x222;
pub const BTN_DPAD_RIGHT: u16 = 0x223;

/// Masques `XINPUT_GAMEPAD_*` → codes Linux (même correspondance que le pilote `xpad`).
pub const BUTTONS: [(u16, u16); 14] = [
    (0x0001, BTN_DPAD_UP),
    (0x0002, BTN_DPAD_DOWN),
    (0x0004, BTN_DPAD_LEFT),
    (0x0008, BTN_DPAD_RIGHT),
    (0x0010, BTN_START),
    (0x0020, BTN_SELECT),
    (0x0040, BTN_THUMBL),
    (0x0080, BTN_THUMBR),
    (0x0100, BTN_TL),
    (0x0200, BTN_TR),
    (0x1000, BTN_SOUTH),
    (0x2000, BTN_EAST),
    (0x4000, BTN_NORTH),
    (0x8000, BTN_WEST),
];

/// Codes de boutons qu'une manette XInput annonce toujours.
pub fn keys() -> Vec<u16> {
    BUTTONS.iter().map(|(_, c)| *c).collect()
}

/// Axes utilisables comme boutons : les deux gâchettes (0 à 255).
pub fn axes() -> Vec<u16> {
    vec![ABS_Z, ABS_RZ]
}

/// État utile d'une manette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PadState {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
}

/// Événement réduit à ses nombres (type, code, valeur), comme evdev.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawEvent {
    pub type_: u16,
    pub code: u16,
    pub value: i32,
}

/// Différences entre deux états : appuis / relâchements, puis gâchettes qui ont bougé.
pub fn diff(prev: PadState, now: PadState) -> Vec<RawEvent> {
    let mut out = Vec::new();
    let changed = prev.buttons ^ now.buttons;
    for (mask, code) in BUTTONS {
        if changed & mask != 0 {
            out.push(RawEvent { type_: EV_KEY, code, value: i32::from(now.buttons & mask != 0) });
        }
    }
    if prev.left_trigger != now.left_trigger {
        out.push(RawEvent { type_: EV_ABS, code: ABS_Z, value: i32::from(now.left_trigger) });
    }
    if prev.right_trigger != now.right_trigger {
        out.push(RawEvent { type_: EV_ABS, code: ABS_RZ, value: i32::from(now.right_trigger) });
    }
    out
}

/// Nom lisible du sous-type annoncé par `XInputGetCapabilities`.
pub fn subtype_name(subtype: u8) -> &'static str {
    match subtype {
        0x01 => "gamepad",
        0x02 => "wheel",
        0x03 => "arcade stick",
        0x04 => "flight stick",
        0x05 => "dance pad",
        0x06 | 0x07 => "guitar",
        0x08 => "drum kit",
        0x13 => "arcade pad",
        _ => "controller",
    }
}

#[cfg(windows)]
mod ffi {
    use super::PadState;
    use windows_sys::Win32::UI::Input::XboxController::{XInputGetCapabilities, XInputGetState, XINPUT_CAPABILITIES, XINPUT_STATE};

    /// Lit l'état d'un emplacement (0 à 3). `None` : rien de branché.
    pub fn read(slot: u32) -> Option<PadState> {
        let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
        // SAFETY: appel en lecture seule ; `state` est une structure valide de la bonne taille.
        let r = unsafe { XInputGetState(slot, &mut state) };
        (r == 0).then_some(PadState {
            buttons: state.Gamepad.wButtons,
            left_trigger: state.Gamepad.bLeftTrigger,
            right_trigger: state.Gamepad.bRightTrigger,
        })
    }

    /// Sous-type annoncé (manette, volant…), si l'emplacement est occupé.
    pub fn subtype(slot: u32) -> Option<u8> {
        let mut caps: XINPUT_CAPABILITIES = unsafe { std::mem::zeroed() };
        // SAFETY: lecture seule des capacités ; structure valide.
        let r = unsafe { XInputGetCapabilities(slot, 0, &mut caps) };
        (r == 0).then_some(caps.SubType)
    }
}

#[cfg(windows)]
pub use ffi::{read, subtype};

/// Emplacements XInput (Windows en gère quatre).
pub const SLOTS: u32 = 4;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_codes_as_linux_xpad() {
        let a = PadState { buttons: 0x1000, ..PadState::default() };
        assert_eq!(diff(PadState::default(), a), vec![RawEvent { type_: EV_KEY, code: BTN_SOUTH, value: 1 }]);
        let r3 = PadState { buttons: 0x0080, ..PadState::default() };
        assert_eq!(diff(PadState::default(), r3)[0].code, BTN_THUMBR);
        let view_menu = PadState { buttons: 0x0020 | 0x0010, ..PadState::default() };
        let codes: Vec<u16> = diff(PadState::default(), view_menu).iter().map(|e| e.code).collect();
        assert_eq!(codes, vec![BTN_START, BTN_SELECT]);
    }

    #[test]
    fn press_release_and_triggers() {
        let idle = PadState::default();
        let pressed = PadState { buttons: 0x0080, left_trigger: 200, right_trigger: 0 };
        assert_eq!(
            diff(idle, pressed),
            vec![RawEvent { type_: EV_KEY, code: BTN_THUMBR, value: 1 }, RawEvent { type_: EV_ABS, code: ABS_Z, value: 200 }]
        );
        assert_eq!(
            diff(pressed, idle),
            vec![RawEvent { type_: EV_KEY, code: BTN_THUMBR, value: 0 }, RawEvent { type_: EV_ABS, code: ABS_Z, value: 0 }]
        );
        assert!(diff(pressed, pressed).is_empty(), "no change, no event");
    }

    #[test]
    fn every_button_is_mapped_once() {
        let mut codes = keys();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 14);
        let all = PadState { buttons: 0xF3FF, ..PadState::default() };
        assert_eq!(diff(PadState::default(), all).len(), 14);
    }
}
