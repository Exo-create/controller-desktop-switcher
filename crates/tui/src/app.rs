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
    /// Console intégrée : les commandes de cds, tapées.
    Console,
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Dashboard, Tab::Shortcuts, Tab::Apps, Tab::Console, Tab::Settings];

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
            // 4 : l'onglet, comme les autres chiffres ; « : » : la console, prête à taper.
            Key::Char('4') => self.tab = Tab::Console,
            Key::Char('5') => self.tab = Tab::Settings,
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
                let last = self.console.output.last().map(super::output::Line::text).unwrap_or_default();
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
mod tests;
