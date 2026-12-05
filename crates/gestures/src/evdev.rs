//! Conversion d'événements de type evdev (de simples nombres) en entrées du moteur.
//!
//! Aucune dépendance système : l'appelant fournit les champs de chaque
//! événement et l'heure de lecture (horloge monotone).

use crate::{normalize, ButtonId, Edge, Input, TriggerThreshold};

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_ABS: u16 = 0x03;
pub const SYN_DROPPED: u16 = 3;

const ABS_FLAG: u32 = 0x1_0000;

/// Croix directionnelle « hat » (Linux : manettes Xbox, Mamba…) : un axe par direction.
pub const ABS_HAT0X: u16 = 0x10;
pub const ABS_HAT0Y: u16 = 0x11;
/// Boutons de la croix, comme XInput sous Windows les donne : une même configuration
/// fonctionne sur les deux systèmes.
pub const BTN_DPAD_UP: u16 = 0x220;
pub const BTN_DPAD_DOWN: u16 = 0x221;
pub const BTN_DPAD_LEFT: u16 = 0x222;
pub const BTN_DPAD_RIGHT: u16 = 0x223;

/// Bouton de croix et axe « hat » qui le porte.
pub fn dpad_axis(code: u16) -> Option<u16> {
    match code {
        BTN_DPAD_UP | BTN_DPAD_DOWN => Some(ABS_HAT0Y),
        BTN_DPAD_LEFT | BTN_DPAD_RIGHT => Some(ABS_HAT0X),
        _ => None,
    }
}

/// Croix « hat » convertie en appuis et relâchements des boutons `BTN_DPAD_*`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DpadHat {
    x: i32,
    y: i32,
}

impl DpadHat {
    /// Fronts produits par un événement `EV_ABS` ; rien si ce n'est pas un axe de croix.
    /// Seul le signe compte (-1, 0, +1), quelle que soit la plage annoncée.
    pub fn update(&mut self, code: u16, value: i32) -> Vec<(u16, Edge)> {
        let (state, minus, plus) = match code {
            ABS_HAT0X => (&mut self.x, BTN_DPAD_LEFT, BTN_DPAD_RIGHT),
            ABS_HAT0Y => (&mut self.y, BTN_DPAD_UP, BTN_DPAD_DOWN),
            _ => return Vec::new(),
        };
        let (before, now) = (*state, value.signum());
        *state = now;
        let mut out = Vec::new();
        if before != now {
            match before {
                -1 => out.push((minus, Edge::Release)),
                1 => out.push((plus, Edge::Release)),
                _ => {}
            }
            match now {
                -1 => out.push((minus, Edge::Press)),
                1 => out.push((plus, Edge::Press)),
                _ => {}
            }
        }
        out
    }

    pub fn reset(&mut self) {
        *self = DpadHat::default();
    }
}

/// Identifiant moteur d'un bouton (EV_KEY).
pub fn key_button(code: u16) -> ButtonId {
    ButtonId(u32::from(code))
}

/// Identifiant moteur d'une gâchette analogique (EV_ABS) utilisée comme bouton.
pub fn axis_button(code: u16) -> ButtonId {
    ButtonId(ABS_FLAG | u32::from(code))
}

/// Un événement evdev réduit à ses nombres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvdevEvent {
    /// Horodatage du noyau, en millisecondes (seuls les écarts comptent).
    pub time_ms: u64,
    pub type_: u16,
    pub code: u16,
    pub value: i32,
}

struct Trigger {
    code: u16,
    range: (i32, i32),
    threshold: TriggerThreshold,
}

/// Convertisseur pour une manette.
pub struct EvdevAdapter {
    triggers: Vec<Trigger>,
    hat: DpadHat,
}

impl EvdevAdapter {
    /// `axes` : gâchettes à suivre, avec leur plage (min, max). Sans plage connue, 0 à 255.
    pub fn new(axes: &[(u16, Option<(i32, i32)>)]) -> Self {
        let triggers = axes
            .iter()
            .map(|&(code, range)| Trigger { code, range: range.unwrap_or((0, 255)), threshold: TriggerThreshold::default() })
            .collect();
        Self { triggers, hat: DpadHat::default() }
    }

    /// Convertit un lot d'événements lus à l'instant `now`.
    ///
    /// Les écarts entre événements d'un même lot sont conservés grâce aux
    /// horodatages du noyau ; un `SYN_DROPPED` (événements perdus) devient
    /// `Input::Disconnect`, qui annule les gestes en cours.
    pub fn convert(&mut self, events: &[EvdevEvent], now: u64) -> Vec<Input> {
        let latest = events.iter().map(|e| e.time_ms).max().unwrap_or(0);
        let mut out = Vec::new();
        for e in events {
            let t = now.saturating_sub(latest.saturating_sub(e.time_ms));
            match e.type_ {
                EV_KEY if e.value == 0 || e.value == 1 => {
                    let edge = if e.value == 1 { Edge::Press } else { Edge::Release };
                    out.push(Input::Button { t_ms: t, button: key_button(e.code), edge });
                }
                EV_ABS if e.code == ABS_HAT0X || e.code == ABS_HAT0Y => {
                    for (code, edge) in self.hat.update(e.code, e.value) {
                        out.push(Input::Button { t_ms: t, button: key_button(code), edge });
                    }
                }
                EV_ABS => {
                    if let Some(tr) = self.triggers.iter_mut().find(|tr| tr.code == e.code) {
                        let norm = normalize(e.value, tr.range.0, tr.range.1);
                        if let Some(edge) = tr.threshold.update(norm) {
                            out.push(Input::Button { t_ms: t, button: axis_button(e.code), edge });
                        }
                    }
                }
                EV_SYN if e.code == SYN_DROPPED => {
                    self.reset();
                    out.push(Input::Disconnect { t_ms: t });
                }
                _ => {}
            }
        }
        out
    }

    /// Oublie l'état des gâchettes et de la croix (déconnexion).
    pub fn reset(&mut self) {
        for t in &mut self.triggers {
            t.threshold.reset();
        }
        self.hat.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(time_ms: u64, type_: u16, code: u16, value: i32) -> EvdevEvent {
        EvdevEvent { time_ms, type_, code, value }
    }

    #[test]
    fn keys_become_edges_and_repeats_are_ignored() {
        let mut a = EvdevAdapter::new(&[]);
        let out = a.convert(&[ev(0, EV_KEY, 0x13e, 1), ev(0, EV_KEY, 0x13e, 2), ev(0, EV_KEY, 0x13e, 0)], 500);
        assert_eq!(
            out,
            vec![
                Input::Button { t_ms: 500, button: key_button(0x13e), edge: Edge::Press },
                Input::Button { t_ms: 500, button: key_button(0x13e), edge: Edge::Release },
            ]
        );
    }

    #[test]
    fn batch_keeps_real_spacing() {
        let mut a = EvdevAdapter::new(&[]);
        let out = a.convert(&[ev(10_000, EV_KEY, 0x13e, 1), ev(10_060, EV_KEY, 0x13e, 0)], 900);
        assert_eq!(out[0], Input::Button { t_ms: 840, button: key_button(0x13e), edge: Edge::Press });
        assert_eq!(out[1], Input::Button { t_ms: 900, button: key_button(0x13e), edge: Edge::Release });
    }

    #[test]
    fn triggers_use_their_range_and_hysteresis() {
        let mut a = EvdevAdapter::new(&[(5, Some((0, 1023)))]);
        assert!(a.convert(&[ev(0, EV_ABS, 5, 600)], 0).is_empty());
        assert_eq!(a.convert(&[ev(0, EV_ABS, 5, 700)], 10), vec![Input::Button { t_ms: 10, button: axis_button(5), edge: Edge::Press }]);
        assert!(a.convert(&[ev(0, EV_ABS, 5, 500)], 20).is_empty());
        assert_eq!(a.convert(&[ev(0, EV_ABS, 5, 300)], 30), vec![Input::Button { t_ms: 30, button: axis_button(5), edge: Edge::Release }]);
        // Axe non suivi (joystick) : ignoré.
        assert!(a.convert(&[ev(0, EV_ABS, 0, 32767)], 40).is_empty());
    }

    #[test]
    fn dropped_events_cancel_gestures() {
        let mut a = EvdevAdapter::new(&[(2, None)]);
        a.convert(&[ev(0, EV_ABS, 2, 255)], 0);
        let out = a.convert(&[ev(0, EV_SYN, SYN_DROPPED, 0)], 50);
        assert_eq!(out, vec![Input::Disconnect { t_ms: 50 }]);
        // L'état de la gâchette est oublié : un nouvel appui est un nouveau front.
        assert_eq!(a.convert(&[ev(0, EV_ABS, 2, 255)], 60).len(), 1);
    }

    #[test]
    fn dpad_hat_becomes_dpad_buttons() {
        let mut a = EvdevAdapter::new(&[]);
        let press = |c| Input::Button { t_ms: 0, button: key_button(c), edge: Edge::Press };
        let release = |c| Input::Button { t_ms: 0, button: key_button(c), edge: Edge::Release };
        assert_eq!(a.convert(&[ev(0, EV_ABS, ABS_HAT0Y, -1)], 0), vec![press(BTN_DPAD_UP)]);
        assert_eq!(a.convert(&[ev(0, EV_ABS, ABS_HAT0Y, 0)], 0), vec![release(BTN_DPAD_UP)]);
        assert_eq!(a.convert(&[ev(0, EV_ABS, ABS_HAT0X, 1)], 0), vec![press(BTN_DPAD_RIGHT)]);
        // Passage direct de droite à gauche : relâche puis appuie.
        assert_eq!(a.convert(&[ev(0, EV_ABS, ABS_HAT0X, -1)], 0), vec![release(BTN_DPAD_RIGHT), press(BTN_DPAD_LEFT)]);
        // Diagonale : les deux axes sont indépendants.
        assert_eq!(a.convert(&[ev(0, EV_ABS, ABS_HAT0Y, 1)], 0), vec![press(BTN_DPAD_DOWN)]);
        // Même valeur répétée : rien ; plage plus large que -1..1 : seul le signe compte.
        assert!(a.convert(&[ev(0, EV_ABS, ABS_HAT0Y, 127)], 0).is_empty());
        a.reset();
        assert_eq!(a.convert(&[ev(0, EV_ABS, ABS_HAT0Y, 1)], 0), vec![press(BTN_DPAD_DOWN)], "forgotten after a disconnection");
        assert_eq!(dpad_axis(BTN_DPAD_LEFT), Some(ABS_HAT0X));
        assert_eq!(dpad_axis(0x130), None);
    }

    #[test]
    fn key_and_axis_ids_never_collide() {
        assert_ne!(key_button(5), axis_button(5));
    }
}
