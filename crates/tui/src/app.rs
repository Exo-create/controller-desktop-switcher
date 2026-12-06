//! État et logique de l'interface, sans terminal ni système : entièrement testable.
//!
//! Les touches produisent un `Effect` que `perform` applique (enregistrer,
//! démarrer ou redémarrer le service) au travers du trait `Service`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

/// Enregistrement automatique : délai après la dernière modification (plusieurs appuis
/// rapprochés sur + ne redémarrent le service qu'une fois).
pub const AUTOSAVE_DELAY: Duration = Duration::from_secs(1);

use config::{Action, AppSpec, Config, GestureSpec, IfFocused, Shortcut, Target};

use crate::fonts::{self, Probe, Shape};
use crate::notify::{Expect, Level, Notice, ServiceCheck};
use crate::settings::{self, Setting};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Dashboard,
    Shortcuts,
    Apps,
    Settings,
    /// Console intégrée : les commandes de cds, tapées.
    Console,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Dashboard, Tab::Shortcuts, Tab::Apps, Tab::Settings, Tab::Console];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Dashboard => t!("tab-dashboard"),
            Tab::Shortcuts => t!("tab-shortcuts"),
            Tab::Apps => t!("tab-apps"),
            Tab::Settings => t!("tab-settings"),
            Tab::Console => t!("tab-console"),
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
/// Champ de saisie d'une ligne : curseur déplaçable, collage, longueur bornée.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextInput {
    pub text: String,
    /// Position du curseur, en caractères.
    pub cursor: usize,
}

impl TextInput {
    pub const MAX: usize = 200;

    pub fn new(text: impl Into<String>) -> TextInput {
        let text: String = text.into();
        let cursor = text.chars().count();
        TextInput { text, cursor }
    }

    fn byte(&self, chars: usize) -> usize {
        self.text.char_indices().nth(chars).map_or(self.text.len(), |(i, _)| i)
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    /// Texte avant le curseur (le mot en cours d'autocomplétion y finit).
    pub fn before_cursor(&self) -> &str {
        &self.text[..self.byte(self.cursor)]
    }

    /// Remplace les caractères `from..cursor` par `with` ; le curseur se place après.
    pub fn replace_before_cursor(&mut self, from: usize, with: &str) {
        let (a, b) = (self.byte(from.min(self.cursor)), self.byte(self.cursor));
        self.text.replace_range(a..b, with);
        self.cursor = from.min(self.cursor) + with.chars().count();
    }

    /// Traite une touche d'édition ; faux si elle ne concerne pas le champ (Entrée, Échap…).
    pub fn key(&mut self, key: Key) -> bool {
        match key {
            Key::Char(c) if !c.is_control() => self.insert(&c.to_string()),
            Key::Backspace if self.cursor > 0 => {
                let (a, b) = (self.byte(self.cursor - 1), self.byte(self.cursor));
                self.text.replace_range(a..b, "");
                self.cursor -= 1;
            }
            Key::Delete if self.cursor < self.len() => {
                let (a, b) = (self.byte(self.cursor), self.byte(self.cursor + 1));
                self.text.replace_range(a..b, "");
            }
            Key::Left => self.cursor = self.cursor.saturating_sub(1),
            Key::Right => self.cursor = (self.cursor + 1).min(self.len()),
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = self.len(),
            Key::Backspace | Key::Delete => {}
            _ => return false,
        }
        true
    }

    /// Insère du texte (frappe ou collage) : retours à la ligne et tabulations deviennent des
    /// espaces, les autres caractères de contrôle sont retirés, la longueur reste bornée.
    pub fn insert(&mut self, text: &str) {
        let room = Self::MAX.saturating_sub(self.len());
        let clean: String = text
            .chars()
            .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
            .filter(|c| !c.is_control())
            .take(room)
            .collect();
        let at = self.byte(self.cursor);
        self.text.insert_str(at, &clean);
        self.cursor += clean.chars().count();
    }
}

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
        input: TextInput,
    },
    /// Retrait de raccourcis d'une app : un, plusieurs ou tous (cochés avec Espace).
    Remove {
        app: usize,
        /// Indices dans `config.shortcuts`.
        items: Vec<usize>,
        sel: usize,
        marked: Vec<bool>,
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
            ServiceState::Running => t!("service-running").into(),
            ServiceState::Stopped => t!("service-stopped").into(),
            ServiceState::Failed => t!("service-failed").into(),
            ServiceState::Starting => t!("service-starting").into(),
            ServiceState::NotInstalled => t!("service-not-installed").into(),
            ServiceState::Unknown(s) => t!("service-unknown", detail = s.as_str()),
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

/// Valeurs proposées par l'autocomplétion : actions de ce système, applications configurées.
pub fn dynamic_for(cfg: &Config) -> crate::complete::Dynamic {
    crate::complete::Dynamic {
        actions: crate::cli::actions().iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
        apps: cfg.apps.iter().map(|a| a.name.clone()).collect(),
    }
}

/// Message d'une action faite dans un menu, avec la commande qui fait la même chose dans la
/// Console : les deux façons de faire se découvrent l'une par l'autre.
pub fn with_command(text: &str, command: &str) -> String {
    format!("{text} {}", t!("notice-equivalent", command = command))
}

// ---- navigation à la manette ---------------------------------------------------------

/// Boutons qui pilotent cds : croix, A, B, X, Y, LB, RB (codes evdev, les mêmes sous Windows).
pub const NAV_BUTTONS: [u16; 10] = [0x220, 0x221, 0x222, 0x223, 0x130, 0x131, 0x133, 0x134, 0x136, 0x137];

/// Ce que fait un bouton de navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Key(Key),
    /// X : choix suivant (dans la console : prendre la proposition).
    Toggle,
    /// LB / RB : onglet précédent / suivant (même depuis la ligne de commande).
    PrevTab,
    NextTab,
}

/// Bouton → navigation : croix = flèches, A = Entrée, B = Échap, Y = aide.
pub fn nav_of(target: Target) -> Option<Nav> {
    Some(match target {
        Target::Key(0x220) => Nav::Key(Key::Up),
        Target::Key(0x221) => Nav::Key(Key::Down),
        Target::Key(0x222) => Nav::Key(Key::Left),
        Target::Key(0x223) => Nav::Key(Key::Right),
        Target::Key(0x130) => Nav::Key(Key::Enter),
        Target::Key(0x131) => Nav::Key(Key::Esc),
        Target::Key(0x133) => Nav::Toggle,
        Target::Key(0x134) => Nav::Key(Key::Char('?')),
        Target::Key(0x136) => Nav::PrevTab,
        Target::Key(0x137) => Nav::NextTab,
        _ => return None,
    })
}

/// Croix maintenue : première répétition, puis intervalle.
pub const NAV_REPEAT_FIRST: Duration = Duration::from_millis(400);
pub const NAV_REPEAT_EVERY: Duration = Duration::from_millis(90);

/// Outil de Settings → About : une touche, un libellé, et la ligne de commande qu'il exécute
/// dans la console (la même que l'on taperait : un seul chemin, et la commande s'apprend).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub key: char,
    pub label: &'static str,
    pub line: String,
}

/// Outils proposés dans About.
pub fn about_tools() -> Vec<Tool> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    let report = home.join("cds-report.txt").display().to_string();
    let tool = |key, label, line: &str| Tool { key, label, line: line.to_string() };
    vec![
        tool('c', t!("tool-check"), "check"),
        tool('u', t!("tool-update-check"), "update --check"),
        tool('i', t!("tool-update"), "update"),
        tool('d', t!("tool-report"), &format!("report -o {}", crate::console::quote(&report))),
        tool('l', t!("tool-logs"), "logs"),
        tool('v', t!("tool-config"), "config show"),
    ]
}

/// Ligne de commande d'une action (« action focus_app Discord ») : celle que `t` exécute
/// pour tester un raccourci, et que l'on peut taper soi-même.
pub fn action_line(cfg: &Config, action: &Action) -> String {
    let (name, number) = action.config_name();
    match (action, number) {
        (Action::FocusApp(i), _) => {
            format!("action {name} {}", crate::console::quote(&cfg.apps.get(*i).map(|a| a.name.clone()).unwrap_or_default()))
        }
        (_, Some(n)) => format!("action {name} {n}"),
        (_, None) => format!("action {name}"),
    }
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
    /// Arrêt d'urgence : attente des deux boutons sur la manette (`first` : le premier reçu).
    Emergency {
        first: Option<Target>,
    },
    /// Choix de l'application à afficher.
    App {
        gesture: GestureSpec,
        sel: usize,
    },
}

/// Touche de « oui » dans la langue courante (y, ou o pour « oui »).
pub fn yes_key() -> char {
    match crate::i18n::current() {
        crate::i18n::Lang::Fr => 'o',
        crate::i18n::Lang::En => 'y',
    }
}

/// Gestes proposés par l'assistant, dans l'ordre de ses choix.
pub fn gesture_choices() -> [&'static str; 3] {
    [t!("gesture-double"), t!("gesture-single"), t!("wizard-gesture-combo")]
}

/// Actions proposées par l'assistant ; sous Windows (pas de bureaux virtuels), les deux dernières.
pub fn action_choices(windows: bool) -> Vec<&'static str> {
    let all = [
        t!("action-next-workspace"),
        t!("action-previous-workspace"),
        t!("action-last-workspace"),
        t!("wizard-action-workspace-number"),
        t!("wizard-action-show-app"),
        t!("action-back-to-game"),
        t!("action-open-cds"),
    ];
    if windows {
        all[4..].to_vec()
    } else {
        all.to_vec()
    }
}

/// Ce que fait une action, en clair (« bureau suivant », « afficher Discord »).
pub fn action_text(cfg: &Config, action: &Action) -> String {
    match action {
        Action::NextWorkspace => t!("action-next-workspace").into(),
        Action::PreviousWorkspace => t!("action-previous-workspace").into(),
        Action::LastWorkspace => t!("action-last-workspace").into(),
        Action::Workspace(n) => t!("action-workspace", n = *n),
        Action::FocusApp(i) => match cfg.apps.get(*i) {
            Some(app) => t!("action-show-app", name = app.name.as_str()),
            None => t!("action-show-missing-app").into(),
        },
        Action::BackToGame => t!("action-back-to-game").into(),
        Action::OpenCds => t!("action-open-cds").into(),
    }
}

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
    Home,
    End,
    PageUp,
    PageDown,
    /// Ctrl+C : demande de quitter (une seconde fois dans la question : quitte).
    Interrupt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    None,
    Save,
    SaveAndQuit,
    StartStop,
    Restart,
    /// Commande de la console qui a besoin du vrai terminal (voir `App::pending_terminal`).
    RunInTerminal,
}

/// Question oui / non en fenêtre surgissante.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    DeleteShortcut(usize),
    DeleteApp(usize),
    /// Retirer le ou les raccourcis d'une application (l'application reste).
    RemoveAppShortcuts(usize),
    /// Tout remettre par défaut (réglages, applications, raccourcis).
    /// Réinitialiser : les réglages seuls, ou tout (apps et raccourcis compris).
    Reset,
    Quit,
    /// Commande de la console difficile à annuler (voir `App::pending`).
    Command,
}

/// Nom habituel d'un bouton de manette type Xbox, pour l'affichage.
pub fn friendly(t: Target) -> String {
    match t.usual_name() {
        Some(u) => format!("{u} ({})", t.name()),
        None => t.name(),
    }
}

pub fn if_focused_text(v: IfFocused) -> &'static str {
    match v {
        IfFocused::Back => t!("if-focused-back-sentence"),
        IfFocused::Stay => t!("if-focused-stay-sentence"),
    }
}

/// Boutons d'un geste, notation courte utilisée partout : « R3 », « R3 ×2 », « View + R3 ».
pub fn gesture_notation(g: GestureSpec) -> String {
    match g {
        GestureSpec::Single(t) => short_name(t),
        GestureSpec::Double(t) => format!("{} ×2", short_name(t)),
        GestureSpec::Combo { hold, button } => format!("{} + {}", short_name(hold), short_name(button)),
    }
}

/// Ce qu'il faut faire, en mots : « single click », « double click », « combo (hold View) ».
pub fn gesture_meaning(g: GestureSpec) -> String {
    match g {
        GestureSpec::Single(_) => t!("gesture-single").into(),
        GestureSpec::Double(_) => t!("gesture-double").into(),
        GestureSpec::Combo { hold, .. } => t!("gesture-combo", hold = short_name(hold)),
    }
}

/// Geste complet en texte (questions, messages) : « R3 ×2 (double click) ».
pub fn describe_gesture(g: GestureSpec) -> String {
    format!("{} ({})", gesture_notation(g), gesture_meaning(g))
}

/// Remplace les codes techniques des boutons connus (« BTN_THUMBR ») par leur nom habituel
/// (« R3 ») dans une ligne du journal du service.
pub fn friendly_codes(line: &str) -> String {
    let known = (0x130..=0x13e).chain([167, 0x220, 0x221, 0x222, 0x223]).map(Target::Key).chain([Target::Axis(2), Target::Axis(5)]);
    let mut out = line.to_string();
    for t in known {
        let short = short_name(t);
        let code = t.name();
        if short != code {
            // Mot entier seulement (BTN_THUMB ne doit pas toucher BTN_THUMBR).
            out = out
                .split_inclusive(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .map(|piece| {
                    let word = piece.trim_end_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
                    if word == code {
                        format!("{short}{}", &piece[word.len()..])
                    } else {
                        piece.to_string()
                    }
                })
                .collect();
        }
    }
    out
}

pub struct App {
    pub tab: Tab,
    /// Onglet d'où l'on est venu dans la console (Échap y ramène).
    pub prev_tab: Tab,
    pub console: crate::console::Console,
    /// Commande de la console en attente de confirmation.
    pub pending: Option<crate::cli::Cmd>,
    /// Commande de la console à exécuter dans le vrai terminal (`Effect::RunInTerminal`).
    pub pending_terminal: Option<crate::cli::Cmd>,
    /// La commande de la console en cours a été lancée par un bouton ailleurs (test d'un
    /// raccourci) : son résultat est aussi annoncé par une notification.
    pub notify_job: bool,
    /// La fenêtre de cds a le focus (événements du terminal ; vrai au départ).
    pub window_focused: bool,
    /// Fenêtre active d'après le bureau (vérifiée chaque seconde) : garde-fou pour les
    /// terminaux qui ne signalent pas le focus. `None` : inconnu.
    pub window_front: Option<bool>,
    /// Flèche de la croix maintenue, et le moment de sa prochaine répétition.
    pub nav_held: Option<(Key, Instant)>,
    /// Contexte des commandes : le vrai (fichier, service) ; un faux dans les tests.
    pub ctx_factory: fn() -> Result<crate::commands::Ctx, String>,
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
    /// Valeur d'avant la modification en cours (Échap la rétablit).
    pub setting_before: Option<Config>,
    /// Settings : l'explication supplémentaire du réglage sélectionné est ouverte (touche i).
    /// Informations de l'entrée About (version installée, système, documentation).
    pub about: About,
    /// Date de modification du fichier de réglages quand cette fenêtre l'a lu ou écrit
    /// (pour voir s'il a été changé ailleurs : autre fenêtre cds, `cds config …`).
    pub file_stamp: Option<SystemTime>,
    /// Moment de la dernière modification de la configuration (enregistrement automatique).
    pub last_edit: Option<Instant>,
    /// Bouton actif de la question ouverte (←/→ le change, Entrée l'actionne).
    pub button_focus: usize,
    /// Indices sur la police du terminal (pour l'apparence arrondie ou carrée).
    pub probe: Probe,
    /// Couleurs et fond du terminal, recueillis une fois au démarrage.
    pub terminal: crate::theme::Terminal,
    /// Langue du système (pour « Auto »), détectée une fois au démarrage.
    pub system_lang: crate::i18n::Lang,
    /// Interface pour Windows : pas d'actions de bureau virtuel (réglé par `main`, faux dans les tests).
    pub windows_mode: bool,
    pub quit: bool,
}

/// Informations de l'entrée About, recueillies une fois au lancement (par `main`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    /// Système : « Arch Linux », « Windows 11 23H2 (build 22631) »…
    pub system: String,
    /// Version installée, d'où elle vient (paquet, commit) ; vide si inconnue.
    pub installed: String,
    /// Guide de l'utilisateur, là où il est installé.
    pub guide: String,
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
        let file_stamp = std::fs::metadata(&config_path).and_then(|m| m.modified()).ok();
        // Historique gardé entre les sessions, sauf dans les tests.
        let history = if cfg!(test) { None } else { crate::console::history_path() };
        Self {
            tab: Tab::Dashboard,
            prev_tab: Tab::Dashboard,
            console: crate::console::Console::new(history, dynamic_for(&config)),
            pending: None,
            pending_terminal: None,
            notify_job: false,
            window_focused: true,
            window_front: None,
            nav_held: None,
            ctx_factory: crate::commands::Ctx::real,
            saved: config.clone(),
            config,
            config_path,
            service: ServiceState::Unknown(t!("checking").into()),
            hyprland: t!("checking").into(),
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
            terminal: crate::theme::Terminal::default(),
            system_lang: crate::i18n::Lang::En,
            button_focus: 0,
            setting_before: None,
            file_stamp,
            about: About::default(),
            last_edit: None,
            probe: Probe::default(),
            windows_mode: false,
            quit: false,
        }
    }

    /// Actions proposées par l'assistant.
    pub fn action_choices(&self) -> Vec<&'static str> {
        action_choices(self.windows_mode)
    }

    /// Action de bureau virtuel, impossible sous Windows.
    pub fn unavailable_here(&self, action: &Action) -> bool {
        self.windows_mode && action.is_workspace()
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
            return vec![("Esc", t!("hint-close-help"))];
        }
        // Question : les touches de chaque choix sont sur ses boutons.
        if self.confirm.is_some() {
            return vec![("←/→", t!("hint-choose")), ("Enter", t!("hint-confirm")), ("Esc", t!("hint-cancel"))];
        }
        match &self.wizard {
            Some(Wizard::Button | Wizard::Hold { .. } | Wizard::Emergency { .. }) => {
                return vec![("controller", t!("hint-press-button")), ("Esc", t!("hint-cancel"))]
            }
            Some(Wizard::Number { .. }) => {
                return vec![("0-9", t!("hint-type")), ("Enter", t!("hint-confirm")), ("Esc", t!("hint-cancel"))]
            }
            Some(_) => return vec![("↑/↓", t!("hint-choose")), ("Enter", t!("hint-confirm")), ("Esc", t!("hint-cancel"))],
            None => {}
        }
        match &self.app_form {
            Some(AppForm::Pick { .. }) => return vec![("↑/↓", t!("hint-choose")), ("Enter", t!("hint-add")), ("Esc", t!("hint-cancel"))],
            Some(AppForm::Edit { .. }) => return vec![("Enter", t!("hint-confirm")), ("Esc", t!("hint-cancel")), ("←/→", t!("hint-move"))],
            Some(AppForm::Remove { marked, .. }) => {
                let all = marked.iter().all(|&m| m);
                let enter = if marked.iter().any(|&m| m) { t!("hint-remove-selected") } else { t!("hint-remove-this-one") };
                return vec![
                    ("Space", t!("hint-select")),
                    ("a", if all { t!("hint-select-none") } else { t!("hint-select-all") }),
                    ("Enter", enter),
                    ("Esc", t!("hint-cancel")),
                ];
            }
            None => {}
        }
        if self.setting_edit {
            return vec![("←/→", t!("hint-change")), ("Enter", t!("hint-done"))];
        }
        // Seulement les touches qui font quelque chose maintenant.
        let mut keys: Vec<(&'static str, &'static str)> = Vec::new();
        match self.tab {
            Tab::Dashboard => match self.service {
                _ if self.service_check.is_some() => {}
                ServiceState::Running => keys.extend([("t", t!("hint-stop-service")), ("r", t!("hint-restart-service"))]),
                ServiceState::NotInstalled => {}
                _ => keys.push(("t", t!("hint-start-service"))),
            },
            Tab::Shortcuts => {
                keys.push(("a", t!("hint-add")));
                if let Some(sc) = self.config.shortcuts.get(self.shortcut_sel) {
                    keys.push(("e", if sc.enabled { t!("hint-disable") } else { t!("hint-enable") }));
                    keys.push(("t", t!("hint-test")));
                    keys.push(("d", t!("hint-delete")));
                }
            }
            Tab::Apps => {
                if let Some(app) = self.config.apps.get(self.app_sel) {
                    if app.enabled {
                        keys.push(("Enter", t!("hint-add-shortcut")));
                    }
                    keys.push(("a", t!("hint-add-app")));
                    keys.push(("e", if app.enabled { t!("hint-disable") } else { t!("hint-enable") }));
                    match self.shortcuts_of_app(self.app_sel).len() {
                        0 => {}
                        1 => keys.push(("x", t!("hint-remove-shortcut"))),
                        _ => keys.push(("x", t!("hint-remove-shortcuts"))),
                    }
                    keys.extend([
                        ("n", t!("hint-rename")),
                        ("f", t!("hint-change-pressed-again")),
                        ("l", t!("hint-change-if-closed")),
                        ("d", t!("hint-delete-app")),
                    ]);
                } else if !self.pickable_windows().is_empty() {
                    keys.push(("a", t!("hint-add-app")));
                }
            }
            Tab::Console => match &self.console.job {
                Some(job) if job.cancellable => keys.push(("Esc", t!("hint-stop"))),
                Some(_) => {}
                None if !self.console.focused => {
                    keys.push(("↑/↓", t!("hint-choose")));
                    keys.push(("Enter", t!("hint-type-command")));
                    keys.push(("PgUp/PgDn", t!("hint-scroll")));
                }
                None => {
                    keys.push(("↑/↓", t!("hint-choose")));
                    if self.console.selected().is_some() {
                        keys.push(("Tab", t!("hint-complete")));
                    }
                    keys.push(("Enter", t!("hint-run")));
                    if !self.console.output.is_empty() {
                        keys.push(("PgUp/PgDn", t!("hint-scroll")));
                    }
                    keys.push(("?", t!("hint-help")));
                    keys.push(("Esc", if self.console.input.text.is_empty() { t!("hint-leave-line") } else { t!("hint-clear") }));
                }
            },
            Tab::Settings => {
                keys.push(("↑/↓", t!("hint-choose")));
                let current = self.current_setting();
                if current.kind() != settings::Kind::Info {
                    keys.push(("Enter", t!("hint-change")));
                }
                keys.push(("R", t!("hint-reset")));
            }
        }
        if self.dirty() {
            keys.push(("s", t!("hint-save")));
        }
        keys
    }

    /// Raccourcis globaux (toujours à la même place, à droite de la barre), avec leur
    /// disponibilité maintenant : dans un champ de saisie, les lettres s'écrivent ;
    /// dans une fenêtre ouverte, changer d'onglet ou ouvrir l'aide n'a pas de sens.
    pub fn global_keys(&self) -> [(&'static str, &'static str, bool); 3] {
        let typing = self.typing();
        let modal = typing || self.confirm.is_some() || self.wizard.is_some() || self.app_form.is_some() || self.setting_edit;
        [("Tab", t!("hint-tabs"), !modal && !self.help), ("?", t!("hint-help"), !modal), ("q", t!("hint-quit"), !typing)]
    }

    /// Un champ de saisie a le clavier : les lettres (dont q et ?) y sont écrites.
    pub fn typing(&self) -> bool {
        matches!(self.app_form, Some(AppForm::Edit { .. }))
            || matches!(self.wizard, Some(Wizard::Number { .. }))
            || (self.tab == Tab::Console
                && self.console.focused
                && self.confirm.is_none()
                && self.wizard.is_none()
                && self.app_form.is_none())
    }

    /// Quitter, demandé avec q (ou Ctrl+C) : on ferme tout de suite, sans « êtes-vous sûr ? ».
    /// Ce qui était ouvert est annulé. Seule exception : des changements non enregistrés sans
    /// enregistrement automatique ; la question porte alors sur eux (s / q / Échap), et un
    /// second q quitte sans enregistrer.
    fn request_quit(&mut self) -> Effect {
        let already_asked = self.confirm == Some(Confirm::Quit);
        self.cancel_everything();
        if !self.dirty() {
            self.quit = true;
        } else if self.autosave() {
            return Effect::SaveAndQuit;
        } else if already_asked {
            self.quit = true;
        } else {
            self.confirm = Some(Confirm::Quit);
        }
        Effect::None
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
                    self.notify(Level::Warning, t!("notice-hold-must-differ"));
                } else {
                    self.gesture_chosen(GestureSpec::Combo { hold: target, button });
                }
            }
            Some(Wizard::Emergency { first: None }) => self.wizard = Some(Wizard::Emergency { first: Some(target) }),
            Some(Wizard::Emergency { first: Some(first) }) => {
                if target == first {
                    self.notify(Level::Warning, t!("notice-hold-must-differ"));
                } else {
                    self.wizard = None;
                    self.config.emergency = (first, target);
                    let pair = format!("{} + {}", first.short_name(), target.short_name());
                    self.notify(Level::Success, t!("notice-emergency-buttons", pair = pair.as_str()));
                }
            }
            _ => {}
        }
    }

    /// La manette pilote cds en ce moment (réglage activé, fenêtre au premier plan).
    pub fn nav_active(&self) -> bool {
        self.config.controller_nav != config::ControllerNav::Off && self.window_focused && self.window_front != Some(false)
    }

    /// Le bureau dit si la fenêtre active est celle de cds.
    pub fn on_window_front(&mut self, front: Option<bool>) {
        self.window_front = front;
        if front == Some(false) {
            self.nav_held = None;
        }
    }

    /// Ce que le service doit mettre en pause maintenant : tout pendant le choix d'un bouton ;
    /// pendant la navigation, ses boutons ou tout, selon le réglage.
    pub fn pause_wanted(&self) -> Option<platform::capture::Pause> {
        use platform::capture::Pause;
        if self.capturing() {
            return Some(Pause::All);
        }
        match (self.nav_active(), self.config.controller_nav) {
            (true, config::ControllerNav::Buttons) => Some(Pause::Buttons(NAV_BUTTONS.to_vec())),
            (true, config::ControllerNav::All) => Some(Pause::All),
            _ => None,
        }
    }

    /// Bouton de manette appuyé (`pressed`) ou relâché. Un bouton attendu (assistant) est
    /// pris comme choix ; sinon, navigation activée et fenêtre au premier plan, il pilote cds.
    pub fn on_pad(&mut self, target: Target, pressed: bool, device: &str) -> Effect {
        let capturing = self.capturing();
        if pressed {
            self.on_press(target, device);
        }
        let Some(nav) = nav_of(target).filter(|_| !capturing && self.nav_active()) else { return Effect::None };
        if !pressed {
            if matches!((nav, self.nav_held), (Nav::Key(k), Some((held, _))) if k == held) {
                self.nav_held = None;
            }
            return Effect::None;
        }
        match nav {
            Nav::Key(k) => {
                if matches!(k, Key::Up | Key::Down | Key::Left | Key::Right) {
                    self.nav_held = Some((k, Instant::now() + NAV_REPEAT_FIRST));
                }
                self.on_key(k)
            }
            Nav::Toggle => self.on_key(if self.tab == Tab::Console && self.console.focused { Key::Tab } else { Key::Char(' ') }),
            Nav::PrevTab | Nav::NextTab => {
                self.console.focused = false;
                self.on_key(if nav == Nav::NextTab { Key::Tab } else { Key::BackTab })
            }
        }
    }

    /// Croix maintenue : répète la flèche (appelé à chaque tour de la boucle).
    pub fn nav_tick(&mut self, now: Instant) -> Effect {
        match self.nav_held {
            Some((k, at)) if now >= at && self.nav_active() => {
                self.nav_held = Some((k, now + NAV_REPEAT_EVERY));
                self.on_key(k)
            }
            _ => Effect::None,
        }
    }

    /// Le terminal dit que la fenêtre a gagné ou perdu le focus.
    pub fn on_focus(&mut self, focused: bool) {
        self.window_focused = focused;
        if focused {
            // Le terminal est plus rapide que la vérification du bureau : on le croit.
            self.window_front = None;
        } else {
            self.nav_held = None;
        }
    }

    /// Arrêt d'urgence → « Autres boutons… » : les deux boutons se choisissent sur la manette.
    pub fn pick_emergency_buttons(&mut self) {
        self.setting_edit = false;
        self.setting_before = None;
        self.wizard = Some(Wizard::Emergency { first: None });
    }

    // ---- réglages -------------------------------------------------------

    /// Réglages listés sur ce système, dans l'ordre.
    pub fn settings(&self) -> Vec<Setting> {
        settings::visible(self.windows_mode)
    }

    /// Réglage sélectionné.
    pub fn current_setting(&self) -> Setting {
        let list = self.settings();
        list[self.setting_sel.min(list.len() - 1)]
    }

    /// Valeur affichée dans la liste ; « Auto » de l'apparence dit ce qu'il a choisi.
    pub fn setting_value(&self, s: Setting) -> String {
        let value = s.value_text(&self.config);
        if s == Setting::Look && self.config.look == config::Look::Auto {
            let shape = match self.shape().0 {
                Shape::Rounded => t!("choice-look-rounded"),
                Shape::Square => t!("choice-look-square"),
                Shape::Ascii => "ASCII",
            };
            format!("{value} ({shape})")
        } else if s == Setting::Language && self.config.language == config::Language::Auto {
            let name = match self.system_lang {
                crate::i18n::Lang::En => "English",
                crate::i18n::Lang::Fr => "Français",
            };
            format!("{value} ({name})")
        } else if s == Setting::EmergencyButtons && s.choice_index(&self.config) == crate::settings::EMERGENCY_PAIRS.len() {
            let (x, y) = self.config.emergency;
            format!("{} + {}", x.short_name(), y.short_name())
        } else if s == Setting::Colors && self.config.colors == config::Colors::Auto {
            let chosen = match crate::theme::mode(self.config.colors, self.config.terminal_theme, &self.terminal) {
                crate::theme::Mode::None => t!("choice-colors-none"),
                crate::theme::Mode::Terminal => t!("choice-colors-terminal"),
                crate::theme::Mode::Palette(crate::theme::Background::Light, _) => t!("choice-colors-light"),
                crate::theme::Mode::Palette(crate::theme::Background::Dark, _) => t!("choice-colors-dark"),
            };
            format!("{value} ({chosen})")
        } else {
            value
        }
    }

    /// Langue de l'interface, d'après le réglage et la langue du système.
    pub fn lang(&self) -> crate::i18n::Lang {
        crate::i18n::resolve(self.config.language, self.system_lang)
    }

    /// Couleurs et symboles de l'image à dessiner, d'après les réglages et le terminal.
    pub fn look(&self) -> crate::theme::Look {
        let shape = self.shape().0;
        crate::theme::Look {
            theme: crate::theme::Theme::new(crate::theme::mode(self.config.colors, self.config.terminal_theme, &self.terminal)),
            glyphs: crate::theme::Glyphs::for_shape(shape),
            shape,
        }
    }

    pub fn adjust_setting(&mut self, delta: i64) {
        let current = self.current_setting();
        // « Autres boutons… » n'est pas une valeur : y arriver ouvre le choix sur la manette.
        if current == Setting::EmergencyButtons {
            let n = crate::settings::EMERGENCY_PAIRS.len() as i64 + 1;
            let next = (current.choice_index(&self.config) as i64 + delta).rem_euclid(n) as usize;
            if next == crate::settings::EMERGENCY_PAIRS.len() {
                self.pick_emergency_buttons();
            } else {
                current.choose(&mut self.config, next);
            }
            return;
        }
        current.adjust(&mut self.config, delta);
    }

    // ---- raccourcis -----------------------------------------------------

    /// Active ou désactive un raccourci. Réactiver est refusé si le même geste est
    /// déjà pris par un autre raccourci actif (sinon un appui ferait deux choses).
    pub fn toggle_shortcut(&mut self, i: usize) {
        let Some(sc) = self.config.shortcuts.get(i).copied() else { return };
        let name = describe_gesture(sc.gesture);
        if sc.enabled {
            self.config.shortcuts[i].enabled = false;
            self.notify(Level::Success, t!("notice-shortcut-disabled", name = name.as_str()));
            return;
        }
        if let Some(j) = self.config.shortcuts.iter().enumerate().position(|(j, o)| j != i && o.enabled && o.gesture == sc.gesture) {
            let other = format!("{} → {}", gesture_notation(sc.gesture), action_text(&self.config, &self.config.shortcuts[j].action));
            self.notify(Level::Warning, t!("notice-cannot-enable", name = name.as_str(), other = other));
            return;
        }
        self.config.shortcuts[i].enabled = true;
        match sc.action {
            Action::FocusApp(a) if self.config.apps.get(a).is_some_and(|x| !x.enabled) => {
                let app = self.config.apps[a].name.clone();
                self.notify(Level::Warning, t!("notice-shortcut-enabled-app-off", name = name.as_str(), app = app));
            }
            _ => self.notify(Level::Success, t!("notice-shortcut-enabled", name = name.as_str())),
        }
    }

    /// Active ou désactive une application (et donc ses raccourcis).
    pub fn toggle_app(&mut self, i: usize) {
        let Some(app) = self.config.apps.get_mut(i) else { return };
        app.enabled = !app.enabled;
        let (name, on) = (app.name.clone(), app.enabled);
        let count = self.shortcuts_of_app(i).len();
        let text =
            if on { t!("notice-app-enabled", name = name.as_str()) } else { t!("notice-app-disabled", name = name.as_str(), n = count) };
        self.notify(Level::Success, text);
    }

    /// Ajoute un raccourci s'il ne fait pas doublon et n'utilise pas la combinaison d'urgence.
    pub fn add_shortcut(&mut self, gesture: GestureSpec, action: Action) -> Result<(), String> {
        if let Some(i) = self.config.shortcuts.iter().position(|s| s.enabled && s.gesture == gesture) {
            let other = action_text(&self.config, &self.config.shortcuts[i].action);
            return Err(t!("notice-gesture-taken", gesture = describe_gesture(gesture), action = other));
        }
        let (e1, e2) = self.config.emergency;
        if let (true, GestureSpec::Combo { hold, button }) = (self.config.emergency_enabled, gesture) {
            if (hold == e1 && button == e2) || (hold == e2 && button == e1) {
                return Err(t!("notice-emergency-combo").into());
            }
        }
        self.config.shortcuts.push(Shortcut { gesture, action, enabled: true });
        self.shortcut_sel = self.config.shortcuts.len() - 1;
        let shared: Vec<String> = gesture.targets().iter().filter(|t| t.game_exposure().contains("ALSO")).map(|t| short_name(*t)).collect();
        if shared.is_empty() {
            self.notify(Level::Success, t!("notice-shortcut-added"));
        } else {
            self.notify(Level::Success, t!("notice-shortcut-added-shared", buttons = shared.join(" + ")));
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
            self.notify(Level::Info, t!("notice-cancelled"));
            return;
        }
        let up_down = |sel: usize, len: usize| match key {
            Key::Up => sel.saturating_sub(1),
            Key::Down => (sel + 1).min(len - 1),
            _ => sel,
        };
        match w {
            Wizard::Button | Wizard::Hold { .. } | Wizard::Emergency { .. } => {}
            Wizard::Gesture { button, sel } => {
                if key == Key::Enter {
                    match sel {
                        0 => self.gesture_chosen(GestureSpec::Double(button)),
                        1 => self.gesture_chosen(GestureSpec::Single(button)),
                        _ => self.wizard = Some(Wizard::Hold { button }),
                    }
                } else {
                    self.wizard = Some(Wizard::Gesture { button, sel: up_down(sel, gesture_choices().len()) });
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
                            self.notify(Level::Warning, t!("notice-no-app-yet"));
                        }
                        4 => self.wizard = Some(Wizard::App { gesture, sel: 0 }),
                        5 => self.finish(gesture, Action::BackToGame),
                        _ => self.finish(gesture, Action::OpenCds),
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
                    _ => self.notify(Level::Warning, t!("notice-workspace-number")),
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
            Some(_) => t!("notice-app-added", name = name.as_str()),
            None => t!("notice-app-added-no-launch", name = name.as_str()),
        };
        self.notify(Level::Success, text);
    }

    fn app_form_key(&mut self, key: Key) {
        let Some(form) = self.app_form.clone() else { return };
        if key == Key::Esc {
            self.app_form = None;
            self.notify(Level::Info, t!("notice-cancelled"));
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
            AppForm::Remove { app, items, mut sel, mut marked } => {
                let last = items.len().saturating_sub(1);
                match key {
                    Key::Up => sel = sel.saturating_sub(1),
                    Key::Down => sel = (sel + 1).min(last),
                    Key::Home => sel = 0,
                    Key::End => sel = last,
                    Key::Char(' ') => {
                        if let Some(m) = marked.get_mut(sel) {
                            *m = !*m;
                        }
                        sel = (sel + 1).min(last);
                    }
                    Key::Char('a') => {
                        let all = marked.iter().all(|&m| m);
                        marked.iter_mut().for_each(|m| *m = !all);
                    }
                    Key::Enter => {
                        // Rien de coché : Entrée retire la ligne surlignée (le pied de page le dit).
                        let chosen: Vec<usize> = if marked.iter().any(|&m| m) {
                            items.iter().zip(&marked).filter(|(_, m)| **m).map(|(&k, _)| k).collect()
                        } else {
                            items.get(sel).copied().into_iter().collect()
                        };
                        self.app_form = None;
                        self.remove_app_shortcuts(app, chosen);
                        return;
                    }
                    _ => return,
                }
                self.app_form = Some(AppForm::Remove { app, items, sel, marked });
            }
            AppForm::Edit { index, field, mut input } => match key {
                _ if input.key(key) => self.app_form = Some(AppForm::Edit { index, field, input }),
                Key::Enter => {
                    let value = input.text.trim().to_string();
                    match field {
                        Field::Name if value.is_empty() => self.notify(Level::Warning, t!("notice-name-empty")),
                        Field::Name if self.unique_name(&value, Some(index)) != value => {
                            self.notify(Level::Warning, t!("notice-name-taken", name = value.as_str()))
                        }
                        Field::Name => {
                            self.config.apps[index].name = value;
                            self.app_form = None;
                            self.notify(Level::Success, t!("notice-renamed"));
                        }
                        Field::Launch => {
                            self.config.apps[index].launch = (!value.is_empty()).then_some(value);
                            self.app_form = None;
                            self.notify(Level::Success, t!("notice-if-closed-changed"));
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
            Key::Home => self.app_sel = 0,
            Key::End => self.app_sel = count.saturating_sub(1),
            Key::Char('a') => {
                let choices = self.pickable_windows();
                if choices.is_empty() {
                    self.notify(Level::Warning, t!("notice-no-new-window"));
                } else {
                    self.app_form = Some(AppForm::Pick { choices, sel: 0 });
                }
            }
            Key::Char('n') => {
                if let Some(i) = selected {
                    self.app_form =
                        Some(AppForm::Edit { index: i, field: Field::Name, input: TextInput::new(self.config.apps[i].name.clone()) });
                }
            }
            Key::Char('l') => {
                if let Some(i) = selected {
                    let text = self.config.apps[i].launch.clone().unwrap_or_default();
                    self.app_form = Some(AppForm::Edit { index: i, field: Field::Launch, input: TextInput::new(text) });
                }
            }
            Key::Enter | Key::Char('k') => match selected {
                Some(i) if self.config.apps[i].enabled => self.start_app_shortcut(i),
                Some(_) => self.notify(Level::Warning, t!("notice-app-is-disabled")),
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
                    let text = t!("notice-if-focused", name = app.name.as_str(), what = if_focused_text(app.if_focused));
                    self.notify(Level::Info, text);
                }
            }
            Key::Char('x') => match selected {
                // Un seul raccourci : simple oui / non. Plusieurs : on choisit lesquels.
                Some(i) if self.app_shortcuts(i).len() == 1 => self.confirm = Some(Confirm::RemoveAppShortcuts(i)),
                Some(i) if !self.app_shortcuts(i).is_empty() => {
                    let items = self.app_shortcuts(i);
                    let marked = vec![false; items.len()];
                    self.app_form = Some(AppForm::Remove { app: i, items, sel: 0, marked });
                }
                Some(i) => {
                    let name = self.config.apps[i].name.clone();
                    self.notify(Level::Info, t!("notice-no-shortcut-to-remove", name = name.as_str()));
                }
                None => {}
            },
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
    /// Le service n'a pas pu être mis en pause pendant le choix d'un bouton : le dire.
    pub fn capture_failed(&mut self, detail: &str) {
        self.notify(Level::Warning, t!("notice-capture-failed", detail = detail));
    }

    /// Indices (dans `config.shortcuts`) des raccourcis qui montrent cette app.
    pub fn app_shortcuts(&self, index: usize) -> Vec<usize> {
        (0..self.config.shortcuts.len()).filter(|&k| self.config.shortcuts[k].action == Action::FocusApp(index)).collect()
    }

    /// Retire ces raccourcis de l'app et dit ce qui reste.
    fn remove_app_shortcuts(&mut self, app: usize, mut indices: Vec<usize>) {
        indices.sort_unstable();
        indices.dedup();
        for &k in indices.iter().rev() {
            if k < self.config.shortcuts.len() && self.config.shortcuts[k].action == Action::FocusApp(app) {
                self.config.shortcuts.remove(k);
            }
        }
        self.shortcut_sel = self.shortcut_sel.min(self.config.shortcuts.len().saturating_sub(1));
        let name = self.config.apps.get(app).map(|a| a.name.clone()).unwrap_or_default();
        let left = self.app_shortcuts(app).len();
        let text = t!("notice-shortcuts-removed", removed = indices.len(), name = name.as_str(), left = left);
        self.notify(Level::Success, text);
    }

    /// Conflits qui concernent ce raccourci (et lui seul), en mots : les autres raccourcis
    /// sont désignés par leurs boutons et leur action, pas par un numéro.
    pub fn conflicts_of(&self, index: usize) -> Vec<String> {
        let me = gestures::BindingId(index as u32);
        let other = |id: gestures::BindingId| {
            self.config
                .shortcuts
                .get(id.0 as usize)
                .map(|s| format!("{} → {}", gesture_notation(s.gesture), action_text(&self.config, &s.action)))
                .unwrap_or_default()
        };
        gestures::find_issues(&self.config.bindings(), self.config.emergency_combo())
            .into_iter()
            .filter_map(|issue| match issue {
                gestures::Issue::Duplicate { first, second } if second == me => Some(t!("conflict-duplicate-second", other = other(first))),
                gestures::Issue::Duplicate { first, second } if first == me => Some(t!("conflict-duplicate-first", other = other(second))),
                gestures::Issue::OverlapsEmergency { binding } if binding == me => Some(t!("conflict-emergency").into()),
                gestures::Issue::SingleDelayedByDouble { single, double, .. } if single == me => {
                    Some(t!("conflict-single-delayed", other = other(double)))
                }
                gestures::Issue::SingleDelayedByDouble { single, double, .. } if double == me => {
                    Some(t!("conflict-delays-single", other = other(single)))
                }
                _ => None,
            })
            .collect()
    }

    pub fn shortcuts_of_app(&self, index: usize) -> Vec<GestureSpec> {
        self.config.shortcuts.iter().filter(|s| s.action == Action::FocusApp(index)).map(|s| s.gesture).collect()
    }

    /// Question posée par la confirmation en cours.
    pub fn confirm_question(&self) -> String {
        match self.confirm {
            Some(Confirm::DeleteShortcut(i)) => match self.config.shortcuts.get(i) {
                Some(s) => {
                    t!("question-delete-shortcut", gesture = describe_gesture(s.gesture), action = action_text(&self.config, &s.action))
                }
                None => t!("question-delete-this-shortcut").into(),
            },
            Some(Confirm::DeleteApp(i)) => {
                let name = self.config.apps.get(i).map(|a| a.name.clone()).unwrap_or_default();
                t!("question-delete-app", name = name.as_str(), n = self.shortcuts_of_app(i).len())
            }
            Some(Confirm::RemoveAppShortcuts(i)) => {
                let name = self.config.apps.get(i).map(|a| a.name.clone()).unwrap_or_default();
                match self.shortcuts_of_app(i).as_slice() {
                    [one] => t!("question-remove-one", gesture = describe_gesture(*one), name = name.as_str()),
                    many => t!("question-remove-all", n = many.len(), name = name.as_str()),
                }
            }
            Some(Confirm::Reset) if self.autosave() => t!("question-reset-autosave").into(),
            Some(Confirm::Reset) => t!("question-reset").into(),
            Some(Confirm::Quit) => t!("question-quit").into(),
            Some(Confirm::Command) => {
                t!("question-run-command", command = self.console.history.entries.last().map(String::as_str).unwrap_or(""))
            }
            None => String::new(),
        }
    }

    fn confirm_key(&mut self, confirm: Confirm, key: Key) -> Effect {
        // Boutons : ←/→ changent le bouton actif ; Entrée fait comme sa touche.
        let buttons = self.confirm_buttons();
        match key {
            Key::Left => {
                self.button_focus = self.button_focus.saturating_sub(1);
                return Effect::None;
            }
            Key::Right => {
                self.button_focus = (self.button_focus + 1).min(buttons.len().saturating_sub(1));
                return Effect::None;
            }
            Key::Enter => {
                if let Some(&(k, _)) = buttons.get(self.button_focus) {
                    return self.handle_key(k);
                }
            }
            _ => {}
        }
        let yes = matches!(key, Key::Char('y') | Key::Char('o') | Key::Enter);
        let no = matches!(key, Key::Char('n') | Key::Esc);
        match confirm {
            // Quitter : q (ou Entrée, ou un second Ctrl+C) confirme, Échap revient à cds.
            // Avec des changements non enregistrés : s enregistre et quitte, q quitte sans
            // enregistrer (l'enregistrement automatique, lui, enregistre avant de quitter).
            Confirm::Quit => match key {
                Key::Char('s') if self.dirty() => {
                    self.confirm = None;
                    return Effect::SaveAndQuit;
                }
                // q est traité avant (request_quit) ; Entrée et y confirment aussi.
                Key::Char('y') | Key::Enter => {
                    self.confirm = None;
                    if self.dirty() {
                        // Entrée = choix sûr : ne perd rien (et l'enregistrement automatique enregistre).
                        return Effect::SaveAndQuit;
                    }
                    self.quit = true;
                }
                Key::Esc | Key::Char('n') => self.confirm = None,
                _ => {}
            },
            Confirm::DeleteShortcut(i) if yes => {
                self.confirm = None;
                if i < self.config.shortcuts.len() {
                    let removed = self.config.shortcuts.remove(i);
                    self.shortcut_sel = self.shortcut_sel.min(self.config.shortcuts.len().saturating_sub(1));
                    self.notify(Level::Success, t!("notice-shortcut-deleted", gesture = describe_gesture(removed.gesture)));
                }
            }
            Confirm::DeleteApp(i) if yes => {
                self.confirm = None;
                if i < self.config.apps.len() {
                    let name = self.config.apps[i].name.clone();
                    let removed = self.config.remove_app(i);
                    self.app_sel = self.app_sel.min(self.config.apps.len().saturating_sub(1));
                    let text = t!("notice-app-deleted", name = name.as_str(), n = removed);
                    self.notify(Level::Success, text);
                }
            }
            Confirm::RemoveAppShortcuts(i) if yes => {
                self.confirm = None;
                let all = self.app_shortcuts(i);
                self.remove_app_shortcuts(i, all);
            }
            Confirm::RemoveAppShortcuts(_) if no => {
                self.confirm = None;
                self.notify(Level::Info, t!("notice-nothing-removed"));
            }
            // s : réglages seuls (apps, raccourcis et liste des manettes gardés) ; a : tout.
            Confirm::Reset if matches!(key, Key::Char('s') | Key::Char('a')) => {
                self.confirm = None;
                let everything = key == Key::Char('a');
                let defaults = Config { mode: self.config.mode, ..Config::platform_defaults() };
                self.config = if everything {
                    defaults
                } else {
                    Config {
                        apps: std::mem::take(&mut self.config.apps),
                        shortcuts: std::mem::take(&mut self.config.shortcuts),
                        only: std::mem::take(&mut self.config.only),
                        ..defaults
                    }
                };
                if everything {
                    self.shortcut_sel = 0;
                    self.app_sel = 0;
                }
                let done = if everything { t!("notice-reset-done") } else { t!("notice-reset-settings-done") };
                if self.autosave() {
                    self.notify(Level::Success, done);
                } else {
                    self.notify(Level::Success, format!("{done} {}", t!("notice-reset-unsaved")));
                }
            }
            Confirm::Command if yes => {
                self.confirm = None;
                if let Some(cmd) = self.pending.take() {
                    self.console_start(cmd);
                }
            }
            Confirm::Command if no => {
                self.confirm = None;
                self.pending = None;
                self.console.print([crate::output::Line::dim(t!("console-not-run"))]);
            }
            Confirm::Reset if no => {
                self.confirm = None;
                self.notify(Level::Info, t!("notice-nothing-changed"));
            }
            _ if no => {
                self.confirm = None;
                self.notify(Level::Info, t!("notice-nothing-deleted"));
            }
            _ => {}
        }
        Effect::None
    }

    // ---- touches --------------------------------------------------------

    pub fn on_key(&mut self, key: Key) -> Effect {
        self.tracked(|app| app.handle_key(key))
    }

    /// Clic de souris : toujours une action qui existe au clavier (même chemin, mêmes règles).
    /// `double` : second clic rapide au même endroit, qui fait comme Entrée sur une ligne.
    pub fn on_click(&mut self, click: crate::widgets::Click, double: bool) -> Effect {
        use crate::widgets::{Click, List};
        if let Click::Key(k) = click {
            return self.on_key(k);
        }
        self.tracked(|app| {
            // Un message qui reste (erreur, avertissement) se ferme au premier geste, comme au clavier.
            if app.notice.as_ref().is_some_and(Notice::sticky) {
                app.notice = None;
            }
            match click {
                Click::Key(_) => Effect::None,
                Click::Row(list, i) => {
                    let selected = app.select_row(list, i);
                    // Double clic : comme Entrée sur la ligne (ouvrir, choisir, valider).
                    if double && selected && !(list == List::Settings && app.setting_edit) {
                        return app.handle_key(Key::Enter);
                    }
                    Effect::None
                }
                Click::Choice(i) => {
                    let current = app.current_setting();
                    if app.setting_edit {
                        app.setting_edit = false;
                        app.setting_before = None;
                    }
                    if current == Setting::EmergencyButtons && i == crate::settings::EMERGENCY_PAIRS.len() {
                        app.pick_emergency_buttons();
                    } else {
                        current.choose(&mut app.config, i);
                    }
                    Effect::None
                }
                Click::Tab(tab) => {
                    app.tab = tab;
                    Effect::None
                }
                // Un clic prend la proposition, un double clic l'exécute (comme Entrée).
                Click::Suggestion(i) => {
                    app.console.focused = true;
                    app.console.sel = i;
                    app.console.moved = true;
                    if double {
                        app.console_enter()
                    } else {
                        app.console.accept();
                        Effect::None
                    }
                }
                Click::ConsoleInput => {
                    app.console.focused = true;
                    Effect::None
                }
                Click::Adjust(delta) => {
                    app.adjust_setting(delta);
                    Effect::None
                }
                Click::Check(i) => {
                    if let Some(AppForm::Remove { sel, marked, .. }) = &mut app.app_form {
                        if let Some(m) = marked.get_mut(i) {
                            *m = !*m;
                            *sel = i;
                        }
                    }
                    Effect::None
                }
            }
        })
    }

    /// Choisit une ligne d'une liste ; faux si elle n'existe pas (ou plus).
    fn select_row(&mut self, list: crate::widgets::List, i: usize) -> bool {
        use crate::widgets::List;
        match list {
            List::Shortcuts if i < self.config.shortcuts.len() => self.shortcut_sel = i,
            List::Apps if i < self.config.apps.len() => self.app_sel = i,
            List::Settings if i < self.settings().len() => {
                // Un réglage en cours de changement garde sa nouvelle valeur.
                self.setting_edit = false;
                self.setting_before = None;
                self.setting_sel = i;
            }
            List::Popup => match (&mut self.wizard, &mut self.app_form) {
                (Some(Wizard::Gesture { sel, .. } | Wizard::Action { sel, .. } | Wizard::App { sel, .. }), _) => *sel = i,
                (_, Some(AppForm::Pick { choices, sel })) if i < choices.len() => *sel = i,
                (_, Some(AppForm::Remove { items, sel, .. })) if i < items.len() => *sel = i,
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// Exécute une action de l'utilisateur et tient les comptes communs aux touches et aux clics.
    fn tracked(&mut self, act: impl FnOnce(&mut App) -> Effect) -> Effect {
        let before = self.config.clone();
        let asked = self.confirm;
        let tab = self.tab;
        let effect = act(self);
        // Arrivée dans la console, par n'importe quel chemin : Échap ramènera ici ; en la
        // quittant, la ligne de commande perd le focus.
        if self.tab == Tab::Console && tab != Tab::Console {
            self.prev_tab = tab;
        }
        if self.tab != Tab::Console {
            self.console.focused = false;
        }
        if self.config != before {
            self.last_edit = Some(Instant::now());
        }
        // Nouvelle question : le bouton actif revient au premier (le choix habituel d'Entrée).
        if self.confirm != asked {
            self.button_focus = 0;
        }
        effect
    }

    /// Texte collé (collage « entre crochets » du terminal) : seulement dans un champ de saisie.
    pub fn on_paste(&mut self, text: &str) {
        if let Some(AppForm::Edit { input, .. }) = &mut self.app_form {
            input.insert(text);
        } else if self.typing() && self.tab == Tab::Console {
            self.console.input.insert(text);
            self.console.refresh();
        }
    }

    /// Boutons de la question ouverte : (touche, libellé), dans l'ordre d'affichage.
    /// Le premier est actif à l'ouverture : c'est ce que faisait Entrée.
    pub fn confirm_buttons(&self) -> Vec<(Key, &'static str)> {
        match self.confirm {
            Some(Confirm::Quit) if self.dirty() && !self.autosave() => {
                vec![
                    (Key::Char('s'), t!("button-save-and-quit")),
                    (Key::Char('q'), t!("button-quit-without-saving")),
                    (Key::Esc, t!("button-cancel")),
                ]
            }
            Some(Confirm::Quit) => vec![(Key::Char('q'), t!("button-quit")), (Key::Esc, t!("button-cancel"))],
            // Premier bouton (Entrée) : le choix qui garde le plus (apps et raccourcis).
            Some(Confirm::Reset) => vec![
                (Key::Char('s'), t!("button-reset-settings")),
                (Key::Char('a'), t!("button-reset-everything")),
                (Key::Esc, t!("button-cancel")),
            ],
            // « o » pour « oui » en français ; y reste accepté dans toutes les langues.
            Some(_) => vec![(Key::Char(yes_key()), t!("button-yes")), (Key::Char('n'), t!("button-no"))],
            None => Vec::new(),
        }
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
            && !self.editing()
            && self.last_edit.is_none_or(|t| now.saturating_duration_since(t) >= AUTOSAVE_DELAY)
    }

    /// Une saisie est en cours (assistant, formulaire, question, valeur en réglage) :
    /// l'enregistrement automatique attend qu'elle soit terminée.
    pub fn editing(&self) -> bool {
        self.wizard.is_some() || self.app_form.is_some() || self.confirm.is_some() || self.setting_edit
    }

    /// Ferme tout ce qui est en cours (assistant, formulaire, question, valeur en réglage
    /// — rétablie —, aide, détails), comme si l'on avait appuyé sur Échap partout.
    fn cancel_everything(&mut self) {
        self.wizard = None;
        self.wizard_preset = None;
        self.app_form = None;
        self.confirm = None;
        self.help = false;
        if self.setting_edit {
            if let Some(before) = self.setting_before.take() {
                self.config = before;
            }
            self.setting_edit = false;
        }
    }

    /// Un bouton de manette est attendu (assistant) : le service doit ignorer les appuis,
    /// sinon un bouton qui a déjà un raccourci le déclencherait pendant le choix.
    pub fn capturing(&self) -> bool {
        matches!(self.wizard, Some(Wizard::Button | Wizard::Hold { .. } | Wizard::Emergency { .. }))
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
        // Ctrl+C dans la console pendant une commande qui peut s'arrêter : l'arrête (habitude du terminal).
        if key == Key::Interrupt && self.tab == Tab::Console && self.console.job.as_ref().is_some_and(|j| j.cancellable) {
            self.console_escape();
            return Effect::None;
        }
        // q (raccourci global) et Ctrl+C quittent partout, sauf dans un champ de saisie pour q.
        if key == Key::Interrupt || (matches!(key, Key::Char('q' | 'Q')) && !self.typing()) {
            self.notice = None;
            return self.request_quit();
        }
        // Une erreur ou un avertissement reste jusqu'à la prochaine touche, qui agit quand même ;
        // Échap, lui, ne fait que la fermer.
        if self.notice.as_ref().is_some_and(Notice::sticky) {
            self.notice = None;
            if key == Key::Esc && !self.help && self.confirm.is_none() && self.wizard.is_none() && self.app_form.is_none() {
                return Effect::None;
            }
        }
        // Aide ouverte : Échap (ou n'importe quelle autre touche) la ferme.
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
                Key::Right | Key::Char('+') | Key::Char(' ') => self.adjust_setting(1),
                Key::Enter => {
                    self.setting_edit = false;
                    self.setting_before = None;
                }
                // Échap annule : la valeur d'avant revient.
                Key::Esc => {
                    if let Some(before) = self.setting_before.take() {
                        self.config = before;
                    }
                    self.setting_edit = false;
                }
                _ => {}
            }
            return Effect::None;
        }
        if self.tab == Tab::Console && self.console.focused && self.wizard.is_none() && self.app_form.is_none() {
            return self.console_key(key);
        }
        match key {
            // Échap ferme ce qui est ouvert ; sinon (les onglets sont tous au même niveau),
            // il demande s'il faut quitter. Il ne quitte jamais seul.
            Key::Esc => {
                self.confirm = Some(Confirm::Quit);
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
            // 5 : l'onglet, comme les autres chiffres ; « : » : la console, prête à taper.
            Key::Char('5') => self.tab = Tab::Console,
            Key::Char(':') => self.open_console(),
            Key::Char('s') if self.dirty() => return Effect::Save,
            Key::Char('s') => self.notify(Level::Info, t!("notice-nothing-to-save")),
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
                Key::Home => self.shortcut_sel = 0,
                Key::End => self.shortcut_sel = self.config.shortcuts.len().saturating_sub(1),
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
                Key::Char('t') if self.shortcut_sel < self.config.shortcuts.len() => {
                    let action = self.config.shortcuts[self.shortcut_sel].action;
                    self.test_action(&action);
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
            // Console sans focus : comme les autres onglets ; Entrée (ou « : », « i ») donne le
            // focus à la ligne de commande.
            Tab::Console => match key {
                Key::Enter | Key::Char('i') => {
                    self.console.focused = true;
                    // Commande déjà choisie avec ↑/↓ (ou la molette) : elle reste choisie.
                    if !self.console.moved {
                        self.console.refresh();
                    }
                }
                // ↑/↓ choisissent dans la liste, comme dans les autres onglets ; PgUp/PgDn et la
                // molette sur les résultats les font défiler.
                Key::Up => self.console.select(false),
                Key::PageUp => self.console.scroll_by(10),
                Key::Down => self.console.select(true),
                Key::PageDown => self.console.scroll_by(-10),
                _ => {}
            },
            Tab::Settings => match key {
                // Outils de About : leur ligne de commande, exécutée dans la console.
                Key::Char(c) if self.current_setting() == Setting::About && about_tools().iter().any(|t| t.key == c) => {
                    let line = about_tools().into_iter().find(|t| t.key == c).map(|t| t.line).unwrap_or_default();
                    return self.console_run(&line);
                }
                Key::Up => {
                    self.setting_sel = self.setting_sel.saturating_sub(1);
                }
                Key::Down => {
                    self.setting_sel = (self.setting_sel + 1).min(self.settings().len() - 1);
                }
                Key::Home => {
                    self.setting_sel = 0;
                }
                Key::End => {
                    self.setting_sel = self.settings().len() - 1;
                }
                Key::Enter if self.current_setting().kind() != settings::Kind::Info => {
                    self.setting_before = Some(self.config.clone());
                    self.setting_edit = true;
                }
                // Espace : choix suivant (réglages à choix seulement).
                Key::Char(' ') if matches!(self.current_setting().kind(), settings::Kind::Choices(_)) => self.adjust_setting(1),
                Key::Char('-') => self.adjust_setting(-1),
                Key::Char('+') => self.adjust_setting(1),
                Key::Char('R') => self.confirm = Some(Confirm::Reset),
                _ => {}
            },
        }
        Effect::None
    }

    fn expect(&mut self, expect: Expect, pending: &str, success: &str) {
        self.notify(Level::Pending, pending);
        self.service_check = Some(ServiceCheck::new(expect, success, Instant::now()));
    }

    fn file_modified(&self) -> Option<SystemTime> {
        std::fs::metadata(&self.config_path).and_then(|m| m.modified()).ok()
    }

    /// Le fichier de réglages a-t-il été changé ailleurs (autre fenêtre cds, `cds config …`) ?
    /// Sans changement en cours ici, il est relu ; sinon, un avertissement dit ce qui se passera.
    pub fn check_settings_file(&mut self) {
        let now = self.file_modified();
        if now == self.file_stamp || now.is_none() {
            return;
        }
        self.file_stamp = now;
        if self.dirty() || self.editing() {
            self.notify(Level::Warning, t!("notice-file-changed-unsaved"));
            return;
        }
        match config::load(&self.config_path) {
            Ok(l) if l.config != self.saved => {
                self.saved = l.config.clone();
                self.config = l.config;
                self.shortcut_sel = self.shortcut_sel.min(self.config.shortcuts.len().saturating_sub(1));
                self.app_sel = self.app_sel.min(self.config.apps.len().saturating_sub(1));
                self.notify(Level::Info, t!("notice-file-reloaded"));
            }
            Ok(_) => {}
            Err(e) => self.notify(Level::Warning, t!("notice-file-changed-error", error = e)),
        }
    }

    /// Enregistre puis applique ; vrai si l'enregistrement a réussi.
    fn save(&mut self, service: &dyn Service) -> bool {
        if let Err(e) = config::save(&self.config, &self.config_path) {
            self.notify(Level::Error, t!("notice-not-saved", error = e));
            return false;
        }
        self.file_stamp = self.file_modified();
        // Les réglages de l'interface ne concernent que cette fenêtre : pas besoin de redémarrer le service.
        let s = &self.saved;
        let only_interface =
            Config { look: s.look, colors: s.colors, language: s.language, mouse: s.mouse, autosave: s.autosave, ..self.config.clone() }
                == self.saved;
        self.saved = self.config.clone();
        self.service_check = None;
        if only_interface {
            self.notify(Level::Success, t!("notice-saved"));
            return true;
        }
        match self.service.clone() {
            ServiceState::NotInstalled => self.notify(Level::Warning, t!("notice-saved-not-installed")),
            ServiceState::Stopped => self.notify(Level::Warning, t!("notice-saved-stopped")),
            _ => match service.restart() {
                Ok(()) => self.expect(Expect::Running, t!("notice-saved-restarting"), t!("notice-saved-applied")),
                Err(e) => self.notify(Level::Error, t!("notice-saved-restart-failed", error = e)),
            },
        }
        true
    }

    /// Applique un effet. Le résultat n'est annoncé qu'une fois constaté (voir `on_service_state`).
    pub fn perform(&mut self, effect: Effect, service: &dyn Service) {
        match effect {
            Effect::None | Effect::RunInTerminal => {}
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
                        Ok(()) => self.expect(Expect::Stopped, t!("notice-stopping"), &with_command(t!("notice-stopped"), "stop")),
                        Err(e) => self.notify(Level::Error, t!("notice-stop-failed", error = e)),
                    }
                } else {
                    match service.start() {
                        Ok(()) => self.expect(Expect::Running, t!("notice-starting"), &with_command(t!("notice-started"), "start")),
                        Err(e) => self.notify(Level::Error, t!("notice-start-failed", error = e)),
                    }
                }
            }
            Effect::Restart => match service.restart() {
                Ok(()) => self.expect(Expect::Running, t!("notice-restarting"), &with_command(t!("notice-restarted"), "restart")),
                Err(e) => self.notify(Level::Error, t!("notice-restart-failed", error = e)),
            },
        }
    }

    /// Aide de l'onglet en cours : (touche, explication).
    /// Molette : dans la console, fait défiler la zone sous le pointeur (résultats, liste
    /// des commandes, détail) ; ailleurs comme ↑ / ↓.
    pub fn on_wheel(&mut self, up: bool, zone: Option<crate::widgets::Wheel>) -> Effect {
        use crate::widgets::Wheel;
        // Réglages : molette au-dessus du panneau de droite = valeur suivante / précédente.
        if self.tab == Tab::Settings && zone == Some(Wheel::SettingValue) && self.confirm.is_none() && self.wizard.is_none() {
            self.adjust_setting(if up { 1 } else { -1 });
            return Effect::None;
        }
        if self.tab == Tab::Console && self.confirm.is_none() && self.wizard.is_none() {
            let c = &mut self.console;
            match zone {
                Some(Wheel::List) => c.select(!up),
                Some(Wheel::Details) => c.scroll_details(if up { -2 } else { 2 }),
                _ => c.scroll_by(if up { 3 } else { -3 }),
            }
            return Effect::None;
        }
        self.on_key(if up { Key::Up } else { Key::Down })
    }

    /// Ouvre la console (Échap ramène à l'onglet d'avant).
    pub fn open_console(&mut self) {
        if self.tab != Tab::Console {
            self.prev_tab = self.tab;
            self.tab = Tab::Console;
        }
        if !self.console.focused {
            self.console.focused = true;
            self.console.refresh();
        }
    }

    /// Touche dans la console (aucune fenêtre ouverte).
    fn console_key(&mut self, key: Key) -> Effect {
        // Applications à jour pour l'autocomplétion (elles viennent des réglages en cours).
        self.console.dynamic = dynamic_for(&self.config);
        match key {
            Key::Enter => return self.console_enter(),
            Key::Tab => self.console.accept(),
            // → en fin de ligne : prend la suite grisée (comme Tab).
            Key::Right if self.console.ghost().is_some() => self.console.accept(),
            Key::Up => self.console.select(false),
            Key::Down => self.console.select(true),
            Key::PageUp => self.console.scroll_by(10),
            Key::PageDown => self.console.scroll_by(-10),
            Key::Char('?') => {
                let input = self.console.input.text.clone();
                self.console.print([crate::output::Line::new().push(crate::output::Tone::Command, format!("? {}", input.trim()))]);
                let lines = crate::console::help_for_input(&input);
                self.console.print(lines);
                self.console.scroll = 0;
            }
            Key::Esc => self.console_escape(),
            k => {
                if self.console.input.key(k) {
                    self.console.refresh();
                }
            }
        }
        Effect::None
    }

    /// Échap dans la console : arrête la commande en cours (si c'est sans risque), sinon
    /// efface la ligne, sinon rend le focus (Tab et les chiffres changent alors d'onglet).
    fn console_escape(&mut self) {
        if let Some(job) = &self.console.job {
            if !job.cancel() {
                self.console.print([crate::output::Line::warn(t!("console-cannot-stop"))]);
            }
        } else if !self.console.input.text.is_empty() {
            self.console.input = TextInput::new("");
            self.console.refresh();
        } else {
            self.console.focused = false;
        }
    }

    /// Entrée dans la ligne de commande (voir `Console::enter`).
    fn console_enter(&mut self) -> Effect {
        let submit = self.console.enter();
        self.handle_submit(submit)
    }

    fn console_submit(&mut self) -> Effect {
        let submit = self.console.submit();
        self.handle_submit(submit)
    }

    fn handle_submit(&mut self, submit: crate::console::Submit) -> Effect {
        use crate::console::Submit;
        match submit {
            Submit::Done => {}
            Submit::Run(cmd) => self.console_start(cmd),
            Submit::Confirm(cmd) => {
                self.pending = Some(cmd);
                self.confirm = Some(Confirm::Command);
            }
            Submit::Terminal(cmd) => {
                self.pending_terminal = Some(cmd);
                return Effect::RunInTerminal;
            }
        }
        Effect::None
    }

    /// Lance une commande dans la console (fil à part).
    pub fn console_start(&mut self, cmd: crate::cli::Cmd) {
        let factory = self.ctx_factory;
        self.console.start(cmd, self.lang(), Box::new(factory));
    }

    /// Tape une ligne dans la console et l'exécute, comme si l'utilisateur l'avait tapée
    /// (boutons des menus : même chemin, même résultat). Renvoie l'effet à appliquer.
    pub fn console_run(&mut self, line: &str) -> Effect {
        self.open_console();
        self.console.input = TextInput::new(line);
        self.console_submit()
    }

    /// Sortie de la commande en cours ; vrai s'il faut redessiner. Une commande finie a pu
    /// changer le fichier de réglages : il est relu tout de suite.
    pub fn poll_console(&mut self) -> bool {
        let (changed, finished) = self.console.poll();
        if let Some(ok) = finished {
            self.check_settings_file();
            if std::mem::take(&mut self.notify_job) {
                let last = self.console.output.last().map(|l| l.text()).unwrap_or_default();
                self.notify(if ok { Level::Success } else { Level::Warning }, last);
            }
        }
        changed
    }

    /// Exécute une action tout de suite (test d'un raccourci), par sa ligne de commande :
    /// elle reste dans la console, et son résultat s'affiche en notification.
    pub fn test_action(&mut self, action: &Action) {
        if self.console.job.is_some() {
            self.notify(Level::Warning, t!("console-busy"));
            return;
        }
        let line = action_line(&self.config, action);
        self.console.input = TextInput::new(line.as_str());
        if self.console_submit() == Effect::None && self.console.job.is_some() {
            self.notify_job = true;
            self.notify(Level::Pending, t!("notice-testing", command = line.as_str()));
        }
    }

    pub fn help_lines(&self) -> Vec<(&'static str, &'static str)> {
        let mut lines = match self.tab {
            Tab::Dashboard => vec![("t", t!("help-dashboard-t")), ("r", t!("help-dashboard-r")), ("", t!("help-dashboard-activity"))],
            Tab::Shortcuts => vec![
                ("a", t!("help-shortcuts-a")),
                ("e / Space", t!("help-shortcuts-e")),
                ("d", t!("help-shortcuts-d")),
                ("t", t!("help-shortcuts-t")),
                ("", t!("help-shortcuts-game")),
            ],
            Tab::Apps => vec![
                ("Enter", t!("help-apps-enter")),
                ("a", t!("help-apps-a")),
                ("x", t!("help-apps-x")),
                ("n", t!("help-apps-n")),
                ("f", t!("help-apps-f")),
                ("l", t!("help-apps-l")),
                ("e / Space", t!("help-apps-e")),
                ("d", t!("help-apps-d")),
            ],
            Tab::Console => vec![
                ("Enter : i", t!("help-console-focus")),
                ("↑/↓", t!("help-console-choose")),
                ("Tab →", t!("help-console-tab")),
                ("Enter", t!("help-console-enter")),
                ("?", t!("help-console-question")),
                ("PgUp/PgDn", t!("help-console-scroll")),
                ("Esc", t!("help-console-esc")),
                ("", t!("help-console-note")),
            ],
            Tab::Settings => vec![
                ("↑/↓", t!("help-settings-up-down")),
                ("Enter", t!("help-settings-enter")),
                ("+/-", t!("help-settings-plus-minus")),
                ("R", t!("help-settings-r")),
                ("c u i d l v", t!("help-settings-tools")),
            ],
        };
        lines.extend([
            ("s", t!("help-s")),
            ("←/→ Tab 1-5 :", t!("help-tabs")),
            ("Esc", t!("help-esc")),
            ("q  Ctrl+C", t!("help-q")),
            ("", t!("help-mouse")),
        ]);
        lines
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
    use config::Cycle;
    use std::cell::RefCell;

    /// Ouvre Settings et sélectionne un réglage (sans dépendre de l'ordre de la liste).
    fn select(a: &mut App, s: Setting) {
        a.on_key(Key::Char('4'));
        a.setting_sel = a.settings().iter().position(|x| *x == s).expect("setting listed on this system");
    }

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

    fn pad(a: &mut App, code: u16) {
        a.on_pad(Target::Key(code), true, "pad");
        a.on_pad(Target::Key(code), false, "pad");
    }

    #[test]
    fn controller_does_nothing_in_cds_unless_enabled() {
        let mut a = app("nav-off");
        pad(&mut a, 0x137);
        assert_eq!(a.tab, Tab::Dashboard, "RB ignored when the setting is off");
        assert_eq!(a.pause_wanted(), None, "nothing paused for the service");
    }

    #[test]
    fn controller_drives_cds_and_pauses_what_the_setting_says() {
        use platform::capture::Pause;
        let mut a = app("nav-on");
        a.config.controller_nav = config::ControllerNav::Buttons;
        pad(&mut a, 0x137);
        assert_eq!(a.tab, Tab::Shortcuts, "RB: next tab");
        pad(&mut a, 0x136);
        assert_eq!(a.tab, Tab::Dashboard, "LB: previous tab");
        assert_eq!(a.pause_wanted(), Some(Pause::Buttons(NAV_BUTTONS.to_vec())), "only its buttons");
        assert!(a.pause_wanted().unwrap().covers(&[0x220]) && !a.pause_wanted().unwrap().covers(&[0x13e]), "R3 shortcut keeps working");
        a.config.controller_nav = config::ControllerNav::All;
        assert_eq!(a.pause_wanted(), Some(Pause::All), "everything");

        a.on_focus(false);
        pad(&mut a, 0x137);
        assert_eq!(a.tab, Tab::Dashboard, "window in the background: the controller is the game's");
        assert_eq!(a.pause_wanted(), None, "and nothing is paused");
        a.on_focus(true);
        a.on_window_front(Some(false));
        assert_eq!(a.pause_wanted(), None, "desktop says another window is active (terminal without focus events)");
        a.on_focus(true);
        pad(&mut a, 0x137);
        assert_eq!(a.tab, Tab::Shortcuts, "back in front");
    }

    #[test]
    fn held_dpad_repeats_until_released() {
        let mut a = app("nav-repeat");
        a.config.controller_nav = config::ControllerNav::Buttons;
        select(&mut a, Setting::Language);
        let start = a.setting_sel;
        a.on_pad(Target::Key(0x221), true, "pad");
        assert_eq!(a.setting_sel, start + 1, "D-pad down moves once");
        let t0 = Instant::now();
        a.nav_tick(t0);
        assert_eq!(a.setting_sel, start + 1, "no repeat before the first delay");
        a.nav_tick(t0 + NAV_REPEAT_FIRST);
        assert_eq!(a.setting_sel, start + 2, "repeats after the delay");
        a.nav_tick(t0 + NAV_REPEAT_FIRST + NAV_REPEAT_EVERY);
        assert_eq!(a.setting_sel, start + 3, "then at the interval");
        a.on_pad(Target::Key(0x221), false, "pad");
        a.nav_tick(t0 + Duration::from_secs(5));
        assert_eq!(a.setting_sel, start + 3, "stops on release");
    }

    #[test]
    fn choosing_a_button_wins_over_navigation() {
        use platform::capture::Pause;
        let mut a = app("nav-capture");
        a.config.controller_nav = config::ControllerNav::Buttons;
        a.wizard = Some(Wizard::Button);
        assert_eq!(a.pause_wanted(), Some(Pause::All), "every shortcut paused while choosing");
        let tab = a.tab;
        a.on_pad(Target::Key(0x137), true, "pad");
        assert_eq!(a.tab, tab, "RB is the chosen button, not a tab change");
    }

    #[test]
    fn controller_in_the_console() {
        let mut a = console_app("nav-console");
        a.config.controller_nav = config::ControllerNav::Buttons;
        a.open_console();
        type_line(&mut a, "stat");
        pad(&mut a, 0x133);
        assert_eq!(a.console.input.text.trim_end(), "status", "X takes the suggestion");
        pad(&mut a, 0x137);
        assert!(!a.console.focused, "RB leaves the command line");
        assert_eq!(a.tab, Tab::Dashboard, "and goes to the next tab");
    }

    /// Contexte des commandes de la console dans les tests : dossier temporaire, faux service.
    fn test_ctx() -> Result<crate::commands::Ctx, String> {
        Ok(crate::commands::tests::ctx("console-app"))
    }

    /// Console prête : faux contexte, attend la fin de la commande lancée.
    fn console_app(name: &str) -> App {
        let mut a = app(name);
        a.ctx_factory = test_ctx;
        a
    }

    fn type_line(a: &mut App, line: &str) {
        for c in line.chars() {
            a.on_key(Key::Char(c));
        }
    }

    fn wait_job(a: &mut App) {
        for _ in 0..300 {
            a.poll_console();
            if a.console.job.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the command did not finish");
    }

    fn console_text(a: &App) -> String {
        a.console.output.iter().map(|l| l.text() + "\n").collect()
    }

    #[test]
    fn console_runs_commands_like_the_command_line() {
        let mut a = console_app("consolerun");
        a.on_key(Key::Char('3'));
        a.on_key(Key::Char(':'));
        assert_eq!(a.tab, Tab::Console, ": opens the console from any tab");
        type_line(&mut a, "cds config path");
        assert_eq!(a.on_key(Key::Enter), Effect::None);
        wait_job(&mut a);
        let text = console_text(&a);
        assert!(text.contains("› cds config path") && text.contains("cds-commands-console-app"), "{text}");
        // Même résultat que la commande lancée directement par l'exécuteur commun (la CLI).
        let mut direct = crate::output::BufOut::default();
        crate::commands::run(&crate::cli::Cmd::Config { command: crate::cli::ConfigCmd::Path }, &test_ctx().unwrap(), &mut direct).unwrap();
        assert!(text.ends_with(&direct.text()), "console and CLI print the same lines\n{text}\n{}", direct.text());
        // La commande revient en tête de liste (récentes) ; Entrée la relance.
        let first = a.console.entries.first().unwrap();
        assert_eq!((first.insert.as_str(), first.group), ("cds config path", crate::console::Group::Recent));
        // q et les chiffres s'écrivent dans la ligne : ils ne quittent ni ne changent d'onglet.
        type_line(&mut a, "q1");
        assert!(!a.quit && a.tab == Tab::Console && a.console.input.text == "q1");
        a.on_key(Key::Esc);
        assert!(a.console.input.text.is_empty() && a.console.focused, "Esc empties the line first");
        a.on_key(Key::Esc);
        assert!(!a.console.focused, "then gives the focus back");
        a.on_key(Key::Char('3'));
        assert_eq!(a.tab, Tab::Apps, "and the digits switch tabs again");
    }

    #[test]
    fn console_completion_help_and_confirmation() {
        let mut a = console_app("consolehelp");
        a.open_console();
        type_line(&mut a, "con");
        a.on_key(Key::Tab);
        assert_eq!(a.console.input.text, "config ");
        assert!(a.footer_keys().iter().any(|(k, _)| *k == "Tab"), "Tab shown while there are suggestions");
        a.on_key(Key::Char('?'));
        assert!(console_text(&a).contains("reset"), "? : help of the command being typed\n{}", console_text(&a));
        type_line(&mut a, "reset");
        a.on_key(Key::Enter);
        assert_eq!(a.confirm, Some(Confirm::Command), "destructive: asks first");
        assert!(a.confirm_question().contains("config reset"));
        a.on_key(Key::Char('n'));
        assert!(console_text(&a).contains("Not run") && a.console.job.is_none());
        type_line(&mut a, "config reset");
        a.on_key(Key::Enter);
        a.on_key(Key::Char('y'));
        wait_job(&mut a);
        assert!(console_text(&a).contains("Defaults written"), "{}", console_text(&a));
    }

    #[test]
    fn console_sends_the_update_install_to_the_terminal() {
        let mut a = console_app("consoleupdate");
        a.open_console();
        type_line(&mut a, "update --dev");
        assert_eq!(a.on_key(Key::Enter), Effect::RunInTerminal);
        assert_eq!(a.pending_terminal, Some(crate::cli::Cmd::Update { check: false, yes: false, dev: true }));
        type_line(&mut a, "completions bash");
        a.on_key(Key::Enter);
        assert!(console_text(&a).contains("terminal"), "terminal-only commands are explained");
    }

    #[test]
    fn about_tools_and_typed_commands_give_the_same_result() {
        let mut a = console_app("paritytool");
        select(&mut a, Setting::About);
        a.on_key(Key::Char('v'));
        assert_eq!(a.tab, Tab::Console, "the tool runs in the console");
        wait_job(&mut a);
        let by_button = console_text(&a);
        type_line(&mut a, "clear");
        a.on_key(Key::Enter);
        type_line(&mut a, "config show");
        a.on_key(Key::Enter);
        wait_job(&mut a);
        assert_eq!(console_text(&a), by_button, "button and typed command: same lines");
        assert!(by_button.starts_with("› config show\n") && by_button.contains("[gestures]"), "{by_button}");
        let tools = about_tools();
        assert!(
            tools.iter().all(|t| matches!(crate::console::parse(&t.line), crate::console::Parsed::Run(_))),
            "every tool is a real command"
        );
        let keys: Vec<char> = tools.iter().map(|t| t.key).collect();
        assert_eq!(keys, ['c', 'u', 'i', 'd', 'l', 'v']);
    }

    #[test]
    fn testing_a_shortcut_runs_its_command_line() {
        let mut a = console_app("paritytest");
        a.on_key(Key::Char('2'));
        assert!(a.footer_keys().contains(&("t", "test")));
        a.on_key(Key::Char('t'));
        assert_eq!(a.tab, Tab::Shortcuts, "the shortcut is tested where we are");
        assert_eq!(a.console.history.entries.last().map(String::as_str), Some("action next_workspace"));
        assert_eq!(
            crate::console::parse("action next_workspace"),
            crate::console::Parsed::Run(crate::cli::Cmd::Action { action: "next_workspace".into(), value: None })
        );
        wait_job(&mut a);
        // Pas de cds-daemon à côté du programme de test : l'erreur est annoncée, rien ne se fige.
        assert!(a.notice.as_ref().is_some_and(|n| !n.text.is_empty() && n.level == Level::Warning), "{:?}", a.notice);
        let mut cfg = Config::defaults();
        cfg.apps.push(config::AppSpec {
            name: "My App".into(),
            class: "x".into(),
            launch: None,
            if_focused: config::IfFocused::Back,
            enabled: true,
        });
        assert_eq!(action_line(&cfg, &Action::FocusApp(0)), "action focus_app \"My App\"");
        assert_eq!(action_line(&cfg, &Action::Workspace(3)), "action workspace 3");
        assert_eq!(action_line(&cfg, &Action::OpenCds), "action open_cds");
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
        assert!(a.confirm_question().contains("\"L3 ×2 (double click)\""), "{}", a.confirm_question());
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
        select(&mut a, Setting::DoubleClick);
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
        select(&mut a, Setting::Workspaces);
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
        select(&mut a, Setting::DoubleClick);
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
        assert_eq!(a.tab, Tab::Console, "the console is the fifth tab");
        assert!(!a.console.focused, "reached with the arrows: the command line has no focus");
        a.on_key(Key::Right);
        assert_eq!(a.tab, Tab::Dashboard, "so the arrows keep switching tabs");
        a.on_key(Key::Char('5'));
        a.on_key(Key::Char('2'));
        assert_eq!(a.tab, Tab::Shortcuts, "and the digits too");
        a.on_key(Key::Char('5'));
        a.on_key(Key::Enter);
        assert!(a.console.focused, "Enter gives the command line the focus");
        a.on_key(Key::Right);
        a.on_key(Key::Char('2'));
        assert_eq!(a.tab, Tab::Console, "while typing, keys go to the line");
        a.on_key(Key::Esc);
        a.on_key(Key::Esc);
        assert!(!a.console.focused);
        a.on_key(Key::Tab);
        assert_eq!(a.tab, Tab::Dashboard, "Esc gave the focus back: Tab switches tabs again");
    }

    #[test]
    fn help_opens_and_any_key_closes() {
        let mut a = app("help");
        a.on_key(Key::Char('?'));
        assert!(a.help);
        assert_eq!(a.footer_keys(), vec![("Esc", "close help")]);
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
        assert_eq!(a.status(), "Service started. (Console: start)");
        assert_eq!(a.service, ServiceState::Running);
        let e = a.on_key(Key::Char('t'));
        a.perform(e, &svc);
        a.on_service_state(svc.state(), Instant::now());
        assert_eq!(a.status(), "Service stopped. (Console: stop)");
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
        assert!(a.status().contains("and its shortcut"), "{}", a.status());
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
        for _ in 0..5 {
            a.on_key(Key::Down);
        }
        a.on_key(Key::Enter);
        assert_eq!(
            a.config.shortcuts.last().unwrap(),
            &Shortcut { gesture: GestureSpec::Single(R3), action: Action::BackToGame, enabled: true }
        );

        // Dernier choix : ouvrir cds (aucun raccourci ne le fait par défaut).
        assert!(!Config::defaults().shortcuts.iter().any(|s| s.action == Action::OpenCds), "no default shortcut opens cds");
        a.on_key(Key::Char('a'));
        a.on_press(A, "Xbox");
        a.on_key(Key::Down);
        a.on_key(Key::Enter); // single click A
        for _ in 0..9 {
            a.on_key(Key::Down);
        }
        a.on_key(Key::Enter);
        assert_eq!(a.config.shortcuts.last().unwrap().action, Action::OpenCds);
        assert_eq!(action_text(&a.config, &Action::OpenCds), "open Controller Desktop Switcher");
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
        assert!(a.status().contains("Can't enable") && a.status().contains("workspace 7"), "names the other shortcut: {}", a.status());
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
        assert_eq!(a.action_choices(), vec!["show an app…", "back to the game", "open Controller Desktop Switcher"]);
        a.on_key(Key::Enter); // show an app...
        a.on_key(Key::Enter); // Discord
        assert_eq!(a.config.shortcuts.last().unwrap().action, Action::FocusApp(0));
        assert!(a.unavailable_here(&Action::NextWorkspace));
        assert!(!a.unavailable_here(&Action::BackToGame));
        assert!(!a.unavailable_here(&Action::OpenCds), "opening cds works on Windows too");
    }

    #[test]
    fn names_from_window_classes() {
        assert_eq!(suggest_name("discord"), "Discord");
        assert_eq!(suggest_name("com.spotify.Client"), "Client");
        assert_eq!(suggest_name("Spotify"), "Spotify");
        assert_eq!(suggest_name(""), "App");
    }

    #[test]
    fn reset_settings_only_or_everything() {
        let mut a = with_discord("reset");
        a.on_key(Key::Char('4'));
        a.config.engine.double_click_window_ms = 450;
        a.config.mouse = false;
        let (apps, shortcuts) = (a.config.apps.clone(), a.config.shortcuts.clone());
        assert!(!apps.is_empty());
        a.on_key(Key::Char('R'));
        assert_eq!(a.confirm, Some(Confirm::Reset));
        assert_eq!(a.confirm_buttons(), vec![(Key::Char('s'), "Settings only"), (Key::Char('a'), "Everything"), (Key::Esc, "Cancel")]);
        assert_eq!(a.footer_keys(), vec![("←/→", "choose"), ("Enter", "confirm"), ("Esc", "cancel")]);
        a.on_key(Key::Esc);
        assert_eq!(a.config.engine.double_click_window_ms, 450, "Esc keeps everything");
        // Entrée = premier bouton = réglages seuls.
        a.on_key(Key::Char('R'));
        a.on_key(Key::Enter);
        let d = Config::platform_defaults();
        assert_eq!((a.config.engine.double_click_window_ms, a.config.mouse), (d.engine.double_click_window_ms, d.mouse));
        assert_eq!((&a.config.apps, &a.config.shortcuts), (&apps, &shortcuts), "apps and shortcuts kept");
        assert!(a.notice.as_ref().is_some_and(|n| n.text.contains("Settings are back")), "{:?}", a.notice);
        a.on_key(Key::Char('R'));
        a.on_key(Key::Char('a'));
        assert_eq!(a.config, Config::platform_defaults());
        assert!(a.dirty() || a.saved == Config::platform_defaults(), "written only with s");
    }

    #[test]
    fn emergency_settings_show_the_pair() {
        let mut a = app("emergencypair");
        a.config.emergency = (config::Target::Key(0x130), config::Target::Key(0x131));
        assert_eq!(a.setting_value(Setting::EmergencyButtons), "A + B", "a pair chosen on the controller shows as itself");
        a.config.emergency_enabled = false;
        assert!(
            a.add_shortcut(
                GestureSpec::Combo { hold: config::Target::Key(0x130), button: config::Target::Key(0x131) },
                Action::NextWorkspace
            )
            .is_ok(),
            "the combo is free when the emergency switch is off"
        );
    }

    #[test]
    fn other_emergency_buttons_are_pressed_on_the_controller() {
        let mut a = app("emergencypick");
        select(&mut a, Setting::EmergencyButtons);
        a.on_key(Key::Enter); // mode modification
        a.on_key(Key::Left); // de View + Menu vers « Autres boutons… »
        assert_eq!(a.wizard, Some(Wizard::Emergency { first: None }), "reachable with the keyboard, opens the choice");
        assert!(a.capturing(), "shortcuts paused while choosing");
        assert!(a.footer_keys().contains(&("Esc", "cancel")));
        a.on_press(Target::Key(0x130), "Xbox");
        assert_eq!(a.wizard, Some(Wizard::Emergency { first: Some(Target::Key(0x130)) }));
        a.on_press(Target::Key(0x130), "Xbox");
        assert!(a.wizard.is_some(), "the same button twice is refused");
        a.on_press(Target::Key(0x131), "Xbox");
        assert!(a.wizard.is_none());
        assert_eq!(a.config.emergency, (Target::Key(0x130), Target::Key(0x131)));
        assert_eq!(a.setting_value(Setting::EmergencyButtons), "A + B");
        assert!(a.notice.as_ref().is_some_and(|n| n.text.contains("A + B")));
        // Un clic sur « Autres boutons… » fait pareil ; Échap annule sans rien changer.
        a.pick_emergency_buttons();
        a.on_key(Key::Esc);
        assert!(a.wizard.is_none() && a.config.emergency == (Target::Key(0x130), Target::Key(0x131)));
    }

    #[test]
    fn new_settings_toggle() {
        let mut a = app("newsettings");
        select(&mut a, Setting::Updates);
        a.on_key(Key::Char('+'));
        assert_eq!(a.config.updates, config::UpdateMode::Ask);
        assert_eq!(a.setting_value(Setting::Updates), "Ask");
        a.on_key(Key::Char('+'));
        assert_eq!(a.config.updates, config::UpdateMode::Auto);
        a.on_key(Key::Char('-'));
        a.on_key(Key::Char('-'));
        assert_eq!(a.config.updates, config::UpdateMode::Off);
        // Linux : pas de réglage Windows dans la liste ; Windows : pas de réglage Linux.
        assert!(!a.settings().contains(&Setting::FocusAssist));
        a.windows_mode = true;
        assert!(a.settings().contains(&Setting::ControllerInput) && !a.settings().contains(&Setting::Workspaces));
    }

    #[test]
    fn details_are_always_shown_and_about_cannot_be_edited() {
        let mut a = app("details");
        select(&mut a, Setting::Updates);
        assert!(!a.footer_keys().iter().any(|(k, _)| *k == "i"), "no key needed for the details");
        select(&mut a, Setting::About);
        a.on_key(Key::Enter);
        assert!(!a.setting_edit, "About is information only");
        assert!(!a.footer_keys().iter().any(|(k, _)| *k == "Enter"));
    }

    #[test]
    fn autosave_waits_then_saves_and_applies() {
        let mut a = app("autosave");
        let svc = FakeService::default();
        *svc.running.borrow_mut() = true;
        a.service = ServiceState::Running;
        select(&mut a, Setting::DoubleClick);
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
        select(&mut a, Setting::DoubleClick);
        a.on_key(Key::Enter);
        a.on_key(Key::Right);
        assert!(a.setting_edit);
        assert!(!a.autosave_due(Instant::now() + ms(5000)), "value still being adjusted");
        a.on_key(Key::Enter);
        assert!(a.autosave_due(Instant::now() + ms(5000)));
        assert_eq!(a.on_key(Key::Char('q')), Effect::SaveAndQuit, "q quits at once, saving first");
        assert!(a.confirm.is_none(), "autosave: no save question");
        // Désactiver l'enregistrement automatique : ce choix est enregistré lui aussi.
        let mut b = app("autosave3");
        b.config.autosave = true;
        b.saved.autosave = true;
        b.config.autosave = false;
        assert!(b.autosave_due(Instant::now() + ms(5000)));
    }

    #[test]
    fn technical_codes_become_usual_names() {
        assert_eq!(friendly_codes("double click BTN_THUMBR (Xbox) → next workspace"), "double click R3 (Xbox) → next workspace");
        assert_eq!(friendly_codes("hold BTN_SELECT + BTN_THUMBL"), "hold View + L3");
        assert_eq!(friendly_codes("BTN_TRIGGER_HAPPY1 pressed"), "BTN_TRIGGER_HAPPY1 pressed", "no usual name: unchanged");
        assert_eq!(describe_gesture(GestureSpec::Double(Target::Key(0x13e))), "R3 ×2 (double click)");
    }

    fn with_discord(name: &str) -> App {
        let mut a = app(name);
        a.config.apps =
            vec![AppSpec { name: "Discord".into(), class: "discord".into(), launch: None, if_focused: IfFocused::Back, enabled: true }];
        a.config.shortcuts.push(Shortcut { gesture: GestureSpec::Double(Target::Key(0x13d)), action: Action::FocusApp(0), enabled: true });
        a
    }

    #[test]
    fn remove_an_apps_shortcut_but_keep_the_app() {
        let mut a = with_discord("removeshortcut");
        let others = a.config.shortcuts.len() - 1;
        a.on_key(Key::Char('3'));
        assert!(a.footer_keys().contains(&("x", "remove shortcut")));
        a.on_key(Key::Char('x'));
        assert_eq!(a.confirm, Some(Confirm::RemoveAppShortcuts(0)));
        assert!(a.confirm_question().contains("L3 ×2 (double click)") && a.confirm_question().contains("stays in your apps"));
        assert_eq!(a.confirm_buttons(), vec![(Key::Char('y'), "Yes"), (Key::Char('n'), "No")]);
        assert_eq!(a.footer_keys(), vec![("←/→", "choose"), ("Enter", "confirm"), ("Esc", "cancel")]);
        a.on_key(Key::Char('n'));
        assert_eq!(a.shortcuts_of_app(0).len(), 1, "Esc keeps it");
        a.on_key(Key::Char('x'));
        a.on_key(Key::Char('y'));
        assert!(a.shortcuts_of_app(0).is_empty());
        assert_eq!(a.config.apps.len(), 1, "the app stays");
        assert_eq!(a.config.shortcuts.len(), others, "other shortcuts untouched");
        assert!(!a.footer_keys().iter().any(|(k, _)| *k == "x"), "nothing left to remove");
    }

    #[test]
    fn confirmations_are_yes_or_no() {
        let mut a = with_discord("confirmkeys");
        a.on_key(Key::Char('3'));
        a.on_key(Key::Char('d'));
        assert_eq!(a.confirm_buttons(), vec![(Key::Char('y'), "Yes"), (Key::Char('n'), "No")]);
        assert_eq!(a.footer_keys(), vec![("←/→", "choose"), ("Enter", "confirm"), ("Esc", "cancel")]);
        a.on_key(Key::Char('n'));
        assert_eq!(a.config.apps.len(), 1, "n: nothing deleted");
        a.on_key(Key::Char('d'));
        a.on_key(Key::Esc);
        assert_eq!(a.config.apps.len(), 1, "Esc also cancels");
    }

    #[test]
    fn q_quits_at_once_from_anywhere_but_a_field() {
        // Écran principal, onglet secondaire, aide, fenêtre de confirmation, choix d'un bouton.
        type Setup = (&'static str, fn(&mut App));
        let setups: [Setup; 6] = [
            ("dashboard", |_| {}),
            ("settings tab", |a| a.tab = Tab::Settings),
            ("help", |a| a.help = true),
            ("delete question", |a| {
                a.tab = Tab::Shortcuts;
                a.on_key(Key::Char('d'));
            }),
            ("choosing a button", |a| {
                a.tab = Tab::Shortcuts;
                a.on_key(Key::Char('a'));
            }),
            ("value being changed", |a| {
                select(a, Setting::DoubleClick);
                a.on_key(Key::Enter);
                a.on_key(Key::Right);
            }),
        ];
        for (name, setup) in setups {
            let mut a = app(&format!("qnow{}", name.len()));
            setup(&mut a);
            assert_eq!(a.on_key(Key::Char('q')), Effect::None, "{name}");
            assert!(a.quit && a.confirm.is_none(), "{name}: q quits without a question");
            assert_eq!(a.config.shortcuts.len(), Config::defaults().shortcuts.len(), "{name}: nothing deleted");
        }
        let mut a = app("qupper");
        a.on_key(Key::Char('Q'));
        assert!(a.quit, "Shift+Q too");
    }

    #[test]
    fn escape_on_the_dashboard_asks_and_q_confirms() {
        let mut a = app("escquit");
        a.on_key(Key::Esc);
        assert!(!a.quit, "Esc never quits by itself");
        assert_eq!(a.confirm_question(), "Close the cds window?");
        assert_eq!(a.confirm_buttons(), vec![(Key::Char('q'), "Quit"), (Key::Esc, "Cancel")]);
        assert_eq!(a.global_keys()[2], ("q", "quit", true));
        a.on_key(Key::Esc);
        assert!(a.confirm.is_none() && !a.quit, "Esc: back to the application");
        a.on_key(Key::Esc);
        a.on_key(Key::Char('q'));
        assert!(a.quit, "q in the question quits");
        let mut b = app("escenter");
        b.on_key(Key::Esc);
        b.on_key(Key::Enter);
        assert!(b.quit, "Enter also confirms");
    }

    #[test]
    fn unsaved_changes_are_the_only_question_q_asks() {
        let mut b = app("quitdirty");
        b.config.cycle = Cycle::All;
        b.on_key(Key::Char('q'));
        assert!(!b.quit && b.confirm == Some(Confirm::Quit));
        assert_eq!(
            b.confirm_buttons(),
            vec![(Key::Char('s'), "Save and quit"), (Key::Char('q'), "Quit without saving"), (Key::Esc, "Cancel")]
        );
        assert_eq!(b.on_key(Key::Char('s')), Effect::SaveAndQuit);
        let mut c = app("quitdirty2");
        c.config.cycle = Cycle::All;
        c.on_key(Key::Char('q'));
        c.on_key(Key::Char('q'));
        assert!(c.quit && c.dirty(), "q q: quit without saving");
        let mut d = app("quitdirty3");
        d.config.cycle = Cycle::All;
        d.on_key(Key::Char('q'));
        assert_eq!(d.on_key(Key::Enter), Effect::SaveAndQuit, "Enter is the safe choice: nothing lost");
        let mut e = app("quitdirty4");
        e.config.cycle = Cycle::All;
        e.on_key(Key::Char('q'));
        e.on_key(Key::Esc);
        assert!(!e.quit && e.confirm.is_none() && e.dirty(), "Esc: stay, changes kept");
        // Un changement pas encore validé (Entrée) est annulé, il ne compte pas.
        let mut f = app("quitedit");
        select(&mut f, Setting::DoubleClick);
        f.on_key(Key::Enter);
        f.on_key(Key::Right);
        f.on_key(Key::Char('q'));
        assert!(f.quit && !f.dirty());
    }

    #[test]
    fn global_keys_follow_what_has_the_keyboard() {
        let mut a = with_discord("globals");
        assert_eq!(a.global_keys(), [("Tab", "tabs", true), ("?", "help", true), ("q", "quit", true)]);
        assert!(!a.footer_keys().iter().any(|(k, _)| ["Tab", "?", "q", "←/→"].contains(k)), "no global key repeated on the left");
        a.on_key(Key::Char('3'));
        a.on_key(Key::Char('d'));
        assert_eq!(a.global_keys(), [("Tab", "tabs", false), ("?", "help", false), ("q", "quit", true)], "dialog");
        a.on_key(Key::Char('?'));
        assert!(!a.help, "? does nothing in a dialog");
        a.on_key(Key::Tab);
        assert_eq!(a.tab, Tab::Apps, "Tab does not switch behind a dialog");
        a.on_key(Key::Esc);
        a.on_key(Key::Char('n'));
        assert!(a.typing());
        assert_eq!(a.global_keys(), [("Tab", "tabs", false), ("?", "help", false), ("q", "quit", false)], "typing");
        a.on_key(Key::Char('?'));
        a.on_key(Key::Char('Q'));
        assert!(!a.quit && !a.help);
        match &a.app_form {
            Some(AppForm::Edit { input, .. }) => assert!(input.text.ends_with("?Q"), "typed: {}", input.text),
            other => panic!("{other:?}"),
        }
    }

    fn with_three(name: &str) -> App {
        let mut a = with_discord(name);
        // Même bouton, trois gestes différents : B, B ×2, View + B.
        let b = Target::Key(0x131);
        for gesture in [GestureSpec::Single(b), GestureSpec::Combo { hold: Target::Key(0x13a), button: b }] {
            a.config.shortcuts.push(Shortcut { gesture, action: Action::FocusApp(0), enabled: true });
        }
        a.saved = a.config.clone();
        a.tab = Tab::Apps;
        a
    }

    #[test]
    fn remove_one_several_or_all_shortcuts_of_an_app() {
        // Un seul, celui qui est surligné (rien de coché).
        let mut a = with_three("removeone");
        assert!(a.footer_keys().contains(&("x", "remove shortcuts")));
        a.on_key(Key::Char('x'));
        assert!(matches!(a.app_form, Some(AppForm::Remove { .. })), "several: choose which");
        assert!(a.footer_keys().contains(&("Enter", "remove this one")));
        a.on_key(Key::Down);
        a.on_key(Key::Enter);
        let left: Vec<String> = a.shortcuts_of_app(0).into_iter().map(gesture_notation).collect();
        assert_eq!(left, vec!["L3 ×2".to_string(), "View + B".to_string()]);
        assert!(a.notice.as_ref().unwrap().text.contains("has 2 left"));
        assert_eq!(a.config.shortcuts.len(), Config::defaults().shortcuts.len() + 2, "other shortcuts untouched");

        // Plusieurs : Espace coche (et descend), Entrée retire les cochés.
        let mut a = with_three("removesome");
        a.on_key(Key::Char('x'));
        a.on_key(Key::Char(' '));
        a.on_key(Key::Down);
        a.on_key(Key::Char(' '));
        assert!(a.footer_keys().contains(&("Enter", "remove selected")));
        a.on_key(Key::Enter);
        assert_eq!(a.shortcuts_of_app(0).into_iter().map(gesture_notation).collect::<Vec<_>>(), vec!["B".to_string()]);

        // Tous : a coche tout (et décoche tout).
        let mut a = with_three("removeall");
        a.on_key(Key::Char('x'));
        a.on_key(Key::Char('a'));
        assert!(a.footer_keys().contains(&("a", "select none")));
        a.on_key(Key::Enter);
        assert!(a.shortcuts_of_app(0).is_empty() && a.config.apps.len() == 1, "all gone, the app stays");
        assert!(a.notice.as_ref().unwrap().text.contains("none now"));

        // Échap : rien ne change.
        let mut a = with_three("removecancel");
        a.on_key(Key::Char('x'));
        a.on_key(Key::Char('a'));
        a.on_key(Key::Esc);
        assert_eq!(a.shortcuts_of_app(0).len(), 3);
        assert!(!a.dirty());
    }

    #[test]
    fn the_same_button_with_different_gestures_reads_differently() {
        let b = Target::Key(0x131);
        let notations: Vec<String> =
            [GestureSpec::Single(b), GestureSpec::Double(b), GestureSpec::Combo { hold: Target::Key(0x13a), button: b }]
                .map(gesture_notation)
                .to_vec();
        assert_eq!(notations, ["B", "B ×2", "View + B"]);
        assert_eq!(gesture_meaning(GestureSpec::Combo { hold: Target::Key(0x13a), button: b }), "combo (hold View)");
    }

    #[test]
    fn a_shortcut_shows_only_its_own_conflicts_in_words() {
        let mut a = with_three("conflicts");
        a.config.shortcuts.push(Shortcut { gesture: GestureSpec::Double(Target::Key(0x131)), action: Action::FocusApp(0), enabled: true });
        let index = |g: &str| a.config.shortcuts.iter().position(|s| gesture_notation(s.gesture) == g).unwrap();
        assert!(a.conflicts_of(index("R3 ×2")).is_empty(), "R3 has nothing to do with B");
        let single = a.conflicts_of(index("B"));
        assert_eq!(single.len(), 1);
        assert!(single[0].contains("\"B ×2 → show Discord\"") && !single[0].contains('#'), "{single:?}");
        assert!(a.conflicts_of(index("B ×2"))[0].contains("\"B → show Discord\" waits"));
    }

    #[test]
    fn a_failed_pause_is_announced() {
        let mut a = app("capturefail");
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('a'));
        a.capture_failed("cannot write /run/x");
        let n = a.notice.as_ref().unwrap();
        assert_eq!(n.level, Level::Warning);
        assert!(n.text.contains("could not be paused") && n.text.contains("/run/x"));
        assert!(a.capturing(), "the choice goes on: the user decides");
    }

    #[test]
    fn text_input_edits_anywhere_and_accepts_pastes() {
        let mut i = TextInput::new("discrd");
        assert_eq!(i.cursor, 6);
        for k in [Key::Left, Key::Left] {
            i.key(k);
        }
        i.key(Key::Char('o'));
        assert_eq!((i.text.as_str(), i.cursor), ("discord", 5));
        i.key(Key::Home);
        i.key(Key::Delete);
        assert_eq!(i.text, "iscord");
        i.key(Key::End);
        i.key(Key::Backspace);
        assert_eq!(i.text, "iscor");
        assert!(!i.key(Key::Enter), "Enter is not for the field");
        let mut p = TextInput::new("");
        p.insert("flatpak run\ncom.discordapp.Discord\t");
        assert_eq!(p.text, "flatpak run com.discordapp.Discord ", "newlines and tabs become spaces");
        p.insert(&"x".repeat(500));
        assert_eq!(p.text.chars().count(), TextInput::MAX, "bounded");
        let mut e = TextInput::new("é");
        e.key(Key::Left);
        e.key(Key::Char('à'));
        assert_eq!(e.text, "àé", "multi-byte characters");
    }

    #[test]
    fn paste_goes_into_the_field_only() {
        let mut a = with_discord("paste");
        a.on_paste("ignored");
        assert_eq!(a.config.apps[0].name, "Discord");
        a.on_key(Key::Char('3'));
        a.on_key(Key::Char('l'));
        a.on_paste("/opt/discord/Discord --start-minimized");
        a.on_key(Key::Enter);
        assert_eq!(a.config.apps[0].launch.as_deref(), Some("/opt/discord/Discord --start-minimized"));
    }

    #[test]
    fn dialog_buttons_follow_arrows_and_enter() {
        let mut a = with_discord("buttons");
        a.on_key(Key::Char('3'));
        a.on_key(Key::Char('d'));
        assert_eq!(a.button_focus, 0, "Yes is active: Enter does what it always did");
        a.on_key(Key::Right);
        assert_eq!(a.button_focus, 1);
        a.on_key(Key::Right);
        assert_eq!(a.button_focus, 1, "stays on the last one");
        a.on_key(Key::Enter);
        assert!(a.confirm.is_none() && a.config.apps.len() == 1, "Enter on No keeps the app");
        a.on_key(Key::Char('d'));
        assert_eq!(a.button_focus, 0, "a new question starts on its first button");
        a.on_key(Key::Enter);
        assert!(a.config.apps.is_empty(), "Enter on Yes deletes");
        // Quitter : → puis Entrée = Cancel.
        let mut q = app("buttonsquit");
        q.on_key(Key::Esc);
        q.on_key(Key::Right);
        q.on_key(Key::Enter);
        assert!(q.confirm.is_none() && !q.quit);
        q.on_key(Key::Esc);
        q.on_key(Key::Enter);
        assert!(q.quit, "Quit is the first button");
    }

    #[test]
    fn apps_commands_say_what_they_change() {
        let a = with_three("verbs");
        let keys = a.footer_keys();
        assert!(keys.contains(&("l", "change if closed")) && keys.contains(&("f", "change pressed again")), "{keys:?}");
        assert!(!keys.iter().any(|(k, _)| *k == "Esc"), "no Esc back hint");
    }

    #[test]
    fn escape_goes_back_one_step_at_a_time() {
        let mut a = app("escape");
        select(&mut a, Setting::Updates);
        a.on_key(Key::Char('?'));
        a.on_key(Key::Esc);
        assert!(!a.help && a.tab == Tab::Settings, "1. the help closes");
        a.on_key(Key::Esc);
        assert_eq!(a.confirm, Some(Confirm::Quit), "2. nothing open: quit? (tabs are all at the same level)");
        assert_eq!(a.tab, Tab::Settings, "Esc does not jump to another tab");
        a.on_key(Key::Esc);
        assert!(a.confirm.is_none() && !a.quit);
        // Une erreur affichée : Échap la ferme seulement.
        a.notify(Level::Error, "boom");
        a.on_key(Key::Esc);
        assert!(a.notice.is_none() && a.confirm.is_none(), "Esc only dismisses the error");
    }

    #[test]
    fn typing_q_or_escape_in_a_field_never_quits() {
        let mut a = with_discord("typingquit");
        a.on_key(Key::Char('3'));
        a.on_key(Key::Char('n'));
        a.on_key(Key::Char('q'));
        assert!(a.confirm.is_none() && !a.quit, "q is typed into the name");
        a.on_key(Key::Esc);
        assert!(a.app_form.is_none() && a.confirm.is_none() && a.tab == Tab::Apps, "Esc only closes the field");
    }

    #[test]
    fn ctrl_c_quits_like_q_even_in_a_field() {
        let mut a = with_discord("ctrlc");
        a.saved = a.config.clone();
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('a'));
        assert!(a.capturing());
        a.on_key(Key::Interrupt);
        assert!(a.quit && a.wizard.is_none() && !a.capturing());
        let mut b = with_discord("ctrlcfield");
        b.saved = b.config.clone();
        b.on_key(Key::Char('3'));
        b.on_key(Key::Char('n'));
        b.on_key(Key::Interrupt);
        assert!(b.quit, "Ctrl+C is never text");
    }

    #[test]
    fn escape_restores_a_value_being_changed() {
        let mut a = app("revert");
        select(&mut a, Setting::DoubleClick);
        a.on_key(Key::Enter);
        a.on_key(Key::Right);
        a.on_key(Key::Right);
        assert_eq!(a.config.engine.double_click_window_ms, 350);
        a.on_key(Key::Esc);
        assert_eq!(a.config.engine.double_click_window_ms, 300, "Esc cancels the change");
        assert!(!a.setting_edit && !a.dirty());
        a.on_key(Key::Enter);
        a.on_key(Key::Right);
        a.on_key(Key::Enter);
        assert_eq!(a.config.engine.double_click_window_ms, 325, "Enter keeps it");
    }

    #[test]
    fn space_home_and_end() {
        let mut a = app("spacehome");
        select(&mut a, Setting::Autosave);
        a.on_key(Key::Char(' '));
        assert!(a.config.autosave, "Space changes a choice");
        a.on_key(Key::End);
        assert_eq!(a.current_setting(), Setting::About);
        a.on_key(Key::Home);
        assert_eq!(a.setting_sel, 0);
        let before = a.config.clone();
        select(&mut a, Setting::DoubleClick);
        a.on_key(Key::Char(' '));
        assert_eq!(a.config, before, "Space does not change a number by surprise");
    }

    #[test]
    fn settings_changed_elsewhere_are_reloaded_or_announced() {
        let mut a = app("external");
        config::save(&a.config, &a.config_path).unwrap();
        a.file_stamp = None;
        // Autre fenêtre / cds config : le fichier change.
        let mut other = a.config.clone();
        other.autosave = true;
        config::save(&other, &a.config_path).unwrap();
        a.check_settings_file();
        assert!(a.config.autosave && !a.dirty(), "nothing pending here: reloaded");
        assert!(a.notice.as_ref().unwrap().text.contains("reloaded"));
        // Changement en cours ici : on prévient au lieu d'écraser.
        a.config.cycle = Cycle::All;
        other.autosave = false;
        std::thread::sleep(std::time::Duration::from_millis(20));
        config::save(&other, &a.config_path).unwrap();
        a.file_stamp = None;
        a.check_settings_file();
        assert_eq!(a.config.cycle, Cycle::All, "pending change kept");
        assert!(a.notice.as_ref().unwrap().text.contains("replaces those changes"));
        let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
    }

    #[test]
    fn autosave_says_editing_until_the_value_is_done() {
        let mut a = app("editingbadge");
        a.config.autosave = true;
        a.saved.autosave = true;
        select(&mut a, Setting::DoubleClick);
        a.on_key(Key::Enter);
        a.on_key(Key::Right);
        assert!(a.editing() && a.dirty());
        a.on_key(Key::Enter);
        assert!(!a.editing());
    }
}
