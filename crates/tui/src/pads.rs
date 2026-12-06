//! Lecture passive des manettes par l'interface (pour capturer un bouton et
//! afficher les derniers appuis). Mêmes règles que le service : lecture seule,
//! jamais de capture exclusive.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use config::Target;
use gestures::evdev::{DpadHat, ABS_HAT0X, ABS_HAT0Y};
use gestures::{normalize, Edge, TriggerThreshold};
use input::codes::{EV_ABS, EV_KEY};
use input::linux::{enumerate, PassiveDevice, RawEvent};

/// Gâchettes analogiques reconnues comme boutons : ABS_Z, ABS_RZ, ABS_GAS, ABS_BRAKE.
const TRIGGER_AXES: [u16; 4] = [0x02, 0x05, 0x09, 0x0a];

struct Pad {
    path: PathBuf,
    name: String,
    dev: PassiveDevice,
    triggers: Vec<(u16, (i32, i32), TriggerThreshold)>,
    hat: DpadHat,
}

pub struct Pads {
    pads: Vec<Pad>,
    last_scan: Option<Instant>,
}

/// Appuis (`true`) et relâchements (`false`) dans un lot d'événements. La croix « hat »
/// devient les boutons `BTN_DPAD_*`, comme pour le service. La répétition automatique du
/// noyau (valeur 2) est ignorée : cds fait la sienne.
pub fn edges(events: &[RawEvent], triggers: &mut [(u16, (i32, i32), TriggerThreshold)], hat: &mut DpadHat) -> Vec<(Target, bool)> {
    let mut out = Vec::new();
    for e in events {
        match e.type_ {
            EV_KEY if e.value == 1 || e.value == 0 => out.push((Target::Key(e.code), e.value == 1)),
            EV_ABS if e.code == ABS_HAT0X || e.code == ABS_HAT0Y => {
                out.extend(hat.update(e.code, e.value).into_iter().map(|(code, edge)| (Target::Key(code), edge == Edge::Press)));
            }
            EV_ABS => {
                if let Some((code, (min, max), th)) = triggers.iter_mut().find(|(c, _, _)| *c == e.code) {
                    if let Some(edge) = th.update(normalize(e.value, *min, *max)) {
                        out.push((Target::Axis(*code), edge == Edge::Press));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Appuis seulement.
#[cfg(test)]
pub fn presses(events: &[RawEvent], triggers: &mut [(u16, (i32, i32), TriggerThreshold)], hat: &mut DpadHat) -> Vec<Target> {
    edges(events, triggers, hat).into_iter().filter(|(_, down)| *down).map(|(t, _)| t).collect()
}

impl Pads {
    /// Même signature que sous Windows (la source y dépend de la configuration).
    pub fn open(_: &config::Config) -> Self {
        Self::new()
    }

    pub fn new() -> Self {
        Self { pads: Vec::new(), last_scan: None }
    }

    /// Ouvre les nouvelles manettes physiques lisibles (toutes les 2 s au plus).
    fn rescan(&mut self) {
        if self.last_scan.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        self.last_scan = Some(Instant::now());
        for d in enumerate() {
            if !d.is_gamepad || d.is_virtual || !d.readable || self.pads.iter().any(|p| p.path == d.path) {
                continue;
            }
            let Ok(dev) = PassiveDevice::open(&d.path) else { continue };
            if dev.is_read_only().ok() != Some(true) {
                continue;
            }
            let triggers = TRIGGER_AXES
                .iter()
                .filter_map(|&c| d.abs_info.iter().find(|a| a.code == c && a.max > a.min))
                .map(|a| (a.code, (a.min, a.max), TriggerThreshold::default()))
                .collect();
            self.pads.push(Pad { path: d.path.clone(), name: d.display_name(), dev, triggers, hat: DpadHat::default() });
        }
    }

    /// Lit sans bloquer ; renvoie (bouton, appuyé ou relâché, nom de la manette).
    pub fn poll(&mut self) -> Vec<(Target, bool, String)> {
        self.rescan();
        let mut out = Vec::new();
        self.pads.retain_mut(|p| match p.dev.read_events() {
            Ok(events) => {
                out.extend(edges(&events, &mut p.triggers, &mut p.hat).into_iter().map(|(t, down)| (t, down, p.name.clone())));
                true
            }
            Err(_) => false,
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(type_: u16, code: u16, value: i32) -> RawEvent {
        RawEvent { sec: 0, usec: 0, type_, code, value }
    }

    #[test]
    fn presses_keys_and_triggers_only() {
        let mut triggers = vec![(5, (0, 255), TriggerThreshold::default())];
        let events = [
            ev(EV_KEY, 0x13e, 1),
            ev(EV_KEY, 0x13e, 0),
            ev(EV_KEY, 0x13e, 2),
            ev(EV_ABS, 5, 100),
            ev(EV_ABS, 5, 250),
            ev(EV_ABS, 0, 32767),
        ];
        let mut hat = DpadHat::default();
        assert_eq!(presses(&events, &mut triggers, &mut hat), vec![Target::Key(0x13e), Target::Axis(5)]);
        // Gâchette toujours enfoncée : pas de second appui.
        assert!(presses(&[ev(EV_ABS, 5, 255)], &mut triggers, &mut hat).is_empty());
    }

    #[test]
    fn releases_are_reported_for_repeating() {
        let mut hat = DpadHat::default();
        let events = [ev(EV_KEY, 0x130, 1), ev(EV_KEY, 0x130, 2), ev(EV_KEY, 0x130, 0), ev(EV_ABS, ABS_HAT0Y, 1), ev(EV_ABS, ABS_HAT0Y, 0)];
        assert_eq!(
            edges(&events, &mut [], &mut hat),
            vec![(Target::Key(0x130), true), (Target::Key(0x130), false), (Target::Key(0x221), true), (Target::Key(0x221), false)],
            "press, release (kernel repeat ignored), D-pad down then up"
        );
    }

    #[test]
    fn dpad_hat_is_captured_as_dpad_buttons() {
        let mut triggers = Vec::new();
        let mut hat = DpadHat::default();
        let events = [ev(EV_ABS, ABS_HAT0Y, -1), ev(EV_ABS, ABS_HAT0Y, 0), ev(EV_ABS, ABS_HAT0X, 1)];
        assert_eq!(presses(&events, &mut triggers, &mut hat), vec![Target::Key(0x220), Target::Key(0x223)], "up, then right");
    }
}
