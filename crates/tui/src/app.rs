//! État et logique de l'interface, sans terminal ni système : entièrement testable.
//!
//! Les touches produisent un `Effect` que `perform` applique (enregistrer,
//! démarrer ou redémarrer le service) au travers du trait `Service`.

use std::collections::VecDeque;
use std::path::PathBuf;

use config::{Action, AppSpec, Config, Cycle, GestureSpec, IfFocused, Shortcut, Target};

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
    Pick { choices: Vec<usize>, sel: usize },
    Edit { index: usize, field: Field, text: String },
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
    Gesture { button: Target, sel: usize },
    /// Combinaison : attente du bouton à maintenir.
    Hold { button: Target },
    Action { gesture: GestureSpec, sel: usize },
    Number { gesture: GestureSpec, digits: String },
    /// Choix de l'application à afficher.
    App { gesture: GestureSpec, sel: usize },
}

pub const GESTURE_CHOICES: [&str; 3] = ["double click", "single click", "combo (hold another button, then this one)"];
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
    StartStop,
    Restart,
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
pub const SETTINGS_COUNT: usize = 6;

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
    pub windows: Vec<OpenWindow>,
    pub app_sel: usize,
    pub app_form: Option<AppForm>,
    pub status: String,
    pub confirm_quit: bool,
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
            windows: Vec::new(),
            app_sel: 0,
            app_form: None,
            status: note.unwrap_or_else(|| "Press ? for help.".into()),
            confirm_quit: false,
            quit: false,
        }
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
                    self.status = "The button to hold must be different: press another one.".into();
                } else {
                    self.wizard = Some(Wizard::Action { gesture: GestureSpec::Combo { hold: target, button }, sel: 0 });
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
        ]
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
            _ => e.max_actions_per_minute = Self::step(u64::from(e.max_actions_per_minute), delta, 5, 5, 60) as u32,
        }
    }

    // ---- raccourcis -----------------------------------------------------

    /// Ajoute un raccourci s'il ne fait pas doublon et n'utilise pas la combinaison d'urgence.
    pub fn add_shortcut(&mut self, gesture: GestureSpec, action: Action) -> Result<(), String> {
        if let Some(i) = self.config.shortcuts.iter().position(|s| s.gesture == gesture) {
            return Err(format!("\"{}\" is already used by shortcut #{}.", describe_gesture(gesture), i + 1));
        }
        let (e1, e2) = self.config.emergency;
        if let GestureSpec::Combo { hold, button } = gesture {
            if (hold == e1 && button == e2) || (hold == e2 && button == e1) {
                return Err("This combo is the emergency combo: pick other buttons.".into());
            }
        }
        self.config.shortcuts.push(Shortcut { gesture, action });
        self.shortcut_sel = self.config.shortcuts.len() - 1;
        let exposure: Vec<String> = gesture.targets().iter().map(|t| format!("{}: {}", friendly(*t), t.game_exposure())).collect();
        self.status = format!("Added (not saved yet, press s). {}", exposure.join(" · "));
        Ok(())
    }

    fn finish(&mut self, gesture: GestureSpec, action: Action) {
        match self.add_shortcut(gesture, action) {
            Ok(()) => self.wizard = None,
            Err(e) => {
                self.status = e;
                self.wizard = None;
            }
        }
    }

    fn wizard_key(&mut self, key: Key) {
        let Some(w) = self.wizard.clone() else { return };
        if key == Key::Esc {
            self.wizard = None;
            self.status = "Cancelled.".into();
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
                    self.wizard = Some(match sel {
                        0 => Wizard::Action { gesture: GestureSpec::Double(button), sel: 0 },
                        1 => Wizard::Action { gesture: GestureSpec::Single(button), sel: 0 },
                        _ => Wizard::Hold { button },
                    });
                } else {
                    self.wizard = Some(Wizard::Gesture { button, sel: up_down(sel, GESTURE_CHOICES.len()) });
                }
            }
            Wizard::Action { gesture, sel } => {
                if key == Key::Enter {
                    match sel {
                        0 => self.finish(gesture, Action::NextWorkspace),
                        1 => self.finish(gesture, Action::PreviousWorkspace),
                        2 => self.finish(gesture, Action::LastWorkspace),
                        3 => self.wizard = Some(Wizard::Number { gesture, digits: String::new() }),
                        4 if self.config.apps.is_empty() => {
                            self.wizard = None;
                            self.status = "No app yet: add one in the Apps tab first (open the app, then press a there).".into();
                        }
                        4 => self.wizard = Some(Wizard::App { gesture, sel: 0 }),
                        _ => self.finish(gesture, Action::BackToGame),
                    }
                } else {
                    self.wizard = Some(Wizard::Action { gesture, sel: up_down(sel, ACTION_CHOICES.len()) });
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
                    _ => self.status = "Type a workspace number from 1 to 99.".into(),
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
        self.config.apps.push(AppSpec { name: name.clone(), class: w.class.clone(), launch: w.launch.clone(), if_focused: IfFocused::Back });
        self.app_sel = self.config.apps.len() - 1;
        self.status = match &w.launch {
            Some(_) => format!("Added {name}. Next: give it a shortcut in the Shortcuts tab, then press s."),
            None => format!("Added {name}. Press l to set a launch command (optional), then add a shortcut."),
        };
    }

    fn app_form_key(&mut self, key: Key) {
        let Some(form) = self.app_form.clone() else { return };
        if key == Key::Esc {
            self.app_form = None;
            self.status = "Cancelled.".into();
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
                        Field::Name if value.is_empty() => self.status = "The name cannot be empty.".into(),
                        Field::Name if self.unique_name(&value, Some(index)) != value => {
                            self.status = format!("\"{value}\" is already used by another app.")
                        }
                        Field::Name => {
                            self.config.apps[index].name = value;
                            self.app_form = None;
                            self.status = "Renamed (not saved yet, press s).".into();
                        }
                        Field::Launch => {
                            self.config.apps[index].launch = (!value.is_empty()).then_some(value);
                            self.app_form = None;
                            self.status = "Launch command changed (not saved yet, press s).".into();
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
                    self.status = "No new window found: open the app (Discord, browser...), then press a again.".into();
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
            Key::Char('f') | Key::Enter => {
                if let Some(i) = selected {
                    let app = &mut self.config.apps[i];
                    app.if_focused = match app.if_focused {
                        IfFocused::Back => IfFocused::Stay,
                        IfFocused::Stay => IfFocused::Back,
                    };
                    self.status = format!("{}: {} (not saved yet, press s).", app.name, if_focused_text(app.if_focused));
                }
            }
            Key::Char('d') | Key::Delete => {
                if let Some(i) = selected {
                    let name = self.config.apps[i].name.clone();
                    let removed = self.config.remove_app(i);
                    self.app_sel = self.app_sel.min(self.config.apps.len().saturating_sub(1));
                    self.status = match removed {
                        0 => format!("Removed {name} (not saved yet, press s)."),
                        n => format!("Removed {name} and its {n} shortcut{} (not saved yet, press s).", if n == 1 { "" } else { "s" }),
                    };
                }
            }
            _ => {}
        }
    }

    // ---- touches --------------------------------------------------------

    pub fn on_key(&mut self, key: Key) -> Effect {
        if self.wizard.is_some() {
            self.wizard_key(key);
            return Effect::None;
        }
        if self.app_form.is_some() {
            self.app_form_key(key);
            return Effect::None;
        }
        if key != Key::Char('q') {
            self.confirm_quit = false;
        }
        match key {
            Key::Char('q') | Key::Esc => {
                if self.dirty() && !self.confirm_quit {
                    self.confirm_quit = true;
                    self.status = "Unsaved changes: press s to save, or q again to quit without saving.".into();
                } else {
                    self.quit = true;
                }
                return Effect::None;
            }
            Key::Tab | Key::Right if self.tab != Tab::Settings || key == Key::Tab => {
                self.tab = self.tab.shifted(1);
                return Effect::None;
            }
            Key::BackTab | Key::Left if self.tab != Tab::Settings || key == Key::BackTab => {
                self.tab = self.tab.shifted(Tab::ALL.len() - 1);
                return Effect::None;
            }
            Key::Char('1') => self.tab = Tab::Dashboard,
            Key::Char('2') => self.tab = Tab::Shortcuts,
            Key::Char('3') => self.tab = Tab::Apps,
            Key::Char('4') => self.tab = Tab::Settings,
            Key::Char('s') => return Effect::Save,
            Key::Char('?') => {
                self.status = "Tab/1-4: switch tab · s: save and apply · q: quit · Dashboard: t start/stop, r restart · Shortcuts: a add, d delete · Apps: a add, n name, l launch, f behaviour, d delete · Settings: ←/→ change".into()
            }
            _ => {}
        }
        match self.tab {
            Tab::Dashboard => match key {
                Key::Char('t') => return Effect::StartStop,
                Key::Char('r') => return Effect::Restart,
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
                    self.wizard = Some(Wizard::Button);
                    self.status = "Press the button on your controller (Esc to cancel).".into();
                }
                Key::Char('d') | Key::Delete if self.shortcut_sel < self.config.shortcuts.len() => {
                    let removed = self.config.shortcuts.remove(self.shortcut_sel);
                    self.shortcut_sel = self.shortcut_sel.min(self.config.shortcuts.len().saturating_sub(1));
                    self.status = format!("Removed \"{}\" (not saved yet, press s).", describe_gesture(removed.gesture));
                }
                _ => {}
            },
            Tab::Apps => self.apps_key(key),
            Tab::Settings => match key {
                Key::Up => self.setting_sel = self.setting_sel.saturating_sub(1),
                Key::Down => self.setting_sel = (self.setting_sel + 1).min(SETTINGS_COUNT - 1),
                Key::Left | Key::Char('-') => self.adjust_setting(-1),
                Key::Right | Key::Char('+') | Key::Enter => self.adjust_setting(1),
                _ => {}
            },
        }
        Effect::None
    }

    /// Applique un effet : enregistrer (puis redémarrer le service), démarrer / arrêter, redémarrer.
    pub fn perform(&mut self, effect: Effect, service: &dyn Service) {
        match effect {
            Effect::None => {}
            Effect::Save => {
                if let Err(e) = config::save(&self.config, &self.config_path) {
                    self.status = format!("Not saved: {e}");
                    return;
                }
                self.saved = self.config.clone();
                self.confirm_quit = false;
                self.status = match self.service.clone() {
                    ServiceState::NotInstalled => format!("Saved to {}. Install the package to run the service (see README).", self.config_path.display()),
                    ServiceState::Stopped => format!("Saved to {}. The service is stopped: press t on the dashboard to start it.", self.config_path.display()),
                    _ => match service.restart() {
                        Ok(()) => "Saved and applied: the service was restarted.".into(),
                        Err(e) => format!("Saved, but the service could not be restarted: {e}"),
                    },
                };
            }
            Effect::StartStop => {
                let (result, verb) = if self.service == ServiceState::Running { (service.stop(), "stopped") } else { (service.start(), "started") };
                self.status = match result {
                    Ok(()) => format!("Service {verb}."),
                    Err(e) => format!("Could not change the service: {e}"),
                };
                self.service = service.state();
            }
            Effect::Restart => {
                self.status = match service.restart() {
                    Ok(()) => "Service restarted.".into(),
                    Err(e) => format!("Could not restart the service: {e}"),
                };
                self.service = service.state();
            }
        }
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
            if *self.running.borrow() { ServiceState::Running } else { ServiceState::Stopped }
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
        assert_eq!(a.config.shortcuts.last().unwrap(), &Shortcut { gesture: GestureSpec::Double(A), action: Action::LastWorkspace });
        assert!(a.dirty());
        assert!(a.status.contains("ALSO"), "{}", a.status);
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
            &Shortcut { gesture: GestureSpec::Combo { hold: VIEW, button: R3 }, action: Action::Workspace(4) }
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
        assert!(a.status.contains("1 to 99"));
        assert!(a.wizard.is_some());
    }

    #[test]
    fn delete_shortcut() {
        let mut a = app("del");
        a.on_key(Key::Char('2'));
        a.on_key(Key::Down);
        a.on_key(Key::Char('d'));
        assert_eq!(a.config.shortcuts.len(), 2);
        assert!(a.config.shortcuts.iter().all(|s| s.gesture != GestureSpec::Double(Target::Key(0x13d))));
    }

    #[test]
    fn settings_stay_within_bounds() {
        let mut a = app("settings");
        a.on_key(Key::Char('4'));
        for _ in 0..50 {
            a.on_key(Key::Right);
        }
        assert_eq!(a.config.engine.double_click_window_ms, 600);
        for _ in 0..50 {
            a.on_key(Key::Left);
        }
        assert_eq!(a.config.engine.double_click_window_ms, 150);
        a.on_key(Key::Down);
        a.on_key(Key::Down);
        a.on_key(Key::Right);
        assert_eq!(a.config.cycle, Cycle::All);
        assert!(a.config.engine.validate().is_ok());
    }

    #[test]
    fn save_writes_the_file_and_restarts_a_running_service() {
        let mut a = app("save");
        let svc = FakeService::default();
        *svc.running.borrow_mut() = true;
        a.service = ServiceState::Running;
        a.on_key(Key::Char('4'));
        a.on_key(Key::Right);
        let effect = a.on_key(Key::Char('s'));
        assert_eq!(effect, Effect::Save);
        a.perform(effect, &svc);
        assert!(!a.dirty());
        assert_eq!(*svc.calls.borrow(), vec!["restart"]);
        assert!(a.status.contains("applied"), "{}", a.status);
        assert_eq!(config::load(&a.config_path).unwrap().config, a.config);
        let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
    }

    #[test]
    fn quit_asks_once_when_there_are_unsaved_changes() {
        let mut a = app("quit");
        a.on_key(Key::Char('4'));
        a.on_key(Key::Right);
        a.on_key(Key::Char('q'));
        assert!(!a.quit && a.status.contains("Unsaved"));
        a.on_key(Key::Char('q'));
        assert!(a.quit);
    }

    #[test]
    fn start_stop_toggles() {
        let mut a = app("toggle");
        let svc = FakeService::default();
        a.service = ServiceState::Stopped;
        let e = a.on_key(Key::Char('t'));
        a.perform(e, &svc);
        assert_eq!(a.service, ServiceState::Running);
        let e = a.on_key(Key::Char('t'));
        a.perform(e, &svc);
        assert_eq!(a.service, ServiceState::Stopped);
        assert_eq!(*svc.calls.borrow(), vec!["start", "stop"]);
    }

    #[test]
    fn friendly_names() {
        assert_eq!(friendly(R3), "R3 (BTN_THUMBR)");
        assert_eq!(friendly(Target::Axis(5)), "RT (ABS_RZ)");
        assert_eq!(friendly(Target::Key(0x2c4)), "BTN_TRIGGER_HAPPY5");
    }

    fn win(class: &str, title: &str, launch: Option<&str>) -> OpenWindow {
        OpenWindow { class: class.into(), title: title.into(), launch: launch.map(Into::into) }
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
        assert!(a.status.contains("open the app"), "{}", a.status);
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
        assert!(a.status.contains("already used"), "names stay unique: {}", a.status);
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
        assert_eq!(a.config.apps.len(), 1);
        assert!(a.status.contains("and its 1 shortcut"), "{}", a.status);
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
        assert!(a.wizard.is_none() && a.status.contains("Apps tab"), "no app yet: {}", a.status);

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
        assert_eq!(a.config.shortcuts.last().unwrap(), &Shortcut { gesture: GestureSpec::Single(R3), action: Action::BackToGame });
    }

    #[test]
    fn names_from_window_classes() {
        assert_eq!(suggest_name("discord"), "Discord");
        assert_eq!(suggest_name("com.spotify.Client"), "Client");
        assert_eq!(suggest_name("Spotify"), "Spotify");
        assert_eq!(suggest_name(""), "App");
    }
}
