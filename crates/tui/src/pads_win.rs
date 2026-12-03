//! Windows : lecture XInput par l'interface (capturer un bouton, derniers appuis).
//! Lecture seule, comme le service.

use std::time::Instant;

use config::Target;
use gestures::{normalize, Edge, TriggerThreshold};
use input::xinput::{self, PadState, EV_ABS, EV_KEY};

pub struct Pads {
    last: Vec<Option<PadState>>,
    triggers: Vec<[TriggerThreshold; 2]>,
    last_empty_check: Option<Instant>,
}

impl Pads {
    pub fn new() -> Self {
        let n = xinput::SLOTS as usize;
        Self {
            last: vec![None; n],
            triggers: (0..n).map(|_| [TriggerThreshold::default(), TriggerThreshold::default()]).collect(),
            last_empty_check: None,
        }
    }

    /// Lit sans bloquer ; renvoie (bouton, nom de la manette) pour chaque appui.
    pub fn poll(&mut self) -> Vec<(Target, String)> {
        // Les emplacements vides sont lents à interroger : une fois par seconde.
        let check_empty = self.last_empty_check.is_none_or(|t| t.elapsed().as_millis() >= 1000);
        if check_empty {
            self.last_empty_check = Some(Instant::now());
        }
        let mut out = Vec::new();
        for i in 0..xinput::SLOTS {
            let slot = i as usize;
            if self.last[slot].is_none() && !check_empty {
                continue;
            }
            let now = xinput::read(i);
            if let (Some(prev), Some(state)) = (self.last[slot], now) {
                let name = format!("XInput #{}", i + 1);
                for e in xinput::diff(prev, state) {
                    match e.type_ {
                        EV_KEY if e.value == 1 => out.push((Target::Key(e.code), name.clone())),
                        EV_ABS => {
                            let k = usize::from(e.code != 0x02);
                            if self.triggers[slot][k].update(normalize(e.value, 0, 255)) == Some(Edge::Press) {
                                out.push((Target::Axis(e.code), name.clone()));
                            }
                        }
                        _ => {}
                    }
                }
            }
            self.last[slot] = now;
        }
        out
    }
}
