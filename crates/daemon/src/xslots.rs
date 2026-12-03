//! Manettes XInput (Windows) : un moteur de gestes par emplacement.
//!
//! Partie sans appel système, testée sur toutes les plateformes : la boucle
//! Windows (`win.rs`) lit les états et les donne ici.

#![cfg_attr(not(windows), allow(dead_code))]

use config::Config;
use gestures::evdev::{EvdevAdapter, EvdevEvent};
use gestures::{Engine, Input, Output};
use input::xinput::{self, PadState};

/// Un emplacement XInput occupé.
pub struct XSlot {
    pub index: u32,
    last: PadState,
    adapter: EvdevAdapter,
    engine: Engine,
}

impl XSlot {
    /// Prépare l'emplacement ; renvoie aussi les remarques à journaliser.
    pub fn new(index: u32, first: PadState, cfg: &Config) -> (XSlot, Vec<String>) {
        let keys = xinput::keys();
        let abs = xinput::axes();
        let mut notes = Vec::new();
        for s in cfg.shortcuts.iter().filter(|s| cfg.is_active(s)) {
            if !s.gesture.targets().iter().all(|t| t.available(&keys, &abs)) {
                notes.push(format!("shortcut not available with XInput: {} (Windows does not report this button)", s.gesture.describe()));
            }
        }
        let (e1, e2) = cfg.emergency;
        let emergency = if e1.available(&keys, &abs) && e2.available(&keys, &abs) {
            Some(cfg.emergency_ids())
        } else {
            notes.push(format!("emergency combo not available with XInput ({} + {})", e1.name(), e2.name()));
            None
        };
        let axes: Vec<(u16, Option<(i32, i32)>)> = cfg.trigger_axes().into_iter().map(|c| (c, Some((0, 255)))).collect();
        let engine = Engine::new(cfg.engine.clone(), &cfg.bindings(), emergency);
        // L'état au branchement sert de référence : un bouton déjà enfoncé ne compte pas comme un appui.
        (XSlot { index, last: first, adapter: EvdevAdapter::new(&axes), engine }, notes)
    }

    /// Nouvel état lu à l'instant `now` (ms, horloge monotone).
    pub fn feed(&mut self, state: PadState, now: u64) -> Vec<Output> {
        let raw = xinput::diff(self.last, state);
        self.last = state;
        if raw.is_empty() {
            return Vec::new();
        }
        let events: Vec<EvdevEvent> =
            raw.iter().map(|e| EvdevEvent { time_ms: now, type_: e.type_, code: e.code, value: e.value }).collect();
        let mut out = Vec::new();
        for input in self.adapter.convert(&events, now) {
            out.extend(self.engine.feed(input));
        }
        out
    }

    pub fn tick(&mut self, now: u64) -> Vec<Output> {
        self.engine.tick(now)
    }

    /// Débranchement : gestes en cours annulés.
    pub fn disconnect(&mut self, now: u64) -> Vec<Output> {
        self.adapter.reset();
        self.engine.feed(Input::Disconnect { t_ms: now })
    }
}

/// Évite qu'une même pression déclenche deux fois l'action quand Steam Input
/// expose une copie virtuelle de la manette sur un autre emplacement.
#[derive(Default)]
pub struct Dedup {
    last: Vec<(u32, u32, u64)>,
}

/// Deux déclenchements du même raccourci sur deux emplacements à moins de cet écart : un seul compte.
pub const DUPLICATE_WINDOW_MS: u64 = 150;

impl Dedup {
    /// Vrai si ce déclenchement doit être exécuté.
    pub fn accept(&mut self, binding: u32, slot: u32, now: u64) -> bool {
        self.last.retain(|&(_, _, t)| now.saturating_sub(t) <= DUPLICATE_WINDOW_MS);
        if self.last.iter().any(|&(b, s, _)| b == binding && s != slot) {
            return false;
        }
        self.last.push((binding, slot, now));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use config::{Action, GestureSpec, Shortcut, Target};

    const R3: u16 = 0x0080;

    fn cfg() -> Config {
        let mut c = Config::defaults();
        c.shortcuts = vec![Shortcut { gesture: GestureSpec::Double(Target::Key(0x13e)), action: Action::BackToGame, enabled: true }];
        c
    }

    fn press(slot: &mut XSlot, t: u64) -> Vec<Output> {
        let mut out = slot.feed(PadState { buttons: R3, ..PadState::default() }, t);
        out.extend(slot.feed(PadState::default(), t + 60));
        out
    }

    #[test]
    fn double_click_r3_from_xinput_states() {
        let (mut slot, notes) = XSlot::new(0, PadState::default(), &cfg());
        assert!(notes.is_empty(), "{notes:?}");
        assert!(press(&mut slot, 1000).is_empty());
        let out = press(&mut slot, 1200);
        assert!(matches!(out.as_slice(), [Output::Gesture { .. }]), "{out:?}");
    }

    #[test]
    fn button_held_at_connection_is_not_a_press() {
        let (mut slot, _) = XSlot::new(0, PadState { buttons: R3, ..PadState::default() }, &cfg());
        assert!(slot.feed(PadState { buttons: R3, ..PadState::default() }, 10).is_empty());
        let out = slot.feed(PadState::default(), 20);
        assert!(out.is_empty(), "a release without its press does nothing");
    }

    #[test]
    fn buttons_windows_does_not_report() {
        let mut c = cfg();
        c.shortcuts.push(Shortcut { gesture: GestureSpec::Single(Target::Key(167)), action: Action::BackToGame, enabled: true });
        let (_, notes) = XSlot::new(0, PadState::default(), &c);
        assert!(notes.iter().any(|n| n.contains("KEY_RECORD")), "Share is not visible through XInput: {notes:?}");
    }

    #[test]
    fn steam_virtual_copy_does_not_fire_twice() {
        let mut d = Dedup::default();
        assert!(d.accept(0, 0, 1000));
        assert!(!d.accept(0, 1, 1040), "same shortcut, other slot, same moment: duplicate");
        assert!(d.accept(1, 1, 1040), "another shortcut is fine");
        assert!(d.accept(0, 1, 1300), "later: a real new press");
    }
}
