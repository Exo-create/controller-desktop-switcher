//! Session de test des gestes : relie les événements evdev au moteur de gestes.
//! Aucune action n'est exécutée ; on affiche seulement ce qui serait déclenché.

use config::{GestureSpec, Target};
use gestures::evdev::{EvdevAdapter, EvdevEvent};
use gestures::{Binding, BindingId, Engine, EngineConfig, Input, Output, SuppressReason};
use input::codes::abs_name;
use input::linux::{AbsInfo, RawEvent};

use super::describe::key_label;

pub fn label(t: Target) -> String {
    match t {
        Target::Key(c) => key_label(c),
        Target::Axis(c) => format!("{} (gâchette, seuil 60 %)", abs_name(c)),
    }
}

/// Ce que le jeu reçoit de ce bouton : toujours la pression, mais certains boutons
/// sont rarement utilisés en jeu.
pub fn game_exposure(t: Target) -> &'static str {
    match t {
        Target::Key(167) | Target::Key(0x13c) => "rarement utilisé par les jeux (Steam ou la Game Bar peuvent l'utiliser)",
        Target::Key(c) if (0x2c0..=0x2e7).contains(&c) => {
            "bouton supplémentaire : souvent ignoré par les jeux, à vérifier dans le tien"
        }
        _ => "utilisé par la plupart des jeux : le jeu recevra AUSSI cette pression",
    }
}

pub fn describe(spec: GestureSpec) -> String {
    match spec {
        GestureSpec::Simple(t) => format!("Simple clic {}", label(t)),
        GestureSpec::Double(t) => format!("Double clic {}", label(t)),
        GestureSpec::Combo { maintenu, bouton } => format!("{} maintenu + {}", label(maintenu), label(bouton)),
    }
}

pub fn parse_pair(s: &str) -> Option<(Target, Target)> {
    let (a, b) = s.split_once('+')?;
    Some((Target::parse(a)?, Target::parse(b)?))
}

/// Options de `cds-probe gestures`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub specs: Vec<GestureSpec>,
    pub emergency: Option<(Target, Target)>,
    pub window_ms: Option<u64>,
}

/// Analyse les options de `gestures`.
pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let value = || args.get(i + 1).map(String::as_str).ok_or(format!("valeur manquante après {flag}"));
        match flag {
            "--double" | "--simple" => {
                let v = value()?;
                let t = Target::parse(v).ok_or(format!("code inconnu « {v} »"))?;
                o.specs.push(if flag == "--double" { GestureSpec::Double(t) } else { GestureSpec::Simple(t) });
                i += 2;
            }
            "--combo" | "--urgence" => {
                let v = value()?;
                let (a, b) = parse_pair(v).ok_or(format!("combinaison invalide « {v} » (forme attendue : A+B)"))?;
                if flag == "--combo" {
                    o.specs.push(GestureSpec::Combo { maintenu: a, bouton: b });
                } else {
                    o.emergency = Some((a, b));
                }
                i += 2;
            }
            "--delai" => {
                let v = value()?;
                o.window_ms = Some(v.parse().map_err(|_| format!("délai invalide « {v} »"))?);
                i += 2;
            }
            _ => i += 1,
        }
    }
    Ok(o)
}

/// Raccourcis de test par défaut (seuls ceux dont les codes sont annoncés seront utilisés).
pub fn default_specs() -> Vec<GestureSpec> {
    use input::codes::{BTN_SELECT, BTN_THUMBL, BTN_THUMBR, KEY_RECORD};
    vec![
        GestureSpec::Double(Target::Key(BTN_THUMBR)),
        GestureSpec::Double(Target::Key(BTN_THUMBL)),
        GestureSpec::Combo { maintenu: Target::Key(BTN_SELECT), bouton: Target::Key(BTN_THUMBR) },
        GestureSpec::Combo { maintenu: Target::Key(BTN_SELECT), bouton: Target::Key(BTN_THUMBL) },
        GestureSpec::Simple(Target::Key(KEY_RECORD)),
    ]
}

pub fn to_evdev(events: &[RawEvent]) -> Vec<EvdevEvent> {
    events.iter().map(|e| EvdevEvent { time_ms: e.time_ms(), type_: e.type_, code: e.code, value: e.value }).collect()
}

pub struct Session {
    engine: Engine,
    adapter: EvdevAdapter,
    specs: Vec<GestureSpec>,
    t0: u64,
}

fn bindings(specs: &[GestureSpec]) -> Vec<Binding> {
    specs.iter().enumerate().map(|(i, s)| Binding { id: BindingId(i as u32), gesture: s.gesture() }).collect()
}

impl Session {
    pub fn new(cfg: EngineConfig, specs: Vec<GestureSpec>, emergency: Option<(Target, Target)>, ranges: &[AbsInfo], t0: u64) -> Self {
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
        let axes: Vec<(u16, Option<(i32, i32)>)> =
            axes.into_iter().map(|c| (c, ranges.iter().find(|r| r.code == c).map(|r| (r.min, r.max)))).collect();
        let engine = Engine::new(cfg, &bindings(&specs), emergency.map(|(a, b)| (a.button_id(), b.button_id())));
        Self { engine, adapter: EvdevAdapter::new(&axes), specs, t0 }
    }

    pub fn issues(&self, emergency: Option<(Target, Target)>) -> Vec<String> {
        gestures::find_issues(&bindings(&self.specs), emergency.map(|(a, b)| (a.button_id(), b.button_id())))
            .iter()
            .map(|issue| {
                let name = |id: BindingId| self.specs.get(id.0 as usize).map(|s| describe(*s)).unwrap_or_default();
                match *issue {
                    gestures::Issue::Duplicate { first, .. } => format!("Doublon : « {} » est configuré deux fois.", name(first)),
                    gestures::Issue::OverlapsEmergency { binding } => {
                        format!("« {} » utilise les boutons de la combinaison d'urgence.", name(binding))
                    }
                    gestures::Issue::SingleDelayedByDouble { single, .. } => {
                        format!("« {} » attendra la fin du délai de double clic avant de se déclencher.", name(single))
                    }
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
                    describe(self.specs[binding.0 as usize])
                ),
                Output::Suppressed { binding, t_ms, reason } => format!(
                    "{} IGNORÉ   {} ({})",
                    self.stamp(t_ms),
                    describe(self.specs[binding.0 as usize]),
                    match reason {
                        SuppressReason::Cooldown => "temps de repos après l'action précédente",
                        SuppressReason::RateLimit => "trop d'actions en une minute",
                        SuppressReason::Disabled => "raccourcis désactivés par la combinaison d'urgence",
                    }
                ),
                Output::EmergencyToggled { enabled, t_ms } => {
                    format!("{} URGENCE  raccourcis {}", self.stamp(t_ms), if enabled { "RÉACTIVÉS" } else { "DÉSACTIVÉS" })
                }
            })
            .collect()
    }

    /// Traite des événements lus à l'instant `now` (horloge monotone).
    pub fn handle(&mut self, events: &[RawEvent], now: u64) -> Vec<String> {
        let mut outputs = Vec::new();
        let mut notes = Vec::new();
        for input in self.adapter.convert(&to_evdev(events), now) {
            if let Input::Disconnect { t_ms } = input {
                notes.push(format!("{} [!] événements perdus par le noyau : gestes en cours annulés", self.stamp(t_ms)));
            }
            outputs.extend(self.engine.feed(input));
        }
        let mut lines = self.render(outputs);
        lines.extend(notes);
        lines
    }

    pub fn disconnect(&mut self, now: u64) -> Vec<String> {
        self.adapter.reset();
        let outputs = self.engine.feed(Input::Disconnect { t_ms: now });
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
    use input::codes::{BTN_SELECT, BTN_START, BTN_THUMBR, EV_ABS, EV_KEY, EV_SYN, SYN_DROPPED};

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
        let o = parse_options(&s(&[
            "5", "--double", "BTN_THUMBR", "--combo", "BTN_SELECT+BTN_THUMBL", "--urgence", "BTN_SELECT+BTN_START", "--delai", "350",
        ]))
        .unwrap();
        assert_eq!(
            o.specs,
            vec![
                GestureSpec::Double(Target::Key(0x13e)),
                GestureSpec::Combo { maintenu: Target::Key(0x13a), bouton: Target::Key(0x13d) }
            ]
        );
        assert_eq!(o.emergency, Some((Target::Key(0x13a), Target::Key(0x13b))));
        assert_eq!(o.window_ms, Some(350));
        assert!(parse_options(&s(&["--double"])).is_err());
        assert!(parse_options(&s(&["--double", "zz"])).is_err());
        assert!(parse_options(&s(&["--combo", "BTN_SELECT"])).is_err());
    }

    #[test]
    fn exposure_warnings() {
        assert!(game_exposure(Target::Key(BTN_THUMBR)).contains("AUSSI"));
        assert!(game_exposure(Target::Key(167)).contains("rarement"));
        assert!(game_exposure(Target::Key(0x2c4)).contains("supplémentaire"));
    }

    #[test]
    fn double_click_r3_from_evdev_events() {
        let mut session = Session::new(EngineConfig::default(), vec![GestureSpec::Double(Target::Key(BTN_THUMBR))], None, &[], 0);
        assert!(session.handle(&[key(BTN_THUMBR, 1)], 1_000).is_empty());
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
        let mut session = Session::new(EngineConfig::default(), vec![GestureSpec::Double(Target::Key(BTN_THUMBR))], None, &[], 0);
        let lines = session.handle(&[at(0, 1), at(60, 0), at(150, 1), at(210, 0)], 5_000);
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
        assert!(session.handle(&[key(BTN_THUMBR, 0)], 1_450).is_empty());
        assert!(session.handle(&[key(BTN_SELECT, 0)], 1_500).is_empty());
        assert!(session.tick(5_000).is_empty());
    }

    #[test]
    fn trigger_double_click_uses_threshold() {
        let rt = AbsInfo { code: 5, value: 0, min: 0, max: 1023, fuzz: 0, flat: 0, resolution: 0 };
        let mut session = Session::new(EngineConfig::default(), vec![GestureSpec::Double(Target::Axis(5))], None, &[rt], 0);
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
        let specs = vec![GestureSpec::Simple(Target::Key(BTN_THUMBR)), GestureSpec::Double(Target::Key(BTN_THUMBR))];
        let session = Session::new(EngineConfig::default(), specs, None, &[], 0);
        let issues = session.issues(None);
        assert_eq!(issues.len(), 1);
        assert!(issues[0].contains("attendra"));
    }

    #[test]
    fn availability() {
        assert!(Target::Key(0x13e).available(&[0x13e], &[]));
        assert!(!Target::Key(167).available(&[0x13e], &[]));
        assert!(Target::Axis(5).available(&[], &[2, 5]));
    }
}
