//! Windows : lecture des manettes par l'interface (capturer un bouton, derniers appuis),
//! avec la même source que le service (XInput ou Raw Input). Lecture seule, comme le service.

use std::time::Instant;

use config::{Config, Target, WindowsInput};
use gestures::{normalize, Edge, TriggerThreshold};
use input::source::{self, PadSource, XInputSource};
use input::xinput::{self, PadState, EV_ABS, EV_KEY};

pub struct Pads {
    source: Box<dyn PadSource>,
    last: Vec<Option<PadState>>,
    triggers: Vec<[TriggerThreshold; 2]>,
    last_empty_check: Option<Instant>,
}

impl Pads {
    /// Même source que le service ; XInput si Raw Input ne démarre pas.
    pub fn open(cfg: &Config) -> Self {
        let raw = cfg.windows_input == WindowsInput::RawInput;
        let source = source::open(raw).unwrap_or_else(|_| Box::new(XInputSource));
        let n = source.slots() as usize;
        Self {
            source,
            last: vec![None; n],
            triggers: (0..n).map(|_| [TriggerThreshold::default(), TriggerThreshold::default()]).collect(),
            last_empty_check: None,
        }
    }

    /// Lit sans bloquer ; renvoie (bouton, appuyé ou relâché, nom de la manette).
    pub fn poll(&mut self) -> Vec<(Target, bool, String)> {
        // Les emplacements vides sont lents à interroger : une fois par seconde.
        let check_empty = self.last_empty_check.is_none_or(|t| t.elapsed().as_millis() >= 1000);
        if check_empty {
            self.last_empty_check = Some(Instant::now());
        }
        let mut out = Vec::new();
        for i in 0..self.source.slots() {
            let slot = i as usize;
            if self.last[slot].is_none() && !check_empty {
                continue;
            }
            let now = self.source.read(i);
            if let (Some(prev), Some(state)) = (self.last[slot], now) {
                let name = self.source.name(i);
                for e in xinput::diff(prev, state) {
                    match e.type_ {
                        EV_KEY => out.push((Target::Key(e.code), e.value == 1, name.clone())),
                        EV_ABS => {
                            let k = usize::from(e.code != 0x02);
                            if let Some(edge) = self.triggers[slot][k].update(normalize(e.value, 0, 255)) {
                                out.push((Target::Axis(e.code), edge == Edge::Press, name.clone()));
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
