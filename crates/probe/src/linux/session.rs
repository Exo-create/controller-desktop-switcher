//! Session de test des gestes : relie les événements evdev au moteur de gestes.
//! Aucune action n'est exécutée ; on affiche seulement ce qui serait déclenché.

use gestures::{Binding, BindingId, ButtonId, Edge, Engine, EngineConfig, Gesture, Input, Output, SuppressReason, TriggerThreshold};
use input::codes::{abs_name, parse_abs_code, parse_key_code, EV_ABS, EV_KEY, EV_SYN, SYN_DROPPED};
use input::linux::{AbsInfo, RawEvent};

use super::describe::key_label;

const ABS_FLAG: u32 = 0x1_0000;

/// Bouton ou gâchette ciblé par un raccourci.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Key(u16),
    Axis(u16),
}

impl Target {
    pub fn parse(s: &str) -> Option<Target> {
        let t = s.trim();
        if t.to_ascii_uppercase().starts_with("ABS_") {
            return parse_abs_code(t).map(Target::Axis);
        }
        parse_key_code(t).map(Target::Key)
    }

    pub fn button_id(self) -> ButtonId {
        match self {
            Target::Key(c) => ButtonId(u32::from(c)),
            Target::Axis(c) => ButtonId(ABS_FLAG | u32::from(c)),
        }
    }

    pub fn label(self) -> String {
        match self {
            Target::Key(c) => key_label(c),
            Target::Axis(c) => format!("{} (gâchette, seuil 60 %)", abs_name(c)),
        }
    }

    /// Ce que le jeu reçoit de ce bouton : toujours la pression, mais certains boutons
    /// sont rarement utilisés en jeu.
    pub fn game_exposure(self) -> &'static str {
        match self {
            Target::Key(167) | Target::Key(0x13c) => {
                "rarement utilisé par les jeux (Steam ou la Game Bar peuvent l'utiliser)"
            }
            Target::Key(c) if (0x2c0..=0x2e7).contains(&c) => {
                "bouton supplémentaire : souvent ignoré par les jeux, à vérifier dans le tien"
            }
            _ => "utilisé par la plupart des jeux : le jeu recevra AUSSI cette pression",
        }
    }
}

/// Raccourci de test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecKind {
    Single(Target),
    Double(Target),
    Combo(Target, Target),
}

impl SpecKind {
    pub fn targets(self) -> Vec<Target> {
        match self {
            SpecKind::Single(t) | SpecKind::Double(t) => vec![t],
            SpecKind::Combo(a, b) => vec![a, b],
        }
    }

    pub fn gesture(self) -> Gesture {
        match self {
            SpecKind::Single(t) => Gesture::SingleClick(t.button_id()),
            SpecKind::Double(t) => Gesture::DoubleClick(t.button_id()),
            SpecKind::Combo(m, b) => Gesture::HoldCombo { modifier: m.button_id(), button: b.button_id() },
        }
    }

    pub fn describe(self) -> String {
        match self {
            SpecKind::Single(t) => format!("Simple clic {}", t.label()),
            SpecKind::Double(t) => format!("Double clic {}", t.label()),
            SpecKind::Combo(m, b) => format!("{} maintenu + {}", m.label(), b.label()),
        }
    }
}

pub fn parse_pair(s: &str) -> Option<(Target, Target)> {
    let (a, b) = s.split_once('+')?;
    Some((Target::parse(a)?, Target::parse(b)?))
}

/// Options de `cds-probe gestures`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub specs: Vec<SpecKind>,
    pub emergency: Option<(Target, Target)>,
    pub window_ms: Option<u64>,
}

/// Analyse les options de `gestures`.
pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut specs = Vec::new();
    let mut emergency = None;
    let mut window = None;
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let value = || args.get(i + 1).map(String::as_str).ok_or(format!("valeur manquante après {flag}"));
        match flag {
            "--double" | "--simple" => {
                let v = value()?;
                let t = Target::parse(v).ok_or(format!("code inconnu « {v} »"))?;
                specs.push(if flag == "--double" { SpecKind::Double(t) } else { SpecKind::Single(t) });
                i += 2;
            }
            "--combo" | "--urgence" => {
                let v = value()?;
                let (a, b) = parse_pair(v).ok_or(format!("combinaison invalide « {v} » (forme attendue : A+B)"))?;
                if flag == "--combo" {
                    specs.push(SpecKind::Combo(a, b));
                } else {
                    emergency = Some((a, b));
                }
                i += 2;
            }
            "--delai" => {
                let v = value()?;
                window = Some(v.parse().map_err(|_| format!("délai invalide « {v} »"))?);
                i += 2;
            }
            _ => i += 1,
        }
    }
    Ok(Options { specs, emergency, window_ms: window })
}

/// Raccourcis de test par défaut (uniquement ceux dont les codes sont annoncés).
pub fn default_specs() -> Vec<SpecKind> {
    use input::codes::{BTN_SELECT, BTN_THUMBL, BTN_THUMBR, KEY_RECORD};
    vec![
        SpecKind::Double(Target::Key(BTN_THUMBR)),
        SpecKind::Double(Target::Key(BTN_THUMBL)),
        SpecKind::Combo(Target::Key(BTN_SELECT), Target::Key(BTN_THUMBR)),
        SpecKind::Combo(Target::Key(BTN_SELECT), Target::Key(BTN_THUMBL)),
        SpecKind::Single(Target::Key(KEY_RECORD)),
    ]
}

pub fn target_available(t: Target, keys: &[u16], abs: &[u16]) -> bool {
    match t {
        Target::Key(c) => keys.contains(&c),
        Target::Axis(c) => abs.contains(&c),
    }
}

struct TriggerState {
    code: u16,
    range: Option<AbsInfo>,
    threshold: TriggerThreshold,
}

pub struct Session {
    engine: Engine,
    specs: Vec<SpecKind>,
    triggers: Vec<TriggerState>,
    t0: u64,
}

impl Session {
    pub fn new(cfg: EngineConfig, specs: Vec<SpecKind>, emergency: Option<(Target, Target)>, ranges: &[AbsInfo], t0: u64) -> Self {
        let bindings: Vec<Binding> = specs
            .iter()
            .enumerate()
            .map(|(i, s)| Binding { id: BindingId(i as u32), gesture: s.gesture() })
            .collect();
        let mut axes: Vec<u16> = specs
            .iter()
            .flat_map(|s| s.targets())
            .chain(emergency.into_iter().flat_map(|(a, b)| [a, b]))
            .filter_map(|t| match t {
                Target::Axis(c) => Some(c),
                Target::Key(_) => None,
            })
            .collect();
        axes.sort_unstable();
        axes.dedup();
        let triggers = axes
            .into_iter()
            .map(|code| TriggerState {
                code,
                range: ranges.iter().copied().find(|r| r.code == code),
                threshold: TriggerThreshold::default(),
            })
            .collect();
        let engine = Engine::new(cfg, &bindings, emergency.map(|(a, b)| (a.button_id(), b.button_id())));
        Self { engine, specs, triggers, t0 }
    }

    pub fn issues(&self, emergency: Option<(Target, Target)>) -> Vec<String> {
        let bindings: Vec<Binding> = self
            .specs
            .iter()
            .enumerate()
            .map(|(i, s)| Binding { id: BindingId(i as u32), gesture: s.gesture() })
            .collect();
        gestures::find_issues(&bindings, emergency.map(|(a, b)| (a.button_id(), b.button_id())))
            .iter()
            .map(|issue| {
                let name = |id: BindingId| self.specs.get(id.0 as usize).map(|s| s.describe()).unwrap_or_default();
                match *issue {
                    gestures::Issue::Duplicate { first, .. } => format!("Doublon : « {} » est configuré deux fois.", name(first)),
                    gestures::Issue::OverlapsEmergency { binding } => {
                        format!("« {} » utilise les boutons de la combinaison d'urgence.", name(binding))
                    }
                    gestures::Issue::SingleDelayedByDouble { single, .. } => format!(
                        "« {} » attendra la fin du délai de double clic avant de se déclencher.",
                        name(single)
                    ),
                }
            })
            .collect()
    }

    pub fn next_deadline(&self) -> Option<u64> {
        self.engine.next_deadline()
    }

    fn stamp(&self, t: u64) -> String {
        format!("[{:>9.3} s]", t.saturating_sub(self.t0) as f64 / 1000.0)
    }

    fn render(&self, outputs: Vec<Output>) -> Vec<String> {
        outputs
            .into_iter()
            .map(|o| match o {
                Output::Gesture { binding, t_ms } => format!(
                    "{} RECONNU  {} — mode test : aucune action exécutée",
                    self.stamp(t_ms),
                    self.specs[binding.0 as usize].describe()
                ),
                Output::Suppressed { binding, t_ms, reason } => format!(
                    "{} IGNORÉ   {} ({})",
                    self.stamp(t_ms),
                    self.specs[binding.0 as usize].describe(),
                    match reason {
                        SuppressReason::Cooldown => "temps de repos après l'action précédente",
                        SuppressReason::RateLimit => "trop d'actions en une minute",
                        SuppressReason::Disabled => "raccourcis désactivés par la combinaison d'urgence",
                    }
                ),
                Output::EmergencyToggled { enabled, t_ms } => format!(
                    "{} URGENCE  raccourcis {}",
                    self.stamp(t_ms),
                    if enabled { "RÉACTIVÉS" } else { "DÉSACTIVÉS" }
                ),
            })
            .collect()
    }

    /// Traite des événements lus à l'instant `now` (horloge monotone).
    ///
    /// Si plusieurs événements arrivent dans la même lecture, leurs écarts
    /// réels sont conservés grâce aux horodatages du noyau : un double clic lu
    /// en un seul lot reste un double clic.
    pub fn handle(&mut self, events: &[RawEvent], now: u64) -> Vec<String> {
        let mut outputs = Vec::new();
        let mut notes = Vec::new();
        let latest = events.iter().map(RawEvent::time_ms).max().unwrap_or(0);
        for e in events {
            let now = now.saturating_sub(latest.saturating_sub(e.time_ms()));
            match e.type_ {
                EV_KEY if e.value == 0 || e.value == 1 => {
                    let edge = if e.value == 1 { Edge::Press } else { Edge::Release };
                    outputs.extend(self.engine.feed(Input::Button { t_ms: now, button: ButtonId(u32::from(e.code)), edge }));
                }
                EV_ABS => {
                    if let Some(tr) = self.triggers.iter_mut().find(|t| t.code == e.code) {
                        let norm = match tr.range {
                            Some(r) => gestures::normalize(e.value, r.min, r.max),
                            None => gestures::normalize(e.value, 0, 255),
                        };
                        if let Some(edge) = tr.threshold.update(norm) {
                            let button = Target::Axis(tr.code).button_id();
                            outputs.extend(self.engine.feed(Input::Button { t_ms: now, button, edge }));
                        }
                    }
                }
                EV_SYN if e.code == SYN_DROPPED => {
                    notes.push(format!("{} [!] événements perdus par le noyau : gestes en cours annulés", self.stamp(now)));
                    outputs.extend(self.disconnect_outputs(now));
                }
                _ => {}
            }
        }
        let mut lines = self.render(outputs);
        lines.extend(notes);
        lines
    }

    fn disconnect_outputs(&mut self, now: u64) -> Vec<Output> {
        for t in &mut self.triggers {
            t.threshold.reset();
        }
        self.engine.feed(Input::Disconnect { t_ms: now })
    }

    pub fn disconnect(&mut self, now: u64) -> Vec<String> {
        let outputs = self.disconnect_outputs(now);
        self.render(outputs)
    }

    pub fn tick(&mut self, now: u64) -> Vec<String> {
        let outputs = self.engine.tick(now);
        self.render(outputs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use input::codes::{BTN_SELECT, BTN_START, BTN_THUMBR};

    fn key(code: u16, value: i32) -> RawEvent {
        RawEvent { sec: 0, usec: 0, type_: EV_KEY, code, value }
    }
    fn abs(code: u16, value: i32) -> RawEvent {
        RawEvent { sec: 0, usec: 0, type_: EV_ABS, code, value }
    }
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn parse_targets() {
        assert_eq!(Target::parse("BTN_THUMBR"), Some(Target::Key(0x13e)));
        assert_eq!(Target::parse("abs_z"), Some(Target::Axis(2)));
        assert_eq!(Target::parse("0x13d"), Some(Target::Key(0x13d)));
        assert_eq!(Target::parse("truc"), None);
        assert_eq!(parse_pair("BTN_SELECT+BTN_THUMBR"), Some((Target::Key(0x13a), Target::Key(0x13e))));
        assert_eq!(parse_pair("BTN_SELECT"), None);
    }

    #[test]
    fn parse_cli_options() {
        let Options { specs, emergency, window_ms: window } =
            parse_options(&s(&["5", "--double", "BTN_THUMBR", "--combo", "BTN_SELECT+BTN_THUMBL", "--urgence", "BTN_SELECT+BTN_START", "--delai", "350"])).unwrap();
        assert_eq!(specs, vec![SpecKind::Double(Target::Key(0x13e)), SpecKind::Combo(Target::Key(0x13a), Target::Key(0x13d))]);
        assert_eq!(emergency, Some((Target::Key(0x13a), Target::Key(0x13b))));
        assert_eq!(window, Some(350));
        assert!(parse_options(&s(&["--double"])).is_err());
        assert!(parse_options(&s(&["--double", "zz"])).is_err());
        assert!(parse_options(&s(&["--combo", "BTN_SELECT"])).is_err());
    }

    #[test]
    fn exposure_warnings() {
        assert!(Target::Key(BTN_THUMBR).game_exposure().contains("AUSSI"));
        assert!(Target::Key(167).game_exposure().contains("rarement"));
        assert!(Target::Key(0x2c4).game_exposure().contains("supplémentaire"));
    }

    #[test]
    fn double_click_r3_from_evdev_events() {
        let mut session = Session::new(EngineConfig::default(), vec![SpecKind::Double(Target::Key(BTN_THUMBR))], None, &[], 0);
        assert!(session.handle(&[key(BTN_THUMBR, 1)], 1_000).is_empty());
        // Les répétitions (valeur 2) sont ignorées.
        assert!(session.handle(&[key(BTN_THUMBR, 2)], 1_020).is_empty());
        assert!(session.handle(&[key(BTN_THUMBR, 0)], 1_060).is_empty());
        assert!(session.handle(&[key(BTN_THUMBR, 1)], 1_150).is_empty());
        let lines = session.handle(&[key(BTN_THUMBR, 0)], 1_210);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("RECONNU") && lines[0].contains("aucune action exécutée"), "{}", lines[0]);
    }

    #[test]
    fn double_click_read_in_a_single_batch_keeps_real_spacing() {
        let at = |ms: i64, value: i32| RawEvent { sec: 100 + ms / 1000, usec: (ms % 1000) * 1000, type_: EV_KEY, code: BTN_THUMBR, value };
        let mut session = Session::new(EngineConfig::default(), vec![SpecKind::Double(Target::Key(BTN_THUMBR))], None, &[], 0);
        let batch = [at(0, 1), at(60, 0), at(150, 1), at(210, 0)];
        let lines = session.handle(&batch, 5_000);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("[    5.000 s]"), "{}", lines[0]);
    }

    #[test]
    fn default_specs_recognise_view_plus_r3_from_evdev_events() {
        let emergency = Some((Target::Key(BTN_SELECT), Target::Key(BTN_START)));
        let mut session = Session::new(EngineConfig::default(), default_specs(), emergency, &[], 0);
        assert!(session.handle(&[key(BTN_SELECT, 1)], 1_000).is_empty());
        let lines = session.handle(&[key(BTN_THUMBR, 1)], 1_400);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("maintenu") && lines[0].contains("BTN_THUMBR"), "{}", lines[0]);
        // Relâchements : ni simple ni double clic parasite.
        assert!(session.handle(&[key(BTN_THUMBR, 0)], 1_450).is_empty());
        assert!(session.handle(&[key(BTN_SELECT, 0)], 1_500).is_empty());
        assert!(session.tick(5_000).is_empty());
    }

    #[test]
    fn trigger_double_click_uses_threshold() {
        let rt = AbsInfo { code: 5, value: 0, min: 0, max: 1023, fuzz: 0, flat: 0, resolution: 0 };
        let mut session = Session::new(EngineConfig::default(), vec![SpecKind::Double(Target::Axis(5))], None, &[rt], 0);
        let mut lines = Vec::new();
        for (t, v) in [(0, 300), (10, 700), (60, 500), (70, 300), (150, 900), (200, 100)] {
            lines.extend(session.handle(&[abs(5, v)], t));
        }
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("ABS_RZ"));
    }

    #[test]
    fn emergency_and_drop_are_reported() {
        let emergency = Some((Target::Key(BTN_SELECT), Target::Key(BTN_START)));
        let mut session = Session::new(EngineConfig::default(), vec![], emergency, &[], 0);
        session.handle(&[key(BTN_SELECT, 1), key(BTN_START, 1)], 100);
        assert_eq!(session.next_deadline(), Some(3_100));
        let lines = session.tick(3_100);
        assert!(lines[0].contains("DÉSACTIVÉS"), "{lines:?}");
        let lines = session.handle(&[RawEvent { sec: 0, usec: 0, type_: EV_SYN, code: SYN_DROPPED, value: 0 }], 4_000);
        assert!(lines[0].contains("perdus"));
    }

    #[test]
    fn issues_are_described() {
        let specs = vec![SpecKind::Single(Target::Key(BTN_THUMBR)), SpecKind::Double(Target::Key(BTN_THUMBR))];
        let session = Session::new(EngineConfig::default(), specs, None, &[], 0);
        let issues = session.issues(None);
        assert_eq!(issues.len(), 1);
        assert!(issues[0].contains("attendra"));
    }

    #[test]
    fn availability() {
        assert!(target_available(Target::Key(0x13e), &[0x13e], &[]));
        assert!(!target_available(Target::Key(167), &[0x13e], &[]));
        assert!(target_available(Target::Axis(5), &[], &[2, 5]));
    }
}
