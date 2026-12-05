//! État et logique de l'interface, sans terminal ni système : entièrement testable.
//!
//! Les touches produisent un `Effect` que `perform` applique (enregistrer,
//! démarrer ou redémarrer le service) au travers du trait `Service`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Enregistrement automatique : délai après la dernière modification (plusieurs appuis
/// rapprochés sur + ne redémarrent le service qu'une fois).
pub const AUTOSAVE_DELAY: Duration = Duration::from_secs(1);

use config::{Action, AppSpec, Config, Cycle, GestureSpec, IfFocused, Shortcut, Target};

use crate::fonts::{self, Probe, Shape};
use crate::notify::{Expect, Level, Notice, ServiceCheck};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Dashboard,
    Shortcuts,
    Apps,
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Dashboard, Tab::Shortcuts, Tab::Apps, Tab::Settings];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Dashboard => "Dashboard",
            Tab::Shortcuts => "Shortcuts",
            Tab::Apps => "Apps",
            Tab::Settings => "Settings",
        }
    }

    fn shifted(self, by: usize) -> Tab {
        let i = Tab::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Tab::ALL[(i + by) % Tab::ALL.len()]
    }
}

/// Fenêtre ouverte, proposée pour ajouter une application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenWindow {
    pub class: String,
    pub title: String,
    /// Bureau de la fenêtre (« 2 », « special:magic »).
    pub workspace: String,
    /// Commande du processus de la fenêtre, si lisible.
    pub launch: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Launch,
}

/// Formulaire de l'onglet Apps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppForm {
    /// Choix parmi les fenêtres ouvertes (`choices` : indices dans `windows`).
    Pick {
        choices: Vec<usize>,
        sel: usize,
    },
    Edit {
        index: usize,
        field: Field,
        text: String,
    },
}

/// Nom proposé à partir de la classe : « discord » → « Discord », « com.spotify.Client » → « Client ».
pub fn suggest_name(class: &str) -> String {
    let base = class.rsplit('.').next().unwrap_or(class);
    let base = if base.is_empty() { class } else { base };
    let mut chars = base.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => "App".into(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceState {
    Running,
    Stopped,
    Failed,
    /// systemd seulement (« activating ») ; sous Windows, le service est lancé ou non.
    #[cfg_attr(windows, allow(dead_code))]
    Starting,
    NotInstalled,
    Unknown(String),
}

impl ServiceState {
    pub fn describe(&self) -> String {
        match self {
            ServiceState::Running => "running".into(),
            ServiceState::Stopped => "stopped".into(),
            ServiceState::Failed => "failed (see the log below)".into(),
            ServiceState::Starting => "starting...".into(),
            ServiceState::NotInstalled => "not installed (install the package, see README)".into(),
            ServiceState::Unknown(s) => format!("unknown ({s})"),
        }
    }
}

/// Contrôle du service (systemd en vrai, factice dans les tests).
pub trait Service {
    fn state(&self) -> ServiceState;
    fn start(&self) -> Result<(), String>;
    fn stop(&self) -> Result<(), String>;
    fn restart(&self) -> Result<(), String>;
}

/// Une manette telle qu'affichée sur le tableau de bord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControllerRow {
    pub node: String,
    pub name: String,
    pub vid_pid: String,
    pub used: bool,
    pub note: String,
}

/// Assistant d'ajout de raccourci.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wizard {
    /// Attente du bouton sur la manette.
    Button,
    Gesture {
        button: Target,
        sel: usize,
    },
    /// Combinaison : attente du bouton à maintenir.
    Hold {
        button: Target,
    },
    Action {
        gesture: GestureSpec,
        sel: usize,
    },
    Number {
        gesture: GestureSpec,
        digits: String,
    },
    /// Choix de l'application à afficher.
    App {
        gesture: GestureSpec,
        sel: usize,
    },
}

pub const GESTURE_CHOICES: [&str; 3] = ["double click", "single click", "combo (hold another button, then this one)"];
/// Sous Windows : pas de bureaux virtuels, seulement les applications.
pub const WINDOWS_ACTION_CHOICES: [&str; 2] = ["show an app...", "back to the game"];
pub const ACTION_CHOICES: [&str; 6] =
    ["next workspace", "previous workspace", "last workspace", "workspace number...", "show an app...", "back to the game"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Up,
    Down,
    Left,
    Right,
    Enter,
    Esc,
    Tab,
    BackTab,
    Delete,
    Backspace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    None,
    Save,
    SaveAndQuit,
    StartStop,
    Restart,
}

/// Question oui / non en fenêtre surgissante.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    DeleteShortcut(usize),
    DeleteApp(usize),
    /// Tout remettre par défaut (réglages, applications, raccourcis).
    ResetAll,
    Quit,
}

/// Nom habituel d'un bouton de manette type Xbox, pour l'affichage.
pub fn friendly(t: Target) -> String {
    let usual = match t {
        Target::Key(0x130) => Some("A"),
        Target::Key(0x131) => Some("B"),
        Target::Key(0x133) => Some("X"),
        Target::Key(0x134) => Some("Y"),
        Target::Key(0x136) => Some("LB"),
        Target::Key(0x137) => Some("RB"),
        Target::Key(0x13a) => Some("View"),
        Target::Key(0x13b) => Some("Menu"),
        Target::Key(0x13c) => Some("Xbox"),
        Target::Key(0x13d) => Some("L3"),
        Target::Key(0x13e) => Some("R3"),
        Target::Key(167) => Some("Share"),
        Target::Key(0x220) => Some("D-pad up"),
        Target::Key(0x221) => Some("D-pad down"),
        Target::Key(0x222) => Some("D-pad left"),
        Target::Key(0x223) => Some("D-pad right"),
        Target::Axis(2) => Some("LT"),
        Target::Axis(5) => Some("RT"),
        _ => None,
    };
    match usual {
        Some(u) => format!("{u} ({})", t.name()),
        None => t.name(),
    }
}

pub fn if_focused_text(v: IfFocused) -> &'static str {
    match v {
        IfFocused::Back => "if already shown, go back to the game",
        IfFocused::Stay => "if already shown, stay on it",
    }
}

pub fn describe_gesture(g: GestureSpec) -> String {
    match g {
        GestureSpec::Single(t) => format!("single click {}", friendly(t)),
        GestureSpec::Double(t) => format!("double click {}", friendly(t)),
        GestureSpec::Combo { hold, button } => format!("hold {} + {}", friendly(hold), friendly(button)),
    }
}

/// Réglages modifiables : (libellé, valeur affichée).
pub const SETTINGS_COUNT: usize = 11;

pub struct App {
    pub tab: Tab,
    pub config: Config,
    pub saved: Config,
    pub config_path: PathBuf,
    pub service: ServiceState,
    pub hyprland: String,
    pub controllers: Vec<ControllerRow>,
    pub journal: VecDeque<String>,
    pub presses: VecDeque<String>,
    pub shortcut_sel: usize,
    pub setting_sel: usize,
    pub wizard: Option<Wizard>,
    /// Action déjà choisie (raccourci ajouté depuis l'onglet Apps) : l'assistant saute l'étape « action ».
    pub wizard_preset: Option<Action>,
    pub windows: Vec<OpenWindow>,
    pub app_sel: usize,
    pub app_form: Option<AppForm>,
    /// Notification affichée (voir `notify`).
    pub notice: Option<Notice>,
    /// Vérification en cours de l'état du service après une commande.
    pub service_check: Option<ServiceCheck>,
    pub confirm: Option<Confirm>,
    pub help: bool,
    /// Settings : la valeur sélectionnée est en cours de modification.
    pub setting_edit: bool,
    /// Moment de la dernière modification de la configuration (enregistrement automatique).
    pub last_edit: Option<Instant>,
    /// Indices sur la police du terminal (pour l'apparence arrondie ou carrée).
    pub probe: Probe,
    /// Interface pour Windows : pas d'actions de bureau virtuel (réglé par `main`, faux dans les tests).
    pub windows_mode: bool,
    pub quit: bool,
}

const MAX_LINES: usize = 200;

fn push_capped(q: &mut VecDeque<String>, line: String) {
    q.push_back(line);
    while q.len() > MAX_LINES {
        q.pop_front();
    }
}

impl App {
    pub fn new(config: Config, config_path: PathBuf, note: Option<String>) -> Self {
        Self {
            tab: Tab::Dashboard,
            saved: config.clone(),
            config,
            config_path,
            service: ServiceState::Unknown("checking".into()),
            hyprland: "checking...".into(),
            controllers: Vec::new(),
            journal: VecDeque::new(),
            presses: VecDeque::new(),
            shortcut_sel: 0,
            setting_sel: 0,
            wizard: None,
            wizard_preset: None,
            windows: Vec::new(),
            app_sel: 0,
            app_form: None,
            notice: note.map(|n| Notice::new(Level::Warning, n, Instant::now())),
            service_check: None,
            confirm: None,
            help: false,
            setting_edit: false,
            last_edit: None,
            probe: Probe::default(),
            windows_mode: false,
            quit: false,
        }
    }

    /// Actions proposées par l'assistant.
    pub fn action_choices(&self) -> &'static [&'static str] {
        if self.windows_mode {
            &WINDOWS_ACTION_CHOICES
        } else {
            &ACTION_CHOICES
        }
    }

    /// Action de bureau virtuel, impossible sous Windows.
    pub fn unavailable_here(&self, action: &Action) -> bool {
        self.windows_mode && !matches!(action, Action::FocusApp(_) | Action::BackToGame)
    }

    /// Apparence retenue et pourquoi.
    pub fn shape(&self) -> (Shape, String) {
        fonts::decide(self.config.look, &self.probe)
    }

    /// Affiche une notification et la garde dans le journal d'activité.
    pub fn notify(&mut self, level: Level, text: impl Into<String>) {
        self.show(Notice::new(level, text, Instant::now()));
    }

    fn show(&mut self, notice: Notice) {
        // L'historique garde les résultats, pas les messages neutres (« Cancelled. »).
        if matches!(notice.level, Level::Success | Level::Warning | Level::Error) {
            push_capped(&mut self.journal, format!("{} {}", notice.level.tag(), notice.text));
        }
        self.notice = Some(notice);
    }

    /// Texte de la notification actuelle (vide s'il n'y en a pas).
    #[cfg(test)]
    pub fn status(&self) -> &str {
        self.notice.as_ref().map(|n| n.text.as_str()).unwrap_or("")
    }

    /// Nouvel état du service ; termine la vérification en cours s'il y en a une.
    pub fn on_service_state(&mut self, state: ServiceState, now: Instant) {
        if let Some(check) = &mut self.service_check {
            if let Some(verdict) = check.update(&state, now) {
                self.service_check = None;
                self.show(verdict);
            }
        }
        self.service = state;
    }

    /// Raccourcis du contexte actuel, pour le pied de page.
    pub fn footer_keys(&self) -> Vec<(&'static str, &'static str)> {
        if self.help {
            return vec![("any key", "close help")];
        }
        match self.confirm {
            Some(Confirm::Quit) => return vec![("s", "save and quit"), ("q", "quit without saving"), ("Esc", "stay")],
            Some(Confirm::ResetAll) => return vec![("y", "reset"), ("n", "cancel")],
            Some(_) => return vec![("y", "delete"), ("n", "keep")],
            None => {}
        }
        match &self.wizard {
            Some(Wizard::Button | Wizard::Hold { .. }) => return vec![("controller", "press a button"), ("Esc", "cancel")],
            Some(Wizard::Number { .. }) => return vec![("0-9", "type"), ("Enter", "confirm"), ("Esc", "cancel")],
            Some(_) => return vec![("↑/↓", "choose"), ("Enter", "confirm"), ("Esc", "cancel")],
            None => {}
        }
        match &self.app_form {
            Some(AppForm::Pick { .. }) => return vec![("↑/↓", "choose"), ("Enter", "add"), ("Esc", "cancel")],
            Some(AppForm::Edit { .. }) => return vec![("type", "edit"), ("Enter", "confirm"), ("Esc", "cancel")],
            None => {}
        }
        if self.setting_edit {
            return vec![("←/→", "change value"), ("Enter", "done")];
        }
        // Seulement les touches qui font quelque chose maintenant.
        let mut keys: Vec<(&'static str, &'static str)> = Vec::new();
        match self.tab {
            Tab::Dashboard => match self.service {
                _ if self.service_check.is_some() => {}
                ServiceState::Running => keys.extend([("t", "stop service"), ("r", "restart service")]),
                ServiceState::NotInstalled => {}
                _ => keys.push(("t", "start service")),
            },
            Tab::Shortcuts => {
                keys.push(("a", "add"));
                if let Some(sc) = self.config.shortcuts.get(self.shortcut_sel) {
                    keys.push(("e", if sc.enabled { "disable" } else { "enable" }));
                    keys.push(("d", "delete"));
                }
            }
            Tab::Apps => {
                if let Some(app) = self.config.apps.get(self.app_sel) {
                    if app.enabled {
                        keys.push(("Enter", "add shortcut"));
                    }
                    keys.push(("a", "add app"));
                    keys.push(("e", if app.enabled { "disable" } else { "enable" }));
                    keys.extend([("n", "rename"), ("l", "launch command"), ("f", "second press"), ("d", "delete")]);
                } else if !self.pickable_windows().is_empty() {
                    keys.push(("a", "add app"));
                }
            }
            Tab::Settings => keys.extend([("↑/↓", "choose"), ("Enter", "change"), ("R", "reset all")]),
        }
        if self.dirty() {
            keys.push(("s", "save"));
        }
        keys.extend([("←/→", "tabs"), ("?", "help"), ("q", "quit")]);
        keys
    }

    pub fn dirty(&self) -> bool {
        self.config != self.saved
    }

    pub fn push_journal(&mut self, line: String) {
        push_capped(&mut self.journal, line);
    }

    /// Bouton pressé sur une manette (lecture passive par l'interface).
    pub fn on_press(&mut self, target: Target, device: &str) {
        push_capped(&mut self.presses, format!("{} on {device}", friendly(target)));
        match self.wizard.clone() {
            Some(Wizard::Button) => self.wizard = Some(Wizard::Gesture { button: target, sel: 0 }),
            Some(Wizard::Hold { button }) => {
                if target == button {
                    self.notify(Level::Warning, "The button to hold must be different: press another one.");
                } else {
                    self.gesture_chosen(GestureSpec::Combo { hold: target, button });
                }
            }
            _ => {}
        }
    }

    // ---- réglages -------------------------------------------------------

    pub fn setting_rows(&self) -> [(String, String); SETTINGS_COUNT] {
        let e = &self.config.engine;
        [
            ("Double-click delay".into(), format!("{} ms", e.double_click_window_ms)),
            ("Pause between two actions".into(), format!("{} ms", e.cooldown_ms)),
            ("Next / previous workspace".into(), self.config.cycle.describe().into()),
            ("Emergency combo hold time".into(), format!("{:.1} s", e.emergency_hold_ms as f64 / 1000.0)),
            ("Ignore virtual controllers (Steam)".into(), if self.config.ignore_virtual { "yes".into() } else { "no".into() }),
            ("Max actions per minute".into(), e.max_actions_per_minute.to_string()),
            ("Look (rounded or square)".into(), {
                let (shape, why) = self.shape();
                let shape = match shape {
                    Shape::Rounded => "rounded",
                    Shape::Square => "square",
                };
                match self.config.look {
                    config::Look::Auto => format!("auto: {shape} ({why})"),
                    other => other.name().to_string(),
                }
            }),
            ("Windows focus assist".into(), self.windows_only(if self.config.windows_focus_assist { "on" } else { "off" })),
            ("Windows controller input".into(), {
                let name = match self.config.windows_input {
                    config::WindowsInput::XInput => "XInput (Xbox and compatible)",
                    config::WindowsInput::RawInput => "Raw Input (PlayStation, other HID)",
                };
                self.windows_only(name)
            }),
            ("Updates".into(), self.config.updates.describe().to_string()),
            (
                "Autosave".into(),
                (if self.config.autosave { "on (saved and applied 1 s after a change)" } else { "off (press s to save)" }).to_string(),
            ),
        ]
    }

    /// Valeur d'un réglage propre à Windows, signalée comme telle ailleurs.
    fn windows_only(&self, value: &str) -> String {
        if self.windows_mode {
            value.to_string()
        } else {
            format!("{value} (Windows only)")
        }
    }

    fn step(value: u64, delta: i64, step: u64, min: u64, max: u64) -> u64 {
        let v = value as i64 + delta * step as i64;
        v.clamp(min as i64, max as i64) as u64
    }

    pub fn adjust_setting(&mut self, delta: i64) {
        let e = &mut self.config.engine;
        match self.setting_sel {
            0 => e.double_click_window_ms = Self::step(e.double_click_window_ms, delta, 25, 150, 600),
            1 => e.cooldown_ms = Self::step(e.cooldown_ms, delta, 100, 0, 3000),
            2 => {
                self.config.cycle = match self.config.cycle {
                    Cycle::Monitor => Cycle::All,
                    Cycle::All => Cycle::Monitor,
                }
            }
            3 => e.emergency_hold_ms = Self::step(e.emergency_hold_ms, delta, 500, 1000, 10_000),
            4 => self.config.ignore_virtual = !self.config.ignore_virtual,
            5 => e.max_actions_per_minute = Self::step(u64::from(e.max_actions_per_minute), delta, 5, 5, 60) as u32,
            6 => self.config.look = if delta > 0 { self.config.look.next() } else { self.config.look.previous() },
            7 => self.config.windows_focus_assist = !self.config.windows_focus_assist,
            8 => self.config.windows_input = self.config.windows_input.toggled(),
            9 => self.config.updates = self.config.updates.step(delta),
            _ => self.config.autosave = !self.config.autosave,
        }
    }

    // ---- raccourcis -----------------------------------------------------

    /// Active ou désactive un raccourci. Réactiver est refusé si le même geste est
    /// déjà pris par un autre raccourci actif (sinon un appui ferait deux choses).
    pub fn toggle_shortcut(&mut self, i: usize) {
        let Some(sc) = self.config.shortcuts.get(i).copied() else { return };
        let name = describe_gesture(sc.gesture);
        if sc.enabled {
            self.config.shortcuts[i].enabled = false;
            self.notify(Level::Success, format!("\"{name}\" disabled: kept, but it does nothing."));
            return;
        }
        if let Some(j) = self.config.shortcuts.iter().enumerate().position(|(j, o)| j != i && o.enabled && o.gesture == sc.gesture) {
            self.notify(Level::Warning, format!("Can't enable \"{name}\": shortcut #{} already uses it. Disable that one first.", j + 1));
            return;
        }
        self.config.shortcuts[i].enabled = true;
        match sc.action {
            Action::FocusApp(a) if self.config.apps.get(a).is_some_and(|x| !x.enabled) => {
                let app = self.config.apps[a].name.clone();
                self.notify(Level::Warning, format!("\"{name}\" enabled, but {app} is disabled: enable it in Apps."));
            }
            _ => self.notify(Level::Success, format!("\"{name}\" enabled.")),
        }
    }

    /// Active ou désactive une application (et donc ses raccourcis).
    pub fn toggle_app(&mut self, i: usize) {
        let Some(app) = self.config.apps.get_mut(i) else { return };
        app.enabled = !app.enabled;
        let (name, on) = (app.name.clone(), app.enabled);
        let count = self.shortcuts_of_app(i).len();
        let text = match (on, count) {
            (true, _) => format!("{name} enabled."),
            (false, 0) => format!("{name} disabled."),
            (false, n) => format!("{name} disabled: its {n} shortcut{} do nothing until you enable it.", if n == 1 { "" } else { "s" }),
        };
        self.notify(Level::Success, text);
    }

    /// Ajoute un raccourci s'il ne fait pas doublon et n'utilise pas la combinaison d'urgence.
    pub fn add_shortcut(&mut self, gesture: GestureSpec, action: Action) -> Result<(), String> {
        if let Some(i) = self.config.shortcuts.iter().position(|s| s.enabled && s.gesture == gesture) {
            return Err(format!("\"{}\" is already used by shortcut #{}.", describe_gesture(gesture), i + 1));
        }
        let (e1, e2) = self.config.emergency;
        if let GestureSpec::Combo { hold, button } = gesture {
            if (hold == e1 && button == e2) || (hold == e2 && button == e1) {
                return Err("This combo is the emergency combo: pick other buttons.".into());
            }
        }
        self.config.shortcuts.push(Shortcut { gesture, action, enabled: true });
        self.shortcut_sel = self.config.shortcuts.len() - 1;
        let shared: Vec<String> = gesture.targets().iter().filter(|t| t.game_exposure().contains("ALSO")).map(|t| short_name(*t)).collect();
        if shared.is_empty() {
            self.notify(Level::Success, "Shortcut added.");
        } else {
            self.notify(Level::Success, format!("Shortcut added. Careful: your game also receives {}.", shared.join(" and ")));
        }
        Ok(())
    }

    /// Geste choisi : action prédéfinie (depuis Apps) ou étape « que faire ? ».
    fn gesture_chosen(&mut self, gesture: GestureSpec) {
        match self.wizard_preset.take() {
            Some(action) => self.finish(gesture, action),
            None => self.wizard = Some(Wizard::Action { gesture, sel: 0 }),
        }
    }

    /// Ouvre l'assistant pour donner un raccourci à l'application `index`.
    pub fn start_app_shortcut(&mut self, index: usize) {
        self.wizard_preset = Some(Action::FocusApp(index));
        self.wizard = Some(Wizard::Button);
    }

    fn finish(&mut self, gesture: GestureSpec, action: Action) {
        self.wizard_preset = None;
        match self.add_shortcut(gesture, action) {
            Ok(()) => self.wizard = None,
            Err(e) => {
                self.notify(Level::Warning, e);
                self.wizard = None;
            }
        }
    }

    fn wizard_key(&mut self, key: Key) {
        let Some(w) = self.wizard.clone() else { return };
        if key == Key::Esc {
            self.wizard = None;
            self.wizard_preset = None;
            self.notify(Level::Info, "Cancelled.");
            return;
        }
        let up_down = |sel: usize, len: usize| match key {
            Key::Up => sel.saturating_sub(1),
            Key::Down => (sel + 1).min(len - 1),
            _ => sel,
        };
        match w {
            Wizard::Button | Wizard::Hold { .. } => {}
            Wizard::Gesture { button, sel } => {
                if key == Key::Enter {
                    match sel {
                        0 => self.gesture_chosen(GestureSpec::Double(button)),
                        1 => self.gesture_chosen(GestureSpec::Single(button)),
                        _ => self.wizard = Some(Wizard::Hold { button }),
                    }
                } else {
                    self.wizard = Some(Wizard::Gesture { button, sel: up_down(sel, GESTURE_CHOICES.len()) });
                }
            }
            Wizard::Action { gesture, sel } => {
                if key == Key::Enter {
                    // Sous Windows, la liste commence à « show an app... » (4e choix de la liste complète).
                    let choice = if self.windows_mode { sel + 4 } else { sel };
                    match choice {
                        0 => self.finish(gesture, Action::NextWorkspace),
                        1 => self.finish(gesture, Action::PreviousWorkspace),
                        2 => self.finish(gesture, Action::LastWorkspace),
                        3 => self.wizard = Some(Wizard::Number { gesture, digits: String::new() }),
                        4 if self.config.apps.is_empty() => {
                            self.wizard = None;
                            self.notify(Level::Warning, "No app yet: add one in the Apps tab first (open the app, then press a there).");
                        }
                        4 => self.wizard = Some(Wizard::App { gesture, sel: 0 }),
                        _ => self.finish(gesture, Action::BackToGame),
                    }
                } else {
                    self.wizard = Some(Wizard::Action { gesture, sel: up_down(sel, self.action_choices().len()) });
                }
            }
            Wizard::Number { gesture, mut digits } => match key {
                Key::Char(c) if c.is_ascii_digit() && digits.len() < 2 => {
                    digits.push(c);
                    self.wizard = Some(Wizard::Number { gesture, digits });
                }
                Key::Backspace => {
                    digits.pop();
                    self.wizard = Some(Wizard::Number { gesture, digits });
                }
                Key::Enter => match digits.parse::<u32>() {
                    Ok(n) if (1..=99).contains(&n) => self.finish(gesture, Action::Workspace(n)),
                    _ => self.notify(Level::Warning, "Type a workspace number from 1 to 99."),
                },
                _ => {}
            },
            Wizard::App { gesture, sel } => {
                if key == Key::Enter {
                    self.finish(gesture, Action::FocusApp(sel));
                } else {
                    self.wizard = Some(Wizard::App { gesture, sel: up_down(sel, self.config.apps.len()) });
                }
            }
        }
    }

    // ---- applications ---------------------------------------------------

    /// Fenêtres proposables : une par classe, hors applications déjà configurées.
    pub fn pickable_windows(&self) -> Vec<usize> {
        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::new();
        for (i, w) in self.windows.iter().enumerate() {
            let class = w.class.to_lowercase();
            if class.is_empty() || seen.contains(&class) || self.config.apps.iter().any(|a| a.matches(&w.class)) {
                continue;
            }
            seen.push(class);
            out.push(i);
        }
        out
    }

    fn unique_name(&self, wanted: &str, except: Option<usize>) -> String {
        let taken = |n: &str| self.config.apps.iter().enumerate().any(|(i, a)| Some(i) != except && a.name.eq_ignore_ascii_case(n));
        if !taken(wanted) {
            return wanted.to_string();
        }
        (2..).map(|k| format!("{wanted} {k}")).find(|n| !taken(n)).expect("an unused name exists")
    }

    /// Ajoute l'application d'une fenêtre ouverte.
    pub fn add_app_from_window(&mut self, window: usize) {
        let Some(w) = self.windows.get(window).cloned() else { return };
        let name = self.unique_name(&suggest_name(&w.class), None);
        self.config.apps.push(AppSpec {
            name: name.clone(),
            class: w.class.clone(),
            launch: w.launch.clone(),
            if_focused: IfFocused::Back,
            enabled: true,
        });
        self.app_sel = self.config.apps.len() - 1;
        let text = match &w.launch {
            Some(_) => format!("Added {name}. Press Enter to give it a controller shortcut."),
            None => format!("Added {name}. Press Enter to give it a shortcut (l: launch command, optional)."),
        };
        self.notify(Level::Success, text);
    }

    fn app_form_key(&mut self, key: Key) {
        let Some(form) = self.app_form.clone() else { return };
        if key == Key::Esc {
            self.app_form = None;
            self.notify(Level::Info, "Cancelled.");
            return;
        }
        match form {
            AppForm::Pick { choices, sel } => match key {
                Key::Up => self.app_form = Some(AppForm::Pick { choices, sel: sel.saturating_sub(1) }),
                Key::Down => {
                    let sel = (sel + 1).min(choices.len().saturating_sub(1));
                    self.app_form = Some(AppForm::Pick { choices, sel });
                }
                Key::Enter => {
                    self.app_form = None;
                    if let Some(&w) = choices.get(sel) {
                        self.add_app_from_window(w);
                    }
                }
                _ => {}
            },
            AppForm::Edit { index, field, mut text } => match key {
                Key::Char(c) if text.chars().count() < 200 => {
                    text.push(c);
                    self.app_form = Some(AppForm::Edit { index, field, text });
                }
                Key::Backspace => {
                    text.pop();
                    self.app_form = Some(AppForm::Edit { index, field, text });
                }
                Key::Enter => {
                    let value = text.trim().to_string();
                    match field {
                        Field::Name if value.is_empty() => self.notify(Level::Warning, "The name cannot be empty."),
                        Field::Name if self.unique_name(&value, Some(index)) != value => {
                            self.notify(Level::Warning, format!("\"{value}\" is already used by another app."))
                        }
                        Field::Name => {
                            self.config.apps[index].name = value;
                            self.app_form = None;
                            self.notify(Level::Success, "Renamed.");
                        }
                        Field::Launch => {
                            self.config.apps[index].launch = (!value.is_empty()).then_some(value);
                            self.app_form = None;
                            self.notify(Level::Success, "Launch command changed.");
                        }
                    }
                }
                _ => {}
            },
        }
    }

    fn apps_key(&mut self, key: Key) {
        let count = self.config.apps.len();
        let selected = (self.app_sel < count).then_some(self.app_sel);
        match key {
            Key::Up => self.app_sel = self.app_sel.saturating_sub(1),
            Key::Down if count > 0 => self.app_sel = (self.app_sel + 1).min(count - 1),
            Key::Char('a') => {
                let choices = self.pickable_windows();
                if choices.is_empty() {
                    self.notify(Level::Warning, "No new window found: open the app (Discord, browser...), then press a again.");
                } else {
                    self.app_form = Some(AppForm::Pick { choices, sel: 0 });
                }
            }
            Key::Char('n') => {
                if let Some(i) = selected {
                    self.app_form = Some(AppForm::Edit { index: i, field: Field::Name, text: self.config.apps[i].name.clone() });
                }
            }
            Key::Char('l') => {
                if let Some(i) = selected {
                    let text = self.config.apps[i].launch.clone().unwrap_or_default();
                    self.app_form = Some(AppForm::Edit { index: i, field: Field::Launch, text });
                }
            }
            Key::Enter | Key::Char('k') => match selected {
                Some(i) if self.config.apps[i].enabled => self.start_app_shortcut(i),
                Some(_) => self.notify(Level::Warning, "This app is disabled: press e to enable it first."),
                None => {}
            },
            Key::Char('e') | Key::Char(' ') => {
                if let Some(i) = selected {
                    self.toggle_app(i);
                }
            }
            Key::Char('f') => {
                if let Some(i) = selected {
                    let app = &mut self.config.apps[i];
                    app.if_focused = match app.if_focused {
                        IfFocused::Back => IfFocused::Stay,
                        IfFocused::Stay => IfFocused::Back,
                    };
                    let text = format!("{}: {}.", app.name, if_focused_text(app.if_focused));
                    self.notify(Level::Info, text);
                }
            }
            Key::Char('d') | Key::Delete => {
                if let Some(i) = selected {
                    self.confirm = Some(Confirm::DeleteApp(i));
                }
            }
            _ => {}
        }
    }

    // ---- confirmations -------------------------------------------------

    /// Raccourcis qui affichent l'application `index`.
    pub fn shortcuts_of_app(&self, index: usize) -> Vec<GestureSpec> {
        self.config.shortcuts.iter().filter(|s| s.action == Action::FocusApp(index)).map(|s| s.gesture).collect()
    }

    /// Question posée par la confirmation en cours.
    pub fn confirm_question(&self) -> String {
        match self.confirm {
            Some(Confirm::DeleteShortcut(i)) => match self.config.shortcuts.get(i) {
                Some(s) => format!("Delete the shortcut \"{}\" → {}?", describe_gesture(s.gesture), self.config.describe_action(&s.action)),
                None => "Delete this shortcut?".into(),
            },
            Some(Confirm::DeleteApp(i)) => {
                let name = self.config.apps.get(i).map(|a| a.name.clone()).unwrap_or_default();
                match self.shortcuts_of_app(i).len() {
                    0 => format!("Delete {name}?"),
                    1 => format!("Delete {name} and its shortcut?"),
                    n => format!("Delete {name} and its {n} shortcuts?"),
                }
            }
            Some(Confirm::ResetAll) => {
                "Reset ALL settings, apps and shortcuts to the defaults? Nothing is written until you save (s).".into()
            }
            Some(Confirm::Quit) => "You have unsaved changes.".into(),
            None => String::new(),
        }
    }

    fn confirm_key(&mut self, confirm: Confirm, key: Key) -> Effect {
        let yes = matches!(key, Key::Char('y') | Key::Enter);
        let no = matches!(key, Key::Char('n') | Key::Esc);
        match confirm {
            Confirm::Quit => match key {
                Key::Char('s') => {
                    self.confirm = None;
                    return Effect::SaveAndQuit;
                }
                Key::Char('q') | Key::Char('y') => self.quit = true,
                Key::Esc | Key::Char('n') => self.confirm = None,
                _ => {}
            },
            Confirm::DeleteShortcut(i) if yes => {
                self.confirm = None;
                if i < self.config.shortcuts.len() {
                    let removed = self.config.shortcuts.remove(i);
                    self.shortcut_sel = self.shortcut_sel.min(self.config.shortcuts.len().saturating_sub(1));
                    self.notify(Level::Success, format!("Removed \"{}\".", describe_gesture(removed.gesture)));
                }
            }
            Confirm::DeleteApp(i) if yes => {
                self.confirm = None;
                if i < self.config.apps.len() {
                    let name = self.config.apps[i].name.clone();
                    let removed = self.config.remove_app(i);
                    self.app_sel = self.app_sel.min(self.config.apps.len().saturating_sub(1));
                    let text = match removed {
                        0 => format!("Removed {name}."),
                        n => format!("Removed {name} and its {n} shortcut{}.", if n == 1 { "" } else { "s" }),
                    };
                    self.notify(Level::Success, text);
                }
            }
            Confirm::ResetAll if yes => {
                self.confirm = None;
                self.config = Config { mode: self.config.mode, ..Config::platform_defaults() };
                self.shortcut_sel = 0;
                self.app_sel = 0;
                self.notify(Level::Success, "Everything is back to the defaults. Press s to save, or q to quit without saving.");
            }
            Confirm::ResetAll if no => {
                self.confirm = None;
                self.notify(Level::Info, "Nothing changed.");
            }
            _ if no => {
                self.confirm = None;
                self.notify(Level::Info, "Nothing deleted.");
            }
            _ => {}
        }
        Effect::None
    }

    // ---- touches --------------------------------------------------------

    pub fn on_key(&mut self, key: Key) -> Effect {
        let before = self.config.clone();
        let effect = self.handle_key(key);
        if self.config != before {
            self.last_edit = Some(Instant::now());
        }
        effect
    }

    /// Enregistrement automatique actif (ou en train d'être désactivé : ce choix-là aussi
    /// est enregistré tout seul).
    pub fn autosave(&self) -> bool {
        self.config.autosave || self.saved.autosave
    }

    /// Faut-il enregistrer maintenant ? Jamais au milieu d'un formulaire, d'une question ou
    /// d'une valeur en cours de réglage, et seulement `AUTOSAVE_DELAY` après la dernière modification.
    pub fn autosave_due(&self, now: Instant) -> bool {
        self.autosave()
            && self.dirty()
            && self.wizard.is_none()
            && self.app_form.is_none()
            && self.confirm.is_none()
            && !self.setting_edit
            && self.last_edit.is_none_or(|t| now.saturating_duration_since(t) >= AUTOSAVE_DELAY)
    }

    /// Appelé à chaque tour de la boucle : enregistre et applique si c'est le moment.
    /// En cas d'échec, nouvel essai au plus une fois par délai.
    pub fn autosave_tick(&mut self, now: Instant, service: &dyn Service) -> bool {
        if !self.autosave_due(now) {
            return false;
        }
        self.last_edit = Some(now);
        self.perform(Effect::Save, service);
        true
    }

    fn handle_key(&mut self, key: Key) -> Effect {
        // Une erreur ou un avertissement reste jusqu'à la prochaine touche, qui agit quand même.
        if self.notice.as_ref().is_some_and(Notice::sticky) {
            self.notice = None;
        }
        if self.help {
            self.help = false;
            return Effect::None;
        }
        if let Some(c) = self.confirm {
            return self.confirm_key(c, key);
        }
        if self.wizard.is_some() {
            self.wizard_key(key);
            return Effect::None;
        }
        if self.app_form.is_some() {
            self.app_form_key(key);
            return Effect::None;
        }
        if self.setting_edit {
            match key {
                Key::Left | Key::Char('-') => self.adjust_setting(-1),
                Key::Right | Key::Char('+') => self.adjust_setting(1),
                Key::Enter | Key::Esc => self.setting_edit = false,
                _ => {}
            }
            return Effect::None;
        }
        match key {
            Key::Char('q') => {
                if self.dirty() && self.autosave() {
                    return Effect::SaveAndQuit;
                }
                if self.dirty() {
                    self.confirm = Some(Confirm::Quit);
                } else {
                    self.quit = true;
                }
                return Effect::None;
            }
            Key::Tab | Key::Right => {
                self.tab = self.tab.shifted(1);
                return Effect::None;
            }
            Key::BackTab | Key::Left => {
                self.tab = self.tab.shifted(Tab::ALL.len() - 1);
                return Effect::None;
            }
            Key::Char('1') => self.tab = Tab::Dashboard,
            Key::Char('2') => self.tab = Tab::Shortcuts,
            Key::Char('3') => self.tab = Tab::Apps,
            Key::Char('4') => self.tab = Tab::Settings,
            Key::Char('s') if self.dirty() => return Effect::Save,
            Key::Char('s') => self.notify(Level::Info, "Nothing to save."),
            Key::Char('?') => self.help = true,
            _ => {}
        }
        match self.tab {
            Tab::Dashboard => match key {
                Key::Char('t') if self.service != ServiceState::NotInstalled && self.service_check.is_none() => return Effect::StartStop,
                Key::Char('r') if self.service == ServiceState::Running && self.service_check.is_none() => return Effect::Restart,
                _ => {}
            },
            Tab::Shortcuts => match key {
                Key::Up => self.shortcut_sel = self.shortcut_sel.saturating_sub(1),
                Key::Down => {
                    if !self.config.shortcuts.is_empty() {
                        self.shortcut_sel = (self.shortcut_sel + 1).min(self.config.shortcuts.len() - 1)
                    }
                }
                Key::Char('a') => {
                    self.wizard_preset = None;
                    self.wizard = Some(Wizard::Button);
                }
                Key::Char('e') | Key::Char(' ') if self.shortcut_sel < self.config.shortcuts.len() => {
                    self.toggle_shortcut(self.shortcut_sel);
                }
                Key::Char('d') | Key::Delete if self.shortcut_sel < self.config.shortcuts.len() => {
                    self.confirm = Some(Confirm::DeleteShortcut(self.shortcut_sel));
                }
                _ => {}
            },
            Tab::Apps => self.apps_key(key),
            Tab::Settings => match key {
                Key::Up => self.setting_sel = self.setting_sel.saturating_sub(1),
                Key::Down => self.setting_sel = (self.setting_sel + 1).min(SETTINGS_COUNT - 1),
                Key::Enter => self.setting_edit = true,
                Key::Char('-') => self.adjust_setting(-1),
                Key::Char('+') => self.adjust_setting(1),
                Key::Char('R') => self.confirm = Some(Confirm::ResetAll),
                _ => {}
            },
        }
        Effect::None
    }

    fn expect(&mut self, expect: Expect, pending: &str, success: &str) {
        self.notify(Level::Pending, pending);
        self.service_check = Some(ServiceCheck::new(expect, success, Instant::now()));
    }

    /// Enregistre puis applique ; vrai si l'enregistrement a réussi.
    fn save(&mut self, service: &dyn Service) -> bool {
        if let Err(e) = config::save(&self.config, &self.config_path) {
            self.notify(Level::Error, format!("Not saved: {e}"));
            return false;
        }
        let only_look = Config { look: self.saved.look, ..self.config.clone() } == self.saved;
        self.saved = self.config.clone();
        self.service_check = None;
        if only_look {
            // L'apparence ne concerne que cette fenêtre : inutile de redémarrer le service.
            self.notify(Level::Success, "Saved.");
            return true;
        }
        match self.service.clone() {
            ServiceState::NotInstalled => {
                self.notify(Level::Warning, "Saved, but the service is not installed, so the settings are not in use yet (see README).")
            }
            ServiceState::Stopped => self.notify(Level::Warning, "Saved. The service is stopped: press t on the dashboard to start it."),
            _ => match service.restart() {
                Ok(()) => self.expect(
                    Expect::Running,
                    "Saved. Restarting the service…",
                    "Saved and applied: the service runs with your settings.",
                ),
                Err(e) => self.notify(Level::Error, format!("Saved, but the service could not be restarted: {e}")),
            },
        }
        true
    }

    /// Applique un effet. Le résultat n'est annoncé qu'une fois constaté (voir `on_service_state`).
    pub fn perform(&mut self, effect: Effect, service: &dyn Service) {
        match effect {
            Effect::None => {}
            Effect::Save => {
                self.save(service);
            }
            Effect::SaveAndQuit => {
                if self.save(service) && self.notice.as_ref().is_none_or(|n| n.level != Level::Error) {
                    self.quit = true;
                }
            }
            Effect::StartStop => {
                if self.service == ServiceState::Running {
                    match service.stop() {
                        Ok(()) => self.expect(Expect::Stopped, "Stopping the service…", "Service stopped."),
                        Err(e) => self.notify(Level::Error, format!("Could not stop the service: {e}")),
                    }
                } else {
                    match service.start() {
                        Ok(()) => self.expect(Expect::Running, "Starting the service…", "Service started."),
                        Err(e) => self.notify(Level::Error, format!("Could not start the service: {e}")),
                    }
                }
            }
            Effect::Restart => match service.restart() {
                Ok(()) => self.expect(Expect::Running, "Restarting the service…", "Service restarted."),
                Err(e) => self.notify(Level::Error, format!("Could not restart the service: {e}")),
            },
        }
    }

    /// Aide de l'onglet en cours : (touche, explication).
    pub fn help_lines(&self) -> Vec<(&'static str, &'static str)> {
        let mut lines = match self.tab {
            Tab::Dashboard => vec![
                ("t", "start or stop the background service"),
                ("r", "restart the service"),
                ("", "Activity: what the service did ([OK], [IGNORED], [FAILED]) and the messages of this window"),
            ],
            Tab::Shortcuts => vec![
                ("a", "add a shortcut: press the controller button, pick the gesture, then the action"),
                ("e / space", "disable or enable the selected shortcut (kept, but does nothing while disabled)"),
                ("d", "delete the selected shortcut (asks first)"),
                ("", "The game also receives every press: prefer buttons your game does not use"),
            ],
            Tab::Apps => vec![
                ("Enter", "give the selected app a controller shortcut (press the button, pick the gesture)"),
                ("a", "add an app: open it first, then pick its window"),
                ("n", "rename the selected app"),
                ("l", "command that starts the app when it is closed (empty = never)"),
                ("f", "what pressing the shortcut again does: back to the game, or stay"),
                ("e / space", "disable or enable the app: while disabled its shortcuts do nothing"),
                ("d", "delete the app and its shortcuts (asks first)"),
            ],
            Tab::Settings => vec![
                ("↑/↓", "choose a setting"),
                ("Enter", "change it: ←/→ adjust, Enter when done"),
                ("+/-", "adjust without entering edit mode"),
                ("R", "reset everything (settings, apps, shortcuts) to the defaults; asks first, saved only with s"),
            ],
        };
        lines.extend([
            ("s", "save and apply (the service restarts; you see when it is done)"),
            ("←/→ Tab 1-4", "switch tab"),
            ("q", "quit (asks if something is not saved)"),
        ]);
        lines
    }
}

/// Explication du réglage `i` de l'onglet Settings.
pub fn setting_help(i: usize) -> &'static str {
    match i {
        0 => "Maximum time between the two presses of a double click. Raise it if double clicks are missed.",
        1 => "Minimum time between two actions, so a burst of presses cannot switch twice.",
        2 => "\"current screen only\" cycles through the workspaces of the screen you are on.",
        3 => "How long to hold the emergency combo to turn all shortcuts off or back on.",
        4 => "Steam Input creates virtual controllers that copy your real one; ignoring them avoids double actions.",
        5 => "Safety limit: beyond this many actions in one minute, shortcuts pause (protection against loops).",
        6 => "Rounded panels and badges need a Nerd Font (Omarchy's default). \"auto\" checks your terminal's font; pick \"square\" if you see boxes or question marks.",
        7 => "Windows only. If Windows refuses to bring an app to the front (its taskbar button blinks instead), \"on\" allows a workaround that briefly attaches to the foreground window's input. Off by default: it works around a Windows protection.",
        8 => "Windows only. XInput reads Xbox and XInput controllers. Raw Input also reads PlayStation and other HID controllers; use it for those, or if `cds-probe background-check` fails with XInput.",
        10 => "on: cds saves and applies your changes by itself, 1 s after the last one (never in the middle of a form or a question; q saves and quits). off: changes wait until you press s.",
        _ => "How new versions (new commits on main, checked with git in your clone) are installed. off: never. ask: every time cds opens, you are asked. auto: on Windows at sign-in, built in the background at low priority and installed silently; on Linux when cds opens, without the question (pacman still asks your password).",
    }
}

/// Nom court d'un bouton : « R3 », « View », sinon le code (« BTN_TRIGGER_HAPPY1 »).
pub fn short_name(t: Target) -> String {
    let f = friendly(t);
    match f.split_once(" (") {
        Some((short, _)) => short.to_string(),
        None => f,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeService {
        running: RefCell<bool>,
        calls: RefCell<Vec<&'static str>>,
    }

    impl Service for FakeService {
        fn state(&self) -> ServiceState {
            if *self.running.borrow() {
                ServiceState::Running
            } else {
                ServiceState::Stopped
            }
        }
        fn start(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("start");
            *self.running.borrow_mut() = true;
            Ok(())
        }
        fn stop(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("stop");
            *self.running.borrow_mut() = false;
            Ok(())
        }
        fn restart(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("restart");
            *self.running.borrow_mut() = true;
            Ok(())
        }
    }

    fn app(name: &str) -> App {
        let dir = std::env::temp_dir().join(format!("cds-tui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        App::new(Config::defaults(), dir.join("config.toml"), None)
    }

    const R3: Target = Target::Key(0x13e);
    const VIEW: Target = Target::Key(0x13a);
    const A: Target = Target::Key(0x130);

    #[test]
    fn add_double_click_with_the_controller() {
        let mut a = app("add");
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('a'));
        assert_eq!(a.wizard, Some(Wizard::Button));
        a.on_press(A, "Xbox");
        assert_eq!(a.wizard, Some(Wizard::Gesture { button: A, sel: 0 }));
        a.on_key(Key::Enter); // double click
        a.on_key(Key::Down);
        a.on_key(Key::Down); // last workspace
        a.on_key(Key::Enter);
        assert_eq!(a.wizard, None);
        assert_eq!(
            a.config.shortcuts.last().unwrap(),
            &Shortcut { gesture: GestureSpec::Double(A), action: Action::LastWorkspace, enabled: true }
        );
        assert!(a.dirty());
        assert!(a.status().contains("game also receives A"), "{}", a.status());
    }

    #[test]
    fn add_combo_with_workspace_number() {
        let mut a = app("combo");
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('a'));
        a.on_press(R3, "Xbox");
        a.on_key(Key::Down);
        a.on_key(Key::Down);
        a.on_key(Key::Enter); // combo
        assert_eq!(a.wizard, Some(Wizard::Hold { button: R3 }));
        a.on_press(R3, "Xbox");
        assert_eq!(a.wizard, Some(Wizard::Hold { button: R3 }), "same button refused");
        a.on_press(VIEW, "Xbox");
        for _ in 0..3 {
            a.on_key(Key::Down);
        }
        a.on_key(Key::Enter);
        a.on_key(Key::Char('4'));
        a.on_key(Key::Enter);
        assert_eq!(
            a.config.shortcuts.last().unwrap(),
            &Shortcut { gesture: GestureSpec::Combo { hold: VIEW, button: R3 }, action: Action::Workspace(4), enabled: true }
        );
    }

    #[test]
    fn duplicates_and_emergency_combo_are_refused() {
        let mut a = app("dup");
        let before = a.config.shortcuts.len();
        assert!(a.add_shortcut(GestureSpec::Double(R3), Action::LastWorkspace).unwrap_err().contains("already used"));
        let menu = Target::Key(0x13b);
        assert!(a.add_shortcut(GestureSpec::Combo { hold: menu, button: VIEW }, Action::NextWorkspace).unwrap_err().contains("emergency"));
        assert_eq!(a.config.shortcuts.len(), before);
    }

    #[test]
    fn escape_cancels_the_wizard_and_number_is_checked() {
        let mut a = app("esc");
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('a'));
        a.on_key(Key::Esc);
        assert_eq!(a.wizard, None);
        assert!(!a.quit, "Esc in the wizard does not quit");
        a.wizard = Some(Wizard::Number { gesture: GestureSpec::Single(A), digits: String::new() });
        a.on_key(Key::Char('0'));
        a.on_key(Key::Enter);
        assert!(a.status().contains("1 to 99"));
        assert!(a.wizard.is_some());
    }

    #[test]
    fn delete_shortcut() {
        let mut a = app("del");
        a.on_key(Key::Char('2'));
        a.on_key(Key::Down);
        a.on_key(Key::Char('d'));
        assert_eq!(a.confirm, Some(Confirm::DeleteShortcut(1)));
        assert!(a.confirm_question().contains("double click L3"), "{}", a.confirm_question());
        a.on_key(Key::Char('n'));
        assert_eq!(a.config.shortcuts.len(), 3, "n keeps it");
        a.on_key(Key::Char('d'));
        a.on_key(Key::Char('x'));
        assert_eq!(a.config.shortcuts.len(), 3, "other keys do nothing");
        a.on_key(Key::Char('y'));
        assert_eq!(a.config.shortcuts.len(), 2);
        assert!(a.confirm.is_none());
        assert!(a.config.shortcuts.iter().all(|s| s.gesture != GestureSpec::Double(Target::Key(0x13d))));
    }

    #[test]
    fn settings_stay_within_bounds() {
        let mut a = app("settings");
        a.on_key(Key::Char('4'));
        a.on_key(Key::Enter);
        assert!(a.setting_edit);
        for _ in 0..50 {
            a.on_key(Key::Right);
        }
        assert_eq!(a.config.engine.double_click_window_ms, 600);
        for _ in 0..50 {
            a.on_key(Key::Left);
        }
        assert_eq!(a.config.engine.double_click_window_ms, 150);
        a.on_key(Key::Enter);
        assert!(!a.setting_edit);
        a.on_key(Key::Down);
        a.on_key(Key::Down);
        a.on_key(Key::Char('+'));
        assert_eq!(a.config.cycle, Cycle::All, "+ works without edit mode");
        assert!(a.config.engine.validate().is_ok());
    }

    fn ms(n: u64) -> std::time::Duration {
        std::time::Duration::from_millis(n)
    }

    #[test]
    fn save_is_announced_only_once_the_service_runs() {
        let mut a = app("save");
        let svc = FakeService::default();
        *svc.running.borrow_mut() = true;
        a.service = ServiceState::Running;
        a.on_key(Key::Char('4'));
        a.on_key(Key::Char('+'));
        let effect = a.on_key(Key::Char('s'));
        assert_eq!(effect, Effect::Save);
        a.perform(effect, &svc);
        assert!(!a.dirty());
        assert_eq!(*svc.calls.borrow(), vec!["restart"]);
        assert_eq!(a.notice.as_ref().unwrap().level, Level::Pending);
        assert!(!a.status().contains("applied"), "not before it is seen: {}", a.status());
        let t0 = Instant::now();
        a.on_service_state(ServiceState::Running, t0);
        assert!(a.service_check.is_some());
        a.on_service_state(ServiceState::Running, t0 + ms(1600));
        assert!(a.service_check.is_none());
        assert!(a.status().contains("applied"), "{}", a.status());
        assert!(a.journal.iter().any(|l| l.starts_with("[cds OK]") && l.contains("applied")), "kept in the activity log");
        assert_eq!(config::load(&a.config_path).unwrap().config, a.config);
        let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
    }

    #[test]
    fn save_reports_a_service_that_fails() {
        let mut a = app("savefail");
        let svc = FakeService::default();
        a.service = ServiceState::Running;
        a.config.cycle = Cycle::All;
        let e = a.on_key(Key::Char('s'));
        a.perform(e, &svc);
        a.on_service_state(ServiceState::Failed, Instant::now());
        let n = a.notice.clone().unwrap();
        assert_eq!(n.level, Level::Error);
        // L'erreur reste jusqu'à la prochaine touche, qui agit quand même.
        a.on_key(Key::Char('2'));
        assert!(a.notice.is_none());
        assert_eq!(a.tab, Tab::Shortcuts);
        let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
    }

    #[test]
    fn save_without_service_says_so() {
        let mut a = app("nosvc");
        let svc = FakeService::default();
        a.service = ServiceState::NotInstalled;
        a.config.cycle = Cycle::All;
        let e = a.on_key(Key::Char('s'));
        a.perform(e, &svc);
        assert!(svc.calls.borrow().is_empty());
        assert!(a.service_check.is_none());
        assert!(a.status().contains("not installed") && !a.status().contains("applied"), "{}", a.status());
        let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
    }

    #[test]
    fn quit_with_unsaved_changes_asks() {
        let mut a = app("quit");
        a.config.cycle = Cycle::All;
        a.on_key(Key::Char('q'));
        assert_eq!(a.confirm, Some(Confirm::Quit));
        assert!(!a.quit);
        a.on_key(Key::Esc);
        assert!(a.confirm.is_none() && !a.quit, "Esc stays");
        a.on_key(Key::Char('q'));
        a.on_key(Key::Char('q'));
        assert!(a.quit);

        let mut a = app("savequit");
        let svc = FakeService::default();
        a.service = ServiceState::Stopped;
        a.config.cycle = Cycle::All;
        a.on_key(Key::Char('q'));
        let e = a.on_key(Key::Char('s'));
        assert_eq!(e, Effect::SaveAndQuit);
        a.perform(e, &svc);
        assert!(a.quit && !a.dirty());
        let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
    }

    #[test]
    fn arrows_switch_tabs_everywhere() {
        let mut a = app("arrows");
        a.on_key(Key::Char('4'));
        a.on_key(Key::Left);
        assert_eq!(a.tab, Tab::Apps, "no longer stuck in Settings");
        a.on_key(Key::Right);
        a.on_key(Key::Right);
        assert_eq!(a.tab, Tab::Dashboard);
    }

    #[test]
    fn help_opens_and_any_key_closes() {
        let mut a = app("help");
        a.on_key(Key::Char('?'));
        assert!(a.help);
        assert_eq!(a.footer_keys(), vec![("any key", "close help")]);
        a.on_key(Key::Char('2'));
        assert!(!a.help);
        assert_eq!(a.tab, Tab::Dashboard, "the closing key does nothing else");
    }

    #[test]
    fn typing_in_a_field_never_triggers_shortcuts() {
        let mut a = app("typing");
        a.windows = vec![win("discord", "Discord", None)];
        a.tab = Tab::Apps;
        a.add_app_from_window(0);
        a.on_key(Key::Char('l'));
        for c in "sq?d4".chars() {
            assert_eq!(a.on_key(Key::Char(c)), Effect::None);
        }
        assert!(!a.quit && !a.help && a.confirm.is_none() && a.tab == Tab::Apps);
        a.on_key(Key::Enter);
        assert_eq!(a.config.apps[0].launch.as_deref(), Some("sq?d4"));
    }

    #[test]
    fn start_stop_waits_for_the_real_state() {
        let mut a = app("toggle");
        let svc = FakeService::default();
        a.service = ServiceState::Stopped;
        let e = a.on_key(Key::Char('t'));
        a.perform(e, &svc);
        assert_eq!(a.notice.as_ref().unwrap().level, Level::Pending);
        let t0 = Instant::now();
        a.on_service_state(svc.state(), t0);
        a.on_service_state(svc.state(), t0 + ms(1600));
        assert_eq!(a.status(), "Service started.");
        assert_eq!(a.service, ServiceState::Running);
        let e = a.on_key(Key::Char('t'));
        a.perform(e, &svc);
        a.on_service_state(svc.state(), Instant::now());
        assert_eq!(a.status(), "Service stopped.");
        assert_eq!(*svc.calls.borrow(), vec!["start", "stop"]);
    }

    #[test]
    fn friendly_names() {
        assert_eq!(friendly(R3), "R3 (BTN_THUMBR)");
        assert_eq!(friendly(Target::Axis(5)), "RT (ABS_RZ)");
        assert_eq!(friendly(Target::Key(0x2c4)), "BTN_TRIGGER_HAPPY5");
    }

    fn win(class: &str, title: &str, launch: Option<&str>) -> OpenWindow {
        OpenWindow { class: class.into(), title: title.into(), workspace: "1".into(), launch: launch.map(Into::into) }
    }

    fn with_windows(name: &str) -> App {
        let mut a = app(name);
        a.windows = vec![
            win("steam_app_42", "Game", None),
            win("discord", "Friends - Discord", Some("/opt/discord/Discord")),
            win("discord", "Popout", Some("/opt/discord/Discord")),
            win("firefox", "Mozilla Firefox", Some("/usr/lib/firefox/firefox")),
        ];
        a.tab = Tab::Apps;
        a
    }

    #[test]
    fn add_app_from_open_window() {
        let mut a = with_windows("addapp");
        assert_eq!(a.pickable_windows(), vec![0, 1, 3], "one entry per class");
        a.on_key(Key::Char('a'));
        a.on_key(Key::Down);
        a.on_key(Key::Enter);
        let app = &a.config.apps[0];
        assert_eq!((app.name.as_str(), app.class.as_str(), app.launch.as_deref()), ("Discord", "discord", Some("/opt/discord/Discord")));
        assert_eq!(app.if_focused, IfFocused::Back);
        assert_eq!(a.pickable_windows(), vec![0, 3], "configured apps are not offered again");
        assert!(a.dirty());
    }

    #[test]
    fn no_window_to_add() {
        let mut a = app("nowin");
        a.tab = Tab::Apps;
        a.on_key(Key::Char('a'));
        assert!(a.app_form.is_none());
        assert!(a.status().contains("open the app"), "{}", a.status());
    }

    #[test]
    fn edit_name_launch_behaviour_and_delete() {
        let mut a = with_windows("editapp");
        a.add_app_from_window(1);
        a.add_app_from_window(3);
        a.app_sel = 1;
        // Renommer : « q » se tape dans le champ, il ne quitte pas.
        a.on_key(Key::Char('n'));
        for _ in 0.."Firefox".len() {
            a.on_key(Key::Backspace);
        }
        for c in "discord".chars() {
            a.on_key(Key::Char(c));
        }
        a.on_key(Key::Enter);
        assert!(a.status().contains("already used"), "names stay unique: {}", a.status());
        for _ in 0..7 {
            a.on_key(Key::Backspace);
        }
        for c in "Web q".chars() {
            a.on_key(Key::Char(c));
        }
        a.on_key(Key::Enter);
        assert!(!a.quit);
        assert_eq!(a.config.apps[1].name, "Web q");
        // Commande vide = jamais lancée.
        a.on_key(Key::Char('l'));
        for _ in 0..100 {
            a.on_key(Key::Backspace);
        }
        a.on_key(Key::Enter);
        assert_eq!(a.config.apps[1].launch, None);
        a.on_key(Key::Char('f'));
        assert_eq!(a.config.apps[1].if_focused, IfFocused::Stay);
        // Un raccourci vers l'application est retiré avec elle.
        a.add_shortcut(GestureSpec::Double(A), Action::FocusApp(1)).unwrap();
        a.tab = Tab::Apps;
        a.on_key(Key::Char('d'));
        assert_eq!(a.confirm_question(), "Delete Web q and its shortcut?");
        a.on_key(Key::Enter);
        assert_eq!(a.config.apps.len(), 1);
        assert!(a.status().contains("and its 1 shortcut"), "{}", a.status());
        assert!(a.config.shortcuts.iter().all(|s| s.action != Action::FocusApp(1)));
    }

    #[test]
    fn wizard_offers_apps_and_back_to_game() {
        let mut a = with_windows("wizapp");
        a.tab = Tab::Shortcuts;
        a.on_key(Key::Char('a'));
        a.on_press(A, "Xbox");
        a.on_key(Key::Enter); // double click
        for _ in 0..4 {
            a.on_key(Key::Down);
        }
        a.on_key(Key::Enter); // show an app...
        assert!(a.wizard.is_none() && a.status().contains("Apps tab"), "no app yet: {}", a.status());

        a.add_app_from_window(1);
        a.add_app_from_window(3);
        a.on_key(Key::Char('a'));
        a.on_press(A, "Xbox");
        a.on_key(Key::Enter);
        for _ in 0..4 {
            a.on_key(Key::Down);
        }
        a.on_key(Key::Enter);
        a.on_key(Key::Down);
        a.on_key(Key::Enter);
        assert_eq!(a.config.shortcuts.last().unwrap().action, Action::FocusApp(1));
        assert_eq!(a.config.describe_action(&Action::FocusApp(1)), "show Firefox");

        a.on_key(Key::Char('a'));
        a.on_press(R3, "Xbox");
        a.on_key(Key::Down);
        a.on_key(Key::Enter); // single click R3
        for _ in 0..9 {
            a.on_key(Key::Down);
        }
        a.on_key(Key::Enter);
        assert_eq!(
            a.config.shortcuts.last().unwrap(),
            &Shortcut { gesture: GestureSpec::Single(R3), action: Action::BackToGame, enabled: true }
        );
    }

    #[test]
    fn shortcut_from_the_apps_tab() {
        let mut a = with_windows("appshortcut");
        a.add_app_from_window(1);
        assert!(a.status().contains("Press Enter"), "{}", a.status());
        a.on_key(Key::Enter);
        assert_eq!(a.wizard, Some(Wizard::Button));
        a.on_press(A, "Xbox");
        a.on_key(Key::Enter); // double click : pas d'étape « action »
        assert!(a.wizard.is_none());
        assert_eq!(
            a.config.shortcuts.last().unwrap(),
            &Shortcut { gesture: GestureSpec::Double(A), action: Action::FocusApp(0), enabled: true }
        );
        assert_eq!(a.shortcuts_of_app(0), vec![GestureSpec::Double(A)]);
        assert_eq!(a.tab, Tab::Apps);
        // Combo depuis Apps, puis annulation : la prochaine fois depuis Shortcuts, l'action est redemandée.
        a.on_key(Key::Char('k'));
        a.on_press(A, "Xbox");
        a.on_key(Key::Down);
        a.on_key(Key::Down);
        a.on_key(Key::Enter);
        a.on_key(Key::Esc);
        assert!(a.wizard_preset.is_none());
        a.tab = Tab::Shortcuts;
        a.on_key(Key::Char('a'));
        a.on_press(A, "Xbox");
        a.on_key(Key::Enter);
        assert!(matches!(a.wizard, Some(Wizard::Action { .. })));
    }

    #[test]
    fn disable_instead_of_delete() {
        let mut a = app("toggle-sc");
        a.tab = Tab::Shortcuts;
        let n = a.config.shortcuts.len();
        a.on_key(Key::Char('e'));
        assert!(!a.config.shortcuts[0].enabled);
        assert_eq!(a.config.shortcuts.len(), n, "kept");
        assert!(a.footer_keys().contains(&("e", "enable")));
        // Même geste ajouté pendant qu'il est désactivé : réactiver l'ancien est refusé.
        let g = a.config.shortcuts[0].gesture;
        a.add_shortcut(g, Action::Workspace(7)).unwrap();
        a.shortcut_sel = 0;
        a.on_key(Key::Char(' '));
        assert!(!a.config.shortcuts[0].enabled);
        assert!(a.status().contains("Can't enable") && a.status().contains("#4"), "{}", a.status());
        // Après désactivation de l'autre, ça marche.
        a.toggle_shortcut(n);
        a.toggle_shortcut(0);
        assert!(a.config.shortcuts[0].enabled);
        assert!(a.dirty());
    }

    #[test]
    fn disabled_app_blocks_its_shortcut_flow() {
        let mut a = with_windows("toggle-app");
        a.add_app_from_window(1);
        a.on_key(Key::Char('e'));
        assert!(!a.config.apps[0].enabled);
        assert!(!a.footer_keys().iter().any(|(k, _)| *k == "Enter"), "Enter is hidden while disabled");
        a.on_key(Key::Enter);
        assert!(a.wizard.is_none() && a.status().contains("disabled"), "{}", a.status());
        a.on_key(Key::Char('e'));
        assert!(a.config.apps[0].enabled);
    }

    #[test]
    fn footer_only_lists_what_works_now() {
        let mut a = app("footer");
        a.service = ServiceState::Running;
        let keys = a.footer_keys();
        assert!(keys.contains(&("t", "stop service")) && keys.contains(&("r", "restart service")));
        assert!(!keys.iter().any(|(k, _)| *k == "s"), "nothing to save");
        a.service = ServiceState::Stopped;
        let keys = a.footer_keys();
        assert!(keys.contains(&("t", "start service")) && !keys.iter().any(|(k, _)| *k == "r"));
        assert_eq!(a.on_key(Key::Char('r')), Effect::None);
        a.service = ServiceState::NotInstalled;
        assert!(!a.footer_keys().iter().any(|(k, _)| *k == "t"));
        assert_eq!(a.on_key(Key::Char('t')), Effect::None);
        a.config.cycle = Cycle::All;
        assert!(a.footer_keys().contains(&("s", "save")));
        a.tab = Tab::Apps;
        assert!(!a.footer_keys().iter().any(|(k, _)| *k == "d"), "no app selected: no delete");
    }

    #[test]
    fn windows_offers_only_app_actions() {
        let mut a = with_windows("winmode");
        a.windows_mode = true;
        a.add_app_from_window(1);
        a.tab = Tab::Shortcuts;
        a.on_key(Key::Char('a'));
        a.on_press(A, "XInput #1");
        a.on_key(Key::Enter);
        assert_eq!(a.action_choices(), &WINDOWS_ACTION_CHOICES);
        a.on_key(Key::Enter); // show an app...
        a.on_key(Key::Enter); // Discord
        assert_eq!(a.config.shortcuts.last().unwrap().action, Action::FocusApp(0));
        assert!(a.unavailable_here(&Action::NextWorkspace));
        assert!(!a.unavailable_here(&Action::BackToGame));
    }

    #[test]
    fn names_from_window_classes() {
        assert_eq!(suggest_name("discord"), "Discord");
        assert_eq!(suggest_name("com.spotify.Client"), "Client");
        assert_eq!(suggest_name("Spotify"), "Spotify");
        assert_eq!(suggest_name(""), "App");
    }

    #[test]
    fn reset_all_asks_then_restores_defaults_unsaved() {
        let mut a = app("reset");
        a.on_key(Key::Char('4'));
        a.config.engine.double_click_window_ms = 450;
        a.on_key(Key::Char('R'));
        assert_eq!(a.confirm, Some(Confirm::ResetAll));
        assert!(a.footer_keys().contains(&("y", "reset")));
        a.on_key(Key::Char('n'));
        assert_eq!(a.config.engine.double_click_window_ms, 450, "n keeps everything");
        a.on_key(Key::Char('R'));
        a.on_key(Key::Char('y'));
        assert_eq!(a.config, Config::platform_defaults());
        assert!(a.dirty() || a.saved == Config::platform_defaults(), "written only with s");
    }

    #[test]
    fn new_settings_toggle() {
        let mut a = app("newsettings");
        a.on_key(Key::Char('4'));
        for _ in 0..8 {
            a.on_key(Key::Down);
        }
        a.on_key(Key::Char('+'));
        assert_eq!(a.config.windows_input, config::WindowsInput::RawInput);
        a.on_key(Key::Down);
        a.on_key(Key::Char('+'));
        assert_eq!(a.config.updates, config::UpdateMode::Ask);
        assert_eq!(a.setting_rows()[9].1, "ask when cds opens");
        a.on_key(Key::Char('+'));
        assert_eq!(a.config.updates, config::UpdateMode::Auto);
        a.on_key(Key::Char('-'));
        a.on_key(Key::Char('-'));
        assert_eq!(a.config.updates, config::UpdateMode::Off);
    }

    #[test]
    fn autosave_waits_then_saves_and_applies() {
        let mut a = app("autosave");
        let svc = FakeService::default();
        *svc.running.borrow_mut() = true;
        a.service = ServiceState::Running;
        a.on_key(Key::Char('4'));
        a.on_key(Key::Char('+'));
        assert!(!a.autosave_tick(Instant::now() + ms(5000), &svc), "off by default: nothing saved");
        assert!(a.dirty());
        a.config.autosave = true;
        a.on_key(Key::Char('+'));
        assert!(!a.autosave_due(Instant::now()), "not right after a change");
        assert!(a.autosave_tick(Instant::now() + ms(1100), &svc));
        assert!(!a.dirty());
        assert_eq!(*svc.calls.borrow(), vec!["restart"], "one restart for several changes");
        assert_eq!(config::load(&a.config_path).unwrap().config, a.config);
        let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
    }

    #[test]
    fn autosave_never_interrupts_and_q_saves() {
        let mut a = app("autosave2");
        a.config.autosave = true;
        a.saved.autosave = true;
        a.on_key(Key::Char('4'));
        a.on_key(Key::Enter);
        a.on_key(Key::Right);
        assert!(a.setting_edit);
        assert!(!a.autosave_due(Instant::now() + ms(5000)), "value still being adjusted");
        a.on_key(Key::Enter);
        assert!(a.autosave_due(Instant::now() + ms(5000)));
        assert_eq!(a.on_key(Key::Char('q')), Effect::SaveAndQuit, "q saves without asking");
        // Désactiver l'enregistrement automatique : ce choix est enregistré lui aussi.
        let mut b = app("autosave3");
        b.config.autosave = true;
        b.saved.autosave = true;
        b.config.autosave = false;
        assert!(b.autosave_due(Instant::now() + ms(5000)));
    }
}
