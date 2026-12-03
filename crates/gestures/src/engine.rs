use std::collections::{BTreeMap, VecDeque};

use crate::{Binding, BindingId, ButtonId, Edge, EngineConfig, Gesture, Input, Output, SuppressReason};

/// Étape du clic en cours pour un bouton.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    /// Premier appui en cours.
    Down1 {
        t_down: u64,
    },
    /// Premier clic terminé, attente d'un second appui (seulement si un double clic est configuré).
    Up1 {
        t_up: u64,
    },
    /// Second appui en cours.
    Down2 {
        t_down: u64,
    },
}

#[derive(Debug, Clone, Copy)]
struct ButtonState {
    down: bool,
    down_since: u64,
    last_edge_ms: Option<u64>,
    phase: Phase,
    /// L'appui en cours a servi à une combinaison : son relâchement ne compte pas comme clic.
    consumed: bool,
}

impl Default for ButtonState {
    fn default() -> Self {
        Self { down: false, down_since: 0, last_edge_ms: None, phase: Phase::Idle, consumed: false }
    }
}

/// Moteur de gestes. Voir les tests en bas de fichier pour le comportement exact.
///
/// Le moteur ne lit pas d'horloge : l'appelant fournit les horodatages et
/// appelle [`Engine::tick`] à l'échéance donnée par [`Engine::next_deadline`].
/// [`Engine::feed`] traite d'abord les échéances dépassées, donc un appel
/// tardif à `tick` ne perd aucun geste.
#[derive(Debug)]
pub struct Engine {
    cfg: EngineConfig,
    singles: BTreeMap<ButtonId, BindingId>,
    doubles: BTreeMap<ButtonId, BindingId>,
    combos: Vec<(ButtonId, ButtonId, BindingId)>,
    emergency: Option<(ButtonId, ButtonId)>,
    states: BTreeMap<ButtonId, ButtonState>,
    enabled: bool,
    last_fire_ms: Option<u64>,
    fire_times: VecDeque<u64>,
    emergency_armed_at: Option<u64>,
    emergency_fired: bool,
}

impl Engine {
    /// En cas de doublon, le premier raccourci l'emporte ; [`crate::find_issues`] le signale.
    pub fn new(cfg: EngineConfig, bindings: &[Binding], emergency: Option<(ButtonId, ButtonId)>) -> Self {
        let mut singles = BTreeMap::new();
        let mut doubles = BTreeMap::new();
        let mut combos = Vec::new();
        for binding in bindings {
            match binding.gesture {
                Gesture::SingleClick(b) => {
                    singles.entry(b).or_insert(binding.id);
                }
                Gesture::DoubleClick(b) => {
                    doubles.entry(b).or_insert(binding.id);
                }
                Gesture::HoldCombo { modifier, button } => {
                    if !combos.iter().any(|&(m, b, _)| m == modifier && b == button) {
                        combos.push((modifier, button, binding.id));
                    }
                }
            }
        }
        Self {
            cfg,
            singles,
            doubles,
            combos,
            emergency,
            states: BTreeMap::new(),
            enabled: true,
            last_fire_ms: None,
            fire_times: VecDeque::new(),
            emergency_armed_at: None,
            emergency_fired: false,
        }
    }

    /// `false` après la combinaison d'urgence : les gestes sont reconnus mais pas transmis.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn feed(&mut self, input: Input) -> Vec<Output> {
        match input {
            Input::Disconnect { t_ms } => {
                let out = self.tick(t_ms);
                self.states.clear();
                self.emergency_armed_at = None;
                self.emergency_fired = false;
                out
            }
            Input::Button { t_ms, button, edge } => {
                let mut out = self.tick(t_ms);
                if self.accept_edge(t_ms, button, edge) {
                    self.update_emergency(t_ms);
                    match edge {
                        Edge::Press => self.on_press(t_ms, button, &mut out),
                        Edge::Release => self.on_release(t_ms, button, &mut out),
                    }
                }
                out
            }
        }
    }

    pub fn tick(&mut self, now_ms: u64) -> Vec<Output> {
        let mut out = Vec::new();
        let window = self.cfg.double_click_window_ms;
        let mut expired: Vec<(u64, ButtonId)> = self
            .states
            .iter()
            .filter_map(|(&b, s)| match s.phase {
                Phase::Up1 { t_up } if t_up + window < now_ms => Some((t_up + window + 1, b)),
                _ => None,
            })
            .collect();
        expired.sort_unstable();
        for (deadline, b) in expired {
            if let Some(s) = self.states.get_mut(&b) {
                s.phase = Phase::Idle;
            }
            if let Some(&id) = self.singles.get(&b) {
                out.push(self.fire(id, deadline));
            }
        }

        if let Some(armed) = self.emergency_armed_at {
            let deadline = armed + self.cfg.emergency_hold_ms;
            if !self.emergency_fired && deadline <= now_ms {
                self.emergency_fired = true;
                self.enabled = !self.enabled;
                for s in self.states.values_mut() {
                    s.phase = Phase::Idle;
                    s.consumed = s.down;
                }
                out.push(Output::EmergencyToggled { enabled: self.enabled, t_ms: deadline });
            }
        }
        out
    }

    /// Prochain instant où [`Engine::tick`] doit être appelé, ou `None` si rien n'est en attente.
    pub fn next_deadline(&self) -> Option<u64> {
        let window = self.cfg.double_click_window_ms;
        let clicks = self.states.values().filter_map(|s| match s.phase {
            Phase::Up1 { t_up } => Some(t_up + window + 1),
            _ => None,
        });
        let emergency = match self.emergency_armed_at {
            Some(armed) if !self.emergency_fired => Some(armed + self.cfg.emergency_hold_ms),
            _ => None,
        };
        clicks.chain(emergency).min()
    }

    /// Filtre les fronts redondants et les rebonds ; met à jour l'état si le front est retenu.
    fn accept_edge(&mut self, t: u64, button: ButtonId, edge: Edge) -> bool {
        let debounce = self.cfg.debounce_ms;
        let s = self.states.entry(button).or_default();
        let pressing = edge == Edge::Press;
        if s.down == pressing {
            return false;
        }
        if let Some(last) = s.last_edge_ms {
            if t.saturating_sub(last) < debounce {
                return false;
            }
        }
        s.down = pressing;
        s.last_edge_ms = Some(t);
        if pressing {
            s.down_since = t;
            s.consumed = false;
        }
        true
    }

    fn is_down(&self, b: ButtonId) -> bool {
        self.states.get(&b).is_some_and(|s| s.down)
    }

    fn update_emergency(&mut self, t: u64) {
        let Some((a, b)) = self.emergency else { return };
        if self.is_down(a) && self.is_down(b) {
            if self.emergency_armed_at.is_none() {
                self.emergency_armed_at = Some(t);
                self.emergency_fired = false;
            }
        } else {
            self.emergency_armed_at = None;
            self.emergency_fired = false;
        }
    }

    fn on_press(&mut self, t: u64, button: ButtonId, out: &mut Vec<Output>) {
        let combo = self
            .combos
            .iter()
            .copied()
            .find(|&(modifier, b, _)| b == button && self.states.get(&modifier).is_some_and(|m| m.down && m.down_since < t));
        if let Some((modifier, _, id)) = combo {
            for b in [modifier, button] {
                if let Some(s) = self.states.get_mut(&b) {
                    s.consumed = true;
                    s.phase = Phase::Idle;
                }
            }
            out.push(self.fire(id, t));
            return;
        }

        let window = self.cfg.double_click_window_ms;
        let s = self.states.entry(button).or_default();
        s.phase = match s.phase {
            Phase::Up1 { t_up } if t.saturating_sub(t_up) <= window => Phase::Down2 { t_down: t },
            _ => Phase::Down1 { t_down: t },
        };
    }

    fn on_release(&mut self, t: u64, button: ButtonId, out: &mut Vec<Output>) {
        let max_press = self.cfg.max_press_ms;
        let has_double = self.doubles.contains_key(&button);
        let s = self.states.entry(button).or_default();
        let phase = s.phase;
        s.phase = Phase::Idle;
        if s.consumed {
            s.consumed = false;
            return;
        }
        match phase {
            Phase::Down1 { t_down } if t.saturating_sub(t_down) <= max_press => {
                if has_double {
                    s.phase = Phase::Up1 { t_up: t };
                } else if let Some(&id) = self.singles.get(&button) {
                    out.push(self.fire(id, t));
                }
            }
            Phase::Down2 { t_down } if t.saturating_sub(t_down) <= max_press => {
                if let Some(&id) = self.doubles.get(&button) {
                    out.push(self.fire(id, t));
                }
            }
            // Appui trop long (maintien) ou état incohérent : aucun geste.
            _ => {}
        }
    }

    /// Applique désactivation, temps de repos et limite par minute.
    fn fire(&mut self, binding: BindingId, t: u64) -> Output {
        if !self.enabled {
            return Output::Suppressed { binding, t_ms: t, reason: SuppressReason::Disabled };
        }
        if let Some(last) = self.last_fire_ms {
            if t.saturating_sub(last) < self.cfg.cooldown_ms {
                return Output::Suppressed { binding, t_ms: t, reason: SuppressReason::Cooldown };
            }
        }
        while self.fire_times.front().is_some_and(|&f| t.saturating_sub(f) >= 60_000) {
            self.fire_times.pop_front();
        }
        if self.fire_times.len() >= self.cfg.max_actions_per_minute as usize {
            return Output::Suppressed { binding, t_ms: t, reason: SuppressReason::RateLimit };
        }
        self.fire_times.push_back(t);
        self.last_fire_ms = Some(t);
        Output::Gesture { binding, t_ms: t }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Edge, Gesture, SuppressReason};

    const R3: ButtonId = ButtonId(0x13e);
    const L3: ButtonId = ButtonId(0x13d);
    const VIEW: ButtonId = ButtonId(0x13a);
    const MENU: ButtonId = ButtonId(0x13b);

    const B_SINGLE: BindingId = BindingId(1);
    const B_DOUBLE: BindingId = BindingId(2);
    const B_COMBO: BindingId = BindingId(3);
    const B_DOUBLE_L3: BindingId = BindingId(4);

    fn engine(bindings: &[Binding]) -> Engine {
        Engine::new(EngineConfig::default(), bindings, Some((VIEW, MENU)))
    }
    fn b(id: BindingId, gesture: Gesture) -> Binding {
        Binding { id, gesture }
    }
    fn press(e: &mut Engine, t: u64, btn: ButtonId) -> Vec<Output> {
        e.feed(Input::Button { t_ms: t, button: btn, edge: Edge::Press })
    }
    fn release(e: &mut Engine, t: u64, btn: ButtonId) -> Vec<Output> {
        e.feed(Input::Button { t_ms: t, button: btn, edge: Edge::Release })
    }
    /// Envoie une suite (t, bouton, appui?) et renvoie toutes les sorties, tick final compris.
    fn run(e: &mut Engine, seq: &[(u64, ButtonId, bool)], end: u64) -> Vec<Output> {
        let mut out = Vec::new();
        for &(t, btn, down) in seq {
            out.extend(if down { press(e, t, btn) } else { release(e, t, btn) });
        }
        out.extend(e.tick(end));
        out
    }
    fn fired(out: &[Output]) -> Vec<BindingId> {
        out.iter()
            .filter_map(|o| match o {
                Output::Gesture { binding, .. } => Some(*binding),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn single_click_fires_immediately_when_no_double() {
        let mut e = engine(&[b(B_SINGLE, Gesture::SingleClick(R3))]);
        assert!(press(&mut e, 0, R3).is_empty());
        let out = release(&mut e, 80, R3);
        assert_eq!(out, vec![Output::Gesture { binding: B_SINGLE, t_ms: 80 }]);
    }

    #[test]
    fn double_click_fires_on_second_release() {
        let mut e = engine(&[b(B_DOUBLE, Gesture::DoubleClick(R3))]);
        assert!(press(&mut e, 0, R3).is_empty());
        assert!(release(&mut e, 60, R3).is_empty());
        assert!(press(&mut e, 200, R3).is_empty());
        let out = release(&mut e, 260, R3);
        assert_eq!(out, vec![Output::Gesture { binding: B_DOUBLE, t_ms: 260 }]);
    }

    #[test]
    fn single_click_alone_does_nothing_when_only_double_bound() {
        let mut e = engine(&[b(B_DOUBLE, Gesture::DoubleClick(R3))]);
        let out = run(&mut e, &[(0, R3, true), (60, R3, false)], 5_000);
        assert!(out.is_empty(), "{out:?}");
        assert_eq!(e.next_deadline(), None);
    }

    #[test]
    fn single_and_double_single_waits_for_window() {
        let bindings = [b(B_SINGLE, Gesture::SingleClick(R3)), b(B_DOUBLE, Gesture::DoubleClick(R3))];
        let mut e = engine(&bindings);
        assert!(press(&mut e, 0, R3).is_empty());
        assert!(release(&mut e, 60, R3).is_empty());
        // Délai inclusif : 60 + 300 = 360 est encore dans la fenêtre.
        assert!(e.tick(360).is_empty());
        assert_eq!(e.next_deadline(), Some(361));
        assert_eq!(e.tick(361), vec![Output::Gesture { binding: B_SINGLE, t_ms: 361 }]);

        // Et un vrai double clic ne déclenche pas le simple.
        let mut e = engine(&bindings);
        let out = run(&mut e, &[(0, R3, true), (60, R3, false), (150, R3, true), (210, R3, false)], 5_000);
        assert_eq!(fired(&out), vec![B_DOUBLE]);
    }

    #[test]
    fn second_press_too_late_is_new_sequence() {
        let mut e = engine(&[b(B_DOUBLE, Gesture::DoubleClick(R3))]);
        // Second appui 301 ms après le premier relâchement : trop tard.
        let out = run(&mut e, &[(0, R3, true), (60, R3, false), (361, R3, true), (420, R3, false)], 420);
        assert!(fired(&out).is_empty());
        // Mais ce second clic peut démarrer un nouveau double clic.
        let out = run(&mut e, &[(500, R3, true), (550, R3, false)], 550);
        assert_eq!(fired(&out), vec![B_DOUBLE]);
    }

    #[test]
    fn long_press_never_clicks() {
        let bindings = [b(B_SINGLE, Gesture::SingleClick(R3)), b(B_DOUBLE, Gesture::DoubleClick(R3))];
        let mut e = engine(&bindings);
        let out = run(&mut e, &[(0, R3, true), (251, R3, false)], 10_000);
        assert!(out.is_empty(), "{out:?}");
        // Joystick maintenu pendant une longue course, puis relâché.
        let out = run(&mut e, &[(20_000, R3, true), (35_000, R3, false)], 40_000);
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn second_press_held_cancels_double() {
        let mut e = engine(&[b(B_DOUBLE, Gesture::DoubleClick(R3))]);
        let out = run(&mut e, &[(0, R3, true), (60, R3, false), (150, R3, true), (900, R3, false)], 5_000);
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn triple_click_fires_once() {
        let mut e = engine(&[b(B_DOUBLE, Gesture::DoubleClick(R3))]);
        let seq = [
            (0, R3, true),
            (50, R3, false),
            (100, R3, true),
            (150, R3, false),
            (200, R3, true),
            (250, R3, false),
            (300, R3, true),
            (350, R3, false),
        ];
        let out = run(&mut e, &seq, 5_000);
        assert_eq!(fired(&out), vec![B_DOUBLE]);
        // Le quatrième clic complète un second double clic, bloqué par le repos.
        assert!(out.contains(&Output::Suppressed { binding: B_DOUBLE, t_ms: 350, reason: SuppressReason::Cooldown }));
    }

    #[test]
    fn bounce_is_ignored() {
        let mut e = engine(&[b(B_DOUBLE, Gesture::DoubleClick(R3))]);
        // Rebonds de contact de 3 et 5 ms à l'appui et au relâchement.
        let seq = [(0, R3, true), (3, R3, false), (5, R3, true), (60, R3, false), (63, R3, true), (66, R3, false)];
        let out = run(&mut e, &seq, 66);
        assert!(out.is_empty(), "un seul clic, pas de double : {out:?}");
        let out = run(&mut e, &[(150, R3, true), (200, R3, false)], 200);
        assert_eq!(fired(&out), vec![B_DOUBLE]);
    }

    #[test]
    fn redundant_edges_are_ignored() {
        let mut e = engine(&[b(B_SINGLE, Gesture::SingleClick(R3))]);
        assert!(release(&mut e, 0, R3).is_empty());
        assert!(press(&mut e, 100, R3).is_empty());
        assert!(press(&mut e, 120, R3).is_empty());
        assert_eq!(fired(&release(&mut e, 150, R3)), vec![B_SINGLE]);
    }

    #[test]
    fn hold_combo_fires_and_consumes_button() {
        let bindings = [
            b(B_COMBO, Gesture::HoldCombo { modifier: VIEW, button: R3 }),
            b(B_DOUBLE, Gesture::DoubleClick(R3)),
            b(B_SINGLE, Gesture::SingleClick(VIEW)),
        ];
        let mut e = engine(&bindings);
        assert!(press(&mut e, 0, VIEW).is_empty());
        let out = press(&mut e, 100, R3);
        assert_eq!(out, vec![Output::Gesture { binding: B_COMBO, t_ms: 100 }]);
        // View relâché à 200 ms (< 250 ms) : sans consommation, ce serait un simple clic View.
        // Ni le R3 de la combinaison ni View ne comptent comme clic.
        let out = run(&mut e, &[(150, R3, false), (200, VIEW, false), (2_000, R3, true), (2_050, R3, false)], 5_000);
        assert!(fired(&out).is_empty(), "{out:?}");
    }

    #[test]
    fn combo_requires_modifier_first() {
        let mut e = engine(&[b(B_COMBO, Gesture::HoldCombo { modifier: VIEW, button: R3 })]);
        let out = run(&mut e, &[(0, R3, true), (100, VIEW, true), (150, VIEW, false), (200, R3, false)], 5_000);
        assert!(out.is_empty(), "{out:?}");
        // Appuis au même instant : pas une combinaison maintenue.
        let out = run(&mut e, &[(6_000, VIEW, true), (6_000, R3, true), (6_100, R3, false), (6_100, VIEW, false)], 9_000);
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn cooldown_suppresses() {
        let bindings = [b(B_DOUBLE, Gesture::DoubleClick(R3)), b(B_DOUBLE_L3, Gesture::DoubleClick(L3))];
        let mut e = engine(&bindings);
        let out = run(&mut e, &[(0, R3, true), (50, R3, false), (100, R3, true), (150, R3, false)], 150);
        assert_eq!(fired(&out), vec![B_DOUBLE]);
        // 949 ms : encore dans le repos de 800 ms (150 + 800 = 950).
        let out = run(&mut e, &[(700, L3, true), (750, L3, false), (900, L3, true), (949, L3, false)], 949);
        assert_eq!(out, vec![Output::Suppressed { binding: B_DOUBLE_L3, t_ms: 949, reason: SuppressReason::Cooldown }]);
        let out = run(&mut e, &[(1_000, L3, true), (1_050, L3, false), (1_100, L3, true), (1_150, L3, false)], 1_150);
        assert_eq!(fired(&out), vec![B_DOUBLE_L3]);
    }

    #[test]
    fn rate_limit_suppresses() {
        let cfg = EngineConfig { cooldown_ms: 0, max_actions_per_minute: 3, ..Default::default() };
        let mut e = Engine::new(cfg, &[b(B_SINGLE, Gesture::SingleClick(R3))], None);
        let mut outs = Vec::new();
        for i in 0..5u64 {
            outs.extend(run(&mut e, &[(i * 1_000, R3, true), (i * 1_000 + 50, R3, false)], i * 1_000 + 50));
        }
        assert_eq!(fired(&outs).len(), 3);
        assert_eq!(outs.iter().filter(|o| matches!(o, Output::Suppressed { reason: SuppressReason::RateLimit, .. })).count(), 2);
        // Une minute après la première action, une place se libère.
        let out = run(&mut e, &[(60_000, R3, true), (60_050, R3, false)], 60_050);
        assert_eq!(fired(&out), vec![B_SINGLE]);
    }

    #[test]
    fn emergency_toggles_after_hold() {
        let mut e = engine(&[b(B_DOUBLE, Gesture::DoubleClick(R3))]);
        assert!(e.is_enabled());
        assert!(press(&mut e, 0, VIEW).is_empty());
        assert!(press(&mut e, 100, MENU).is_empty());
        assert_eq!(e.next_deadline(), Some(3_100));
        assert!(e.tick(3_099).is_empty());
        assert_eq!(e.tick(3_100), vec![Output::EmergencyToggled { enabled: false, t_ms: 3_100 }]);
        // Toujours maintenus : pas de second basculement.
        assert!(e.tick(10_000).is_empty());
        assert!(!e.is_enabled());
        // Relâcher puis maintenir à nouveau réactive.
        let out = run(&mut e, &[(10_100, VIEW, false), (10_100, MENU, false), (11_000, VIEW, true), (11_000, MENU, true)], 14_000);
        assert_eq!(out, vec![Output::EmergencyToggled { enabled: true, t_ms: 14_000 }]);
    }

    #[test]
    fn emergency_released_early_does_nothing() {
        let mut e = engine(&[]);
        let out = run(&mut e, &[(0, VIEW, true), (0, MENU, true), (2_999, MENU, false)], 10_000);
        assert!(out.is_empty(), "{out:?}");
        assert!(e.is_enabled());
    }

    #[test]
    fn disabled_engine_still_honours_emergency() {
        let mut e = engine(&[b(B_DOUBLE, Gesture::DoubleClick(R3))]);
        run(&mut e, &[(0, VIEW, true), (0, MENU, true)], 3_000);
        run(&mut e, &[(3_100, VIEW, false), (3_100, MENU, false)], 3_100);
        assert!(!e.is_enabled());
        let out = run(&mut e, &[(5_000, R3, true), (5_050, R3, false), (5_100, R3, true), (5_150, R3, false)], 5_150);
        assert_eq!(out, vec![Output::Suppressed { binding: B_DOUBLE, t_ms: 5_150, reason: SuppressReason::Disabled }]);
        let out = run(&mut e, &[(6_000, VIEW, true), (6_000, MENU, true)], 9_000);
        assert_eq!(out, vec![Output::EmergencyToggled { enabled: true, t_ms: 9_000 }]);
    }

    #[test]
    fn disconnect_mid_gesture_cancels() {
        let mut e = engine(&[b(B_DOUBLE, Gesture::DoubleClick(R3))]);
        let mut out = run(&mut e, &[(0, R3, true), (50, R3, false), (100, R3, true)], 100);
        out.extend(e.feed(Input::Disconnect { t_ms: 120 }));
        // Le relâchement qui arriverait d'une autre manette ou d'un état fantôme est sans effet.
        out.extend(run(&mut e, &[(130, R3, false)], 5_000));
        assert!(out.is_empty(), "{out:?}");
        assert_eq!(e.next_deadline(), None);
        // Après reconnexion, tout fonctionne normalement.
        let out = run(&mut e, &[(6_000, R3, true), (6_050, R3, false), (6_100, R3, true), (6_150, R3, false)], 6_150);
        assert_eq!(fired(&out), vec![B_DOUBLE]);
    }

    #[test]
    fn disconnect_cancels_emergency_hold() {
        let mut e = engine(&[]);
        run(&mut e, &[(0, VIEW, true), (0, MENU, true)], 1_000);
        assert!(e.feed(Input::Disconnect { t_ms: 1_500 }).is_empty());
        assert!(e.tick(10_000).is_empty());
        assert!(e.is_enabled());
    }

    #[test]
    fn late_feed_flushes_expired_single_first() {
        // L'appelant peut envoyer l'événement suivant sans avoir appelé tick à temps.
        let bindings = [b(B_SINGLE, Gesture::SingleClick(R3)), b(B_DOUBLE, Gesture::DoubleClick(R3))];
        let mut e = engine(&bindings);
        run(&mut e, &[(0, R3, true), (50, R3, false)], 50);
        let out = press(&mut e, 2_000, R3);
        assert_eq!(out, vec![Output::Gesture { binding: B_SINGLE, t_ms: 351 }]);
    }

    #[test]
    fn deadline_reports_pending_window() {
        let mut e = engine(&[b(B_DOUBLE, Gesture::DoubleClick(R3))]);
        assert_eq!(e.next_deadline(), None);
        run(&mut e, &[(1_000, R3, true), (1_040, R3, false)], 1_040);
        assert_eq!(e.next_deadline(), Some(1_341));
        e.tick(1_341);
        assert_eq!(e.next_deadline(), None);
    }

    #[test]
    fn rate_limit_counts_action_at_time_zero() {
        let cfg = EngineConfig { cooldown_ms: 0, max_actions_per_minute: 1, ..Default::default() };
        let mut e = Engine::new(cfg, &[b(B_SINGLE, Gesture::SingleClick(R3))], None);
        assert!(press(&mut e, 0, R3).is_empty());
        assert_eq!(fired(&release(&mut e, 40, R3)), vec![B_SINGLE]);
        let out = run(&mut e, &[(1_000, R3, true), (1_040, R3, false)], 1_040);
        assert!(matches!(out.as_slice(), [Output::Suppressed { reason: SuppressReason::RateLimit, .. }]));
    }

    #[test]
    fn random_sequences_never_panic_or_exceed_limits() {
        let bindings = [
            b(B_SINGLE, Gesture::SingleClick(L3)),
            b(B_DOUBLE, Gesture::DoubleClick(R3)),
            b(B_COMBO, Gesture::HoldCombo { modifier: VIEW, button: R3 }),
        ];
        let buttons = [R3, L3, VIEW, MENU];
        let mut seed: u64 = 0x5eed_cafe;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            seed >> 33
        };
        for _ in 0..50 {
            let mut e = engine(&bindings);
            let mut t = 0u64;
            let mut fires = Vec::new();
            for _ in 0..2_000 {
                t += next() % 400;
                let btn = buttons[(next() % 4) as usize];
                let edge = if next() % 2 == 0 { Edge::Press } else { Edge::Release };
                let mut out = e.feed(Input::Button { t_ms: t, button: btn, edge });
                if next() % 50 == 0 {
                    out.extend(e.feed(Input::Disconnect { t_ms: t }));
                }
                if let Some(d) = e.next_deadline() {
                    assert!(d > t, "aucune échéance déjà dépassée après feed : {d} <= {t}");
                }
                fires.extend(out.iter().filter_map(|o| match o {
                    Output::Gesture { t_ms, .. } => Some(*t_ms),
                    _ => None,
                }));
            }
            for w in fires.windows(2) {
                assert!(w[1] >= w[0] + 800, "repos respecté : {w:?}");
            }
            for (i, &f) in fires.iter().enumerate() {
                let in_minute = fires[i..].iter().take_while(|&&g| g < f + 60_000).count();
                assert!(in_minute <= 20, "limite par minute respectée");
            }
        }
    }

    #[test]
    fn unbound_buttons_produce_nothing() {
        let mut e = engine(&[b(B_DOUBLE, Gesture::DoubleClick(R3))]);
        let out = run(&mut e, &[(0, L3, true), (50, L3, false), (100, L3, true), (150, L3, false)], 5_000);
        assert!(out.is_empty());
    }
}
