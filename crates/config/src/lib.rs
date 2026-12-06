//! Configuration de Controller Desktop Switcher.
//!
//! Le fichier est facultatif : sans lui, les valeurs intégrées (DEFAULT_TOML)
//! s'appliquent. Toute erreur est signalée avec le numéro du raccourci
//! concerné ; une configuration invalide n'est jamais appliquée.

use std::fmt;
use std::path::{Path, PathBuf};

use gestures::evdev::{axis_button, key_button, EvdevAdapter};
use gestures::{Binding, BindingId, ButtonId, Engine, EngineConfig, Gesture};
use input::codes::{abs_name, key_name, parse_abs_code, parse_key_code};
use serde::Deserialize;

/// Valeurs intégrées, utilisées quand aucun fichier n'existe. Aussi écrites par `cds-daemon init-config`.
pub const DEFAULT_TOML: &str = r#"# Controller Desktop Switcher configuration.
#
# This file is optional: without it, the same built-in defaults are used.
# After editing: systemctl --user restart cds-daemon

[gestures]
double_click_ms = 300          # 150 to 600
max_press_ms = 250             # longer presses are holds, never clicks
cooldown_ms = 800              # minimum pause between two actions
debounce_ms = 8
max_actions_per_minute = 20    # protection against trigger loops

[emergency]
# Hold both buttons to turn all shortcuts off or back on.
enabled = true
buttons = ["BTN_SELECT", "BTN_START"]   # View + Menu
hold_ms = 3000
notify = true                  # desktop notification when shortcuts turn off or back on

[workspaces]
cycle = "monitor"              # "monitor": stay on the current screen; "all": every screen

[controllers]
ignore_virtual = true          # ignore virtual pads created by Steam Input & co
only = []                      # restrict to some controllers ("vid:pid", see cds-probe list); empty = all

[interface]
look = "auto"                  # cds look: "auto", "rounded" (needs a Nerd Font), "square" or "ascii"
colors = "auto"                # cds colors: "auto" (follows a light or dark background), "dark", "light" or "none"
terminal_theme = false         # cds: true = use the 16 colors of your terminal theme instead of the cds palette
language = "auto"              # cds language: "auto" (system language), "en" or "fr"
mouse = true                   # cds: clicks and wheel (false keeps the terminal's own text selection)
controller_nav = "off"         # cds with the controller while its window is in front: "off", "buttons" (its buttons pause their shortcuts) or "all" (every shortcut paused)
autosave = false               # cds: save and apply changes by itself, 1 s after the last one

[windows]
# When Windows refuses to bring an app to the front (focus lock), allow a workaround
# (AttachThreadInput) that briefly attaches to the foreground window's input queue.
# Off by default because it works around a Windows protection. Ignored on Linux.
focus_assist = false
# How controllers are read: "xinput" (Xbox and XInput controllers, default) or
# "rawinput" (HID: PlayStation and other non-XInput controllers). Ignored on Linux.
input = "xinput"

[updates]
# "off": never look. "ask": every time cds opens, look (git) and ask before installing.
# "auto": Windows, at sign-in, in the background at low priority, silently;
#         Linux, when cds opens, without asking (pacman still asks your password).
mode = "off"
# "stable": install only published releases (tags vX.Y.Z). "dev": every new commit on main.
channel = "stable"

# Applications that a shortcut can show (easier to add from the cds interface, Apps tab).
# class: the window class (see "hyprctl clients"); a trailing * matches any class starting with it.
# launch: command used when the application is not running (optional).
# if_focused: "back" (pressing again returns to the previous window) or "stay".
# [[apps]]
# name = "Discord"
# class = "discord"
# launch = "discord"
# if_focused = "back"

# Shortcuts.
# gesture: "single_click", "double_click" or "combo" (with "hold").
# action: "next_workspace", "previous_workspace", "last_workspace", "workspace" (with "number"),
#         "focus_app" (with "app" = an application name above) or "back_to_game".
# Button codes: run "cds-probe identify". The game ALSO receives every button press.

[[shortcuts]]
gesture = "double_click"
button = "BTN_THUMBR"          # R3
action = "next_workspace"

[[shortcuts]]
gesture = "double_click"
button = "BTN_THUMBL"          # L3
action = "previous_workspace"

[[shortcuts]]
gesture = "single_click"
button = "KEY_RECORD"          # Share (Xbox Series; not available on every controller)
action = "last_workspace"

# Example (disabled):
# [[shortcuts]]
# gesture = "combo"
# hold = "BTN_SELECT"          # hold View...
# button = "BTN_THUMBR"        # ...then press R3
# action = "workspace"
# number = 1
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

fn err<T>(msg: impl Into<String>) -> Result<T, ConfigError> {
    Err(ConfigError(msg.into()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Exécuter les actions (par défaut).
    Active,
    /// Reconnaître et journaliser seulement (`--dry-run`).
    DryRun,
}

/// Comment « bureau suivant / précédent » parcourt les bureaux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cycle {
    /// Bureaux ouverts de l'écran courant (Hyprland `m+1`).
    #[default]
    Monitor,
    /// Bureaux ouverts de tous les écrans (Hyprland `e+1`).
    All,
}

impl Cycle {
    pub fn describe(self) -> &'static str {
        match self {
            Cycle::Monitor => "current screen only",
            Cycle::All => "all screens",
        }
    }
}

/// Action déclenchée par un raccourci.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    NextWorkspace,
    PreviousWorkspace,
    /// Retour au bureau précédemment affiché.
    LastWorkspace,
    Workspace(u32),
    /// Afficher l'application d'indice donné dans `Config::apps`.
    FocusApp(usize),
    /// Revenir à la fenêtre active avant le dernier `FocusApp` (le jeu).
    BackToGame,
    /// Afficher la fenêtre de cds, ou ouvrir un terminal qui lance cds.
    OpenCds,
}

/// Que faire quand l'application a déjà le focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IfFocused {
    /// Revenir à la fenêtre d'avant (bascule).
    #[default]
    Back,
    /// Ne rien faire.
    Stay,
}

/// Limites de la configuration : un fichier anormal ne doit pas pouvoir épuiser la mémoire.
pub const MAX_CONFIG_BYTES: u64 = 256 * 1024;
pub const MAX_APPS: usize = 32;
pub const MAX_SHORTCUTS: usize = 64;
pub const MAX_NAME: usize = 64;
pub const MAX_CLASS: usize = 256;
pub const MAX_LAUNCH: usize = 1024;

/// Texte d'un champ : espaces retirés, longueur bornée, aucun caractère de contrôle
/// (un retour à la ligne dans une commande pourrait en glisser une seconde vers Hyprland).
fn clean_text(ctx: &str, field: &str, value: &str, max: usize) -> Result<String, ConfigError> {
    let v = value.trim();
    if v.chars().any(char::is_control) {
        return Err(ConfigError(format!("{ctx}: \"{field}\" contains a control character (line break, tab...).")));
    }
    if v.chars().count() > max {
        return Err(ConfigError(format!("{ctx}: \"{field}\" is too long (at most {max} characters).")));
    }
    Ok(v.to_string())
}

/// Application affichable par un raccourci.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSpec {
    pub name: String,
    /// Classe de fenêtre ; `*` final = préfixe. Comparaison insensible à la casse.
    pub class: String,
    pub launch: Option<String>,
    pub if_focused: IfFocused,
    /// Désactivée : ses raccourcis ne font rien (rien n'est supprimé).
    pub enabled: bool,
}

impl AppSpec {
    pub fn matches(&self, window_class: &str) -> bool {
        let wanted = self.class.to_lowercase();
        let class = window_class.to_lowercase();
        match wanted.strip_suffix('*') {
            Some(prefix) => class.starts_with(prefix),
            None => class == wanted,
        }
    }
}

impl Action {
    pub fn describe(&self) -> String {
        match self {
            Action::NextWorkspace => "next workspace".into(),
            Action::PreviousWorkspace => "previous workspace".into(),
            Action::LastWorkspace => "last workspace".into(),
            Action::Workspace(n) => format!("workspace {n}"),
            Action::FocusApp(i) => format!("show app #{}", i + 1),
            Action::BackToGame => "back to the game".into(),
            Action::OpenCds => "open Controller Desktop Switcher".into(),
        }
    }

    /// Action de bureau virtuel (Hyprland seulement ; impossible sous Windows).
    pub fn is_workspace(&self) -> bool {
        matches!(self, Action::NextWorkspace | Action::PreviousWorkspace | Action::LastWorkspace | Action::Workspace(_))
    }

    /// Nom utilisé dans la configuration et en ligne de commande (sauf `focus_app`, qui a besoin de la liste des applications).
    pub fn parse(name: &str, number: Option<u32>) -> Result<Action, String> {
        match (name, number) {
            ("next_workspace", None) => Ok(Action::NextWorkspace),
            ("previous_workspace", None) => Ok(Action::PreviousWorkspace),
            ("last_workspace", None) => Ok(Action::LastWorkspace),
            ("back_to_game", None) => Ok(Action::BackToGame),
            ("open_cds", None) => Ok(Action::OpenCds),
            ("focus_app", _) => Err("action \"focus_app\" needs an app".into()),
            ("workspace", Some(n)) if (1..=99).contains(&n) => Ok(Action::Workspace(n)),
            ("workspace", Some(n)) => Err(format!("workspace number {n} out of range (1 to 99)")),
            ("workspace", None) => Err("action \"workspace\" needs a number".into()),
            (a @ ("next_workspace" | "previous_workspace" | "last_workspace" | "back_to_game" | "open_cds"), Some(_)) => {
                Err(format!("\"number\" is not used with action \"{a}\""))
            }
            (other, _) => Err(format!(
                "unknown action \"{other}\" (next_workspace, previous_workspace, last_workspace, workspace, focus_app, back_to_game, open_cds)"
            )),
        }
    }
}

/// Bouton (EV_KEY) ou gâchette (EV_ABS, utilisée avec un seuil).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Key(u16),
    Axis(u16),
}

impl Target {
    /// Nom habituel d'un bouton de manette type Xbox (« View », « LB »…), s'il en a un.
    pub fn usual_name(self) -> Option<&'static str> {
        match self {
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
        }
    }

    /// Nom court pour un message : le nom habituel, sinon le nom technique.
    pub fn short_name(self) -> String {
        self.usual_name().map_or_else(|| self.name(), str::to_string)
    }

    /// `BTN_THUMBR`, `KEY_RECORD`, `0x13e`, `ABS_Z`…
    pub fn parse(s: &str) -> Option<Target> {
        let t = s.trim();
        if t.to_ascii_uppercase().starts_with("ABS_") {
            return parse_abs_code(t).map(Target::Axis);
        }
        parse_key_code(t).map(Target::Key)
    }

    pub fn button_id(self) -> ButtonId {
        match self {
            Target::Key(c) => key_button(c),
            Target::Axis(c) => axis_button(c),
        }
    }

    pub fn name(self) -> String {
        match self {
            Target::Key(c) => key_name(c),
            Target::Axis(c) => abs_name(c),
        }
    }

    /// Ce que le jeu reçoit : la pression arrive toujours au jeu (lecture passive),
    /// mais certains boutons sont rarement utilisés en jeu.
    pub fn game_exposure(self) -> &'static str {
        match self {
            Target::Key(167) | Target::Key(0x13c) => "rarely used by games (Steam or the Game Bar may use it)",
            Target::Key(c) if (0x2c0..=0x2e7).contains(&c) => "extra button: often ignored by games, check yours",
            _ => "used by most games: the game ALSO receives this press",
        }
    }

    /// Le périphérique annonce-t-il ce code ?
    pub fn available(self, keys: &[u16], abs: &[u16]) -> bool {
        match self {
            // Croix directionnelle : boutons (Windows, certaines manettes) ou axe « hat » (Linux).
            Target::Key(c) => keys.contains(&c) || gestures::evdev::dpad_axis(c).is_some_and(|axis| abs.contains(&axis)),
            Target::Axis(c) => abs.contains(&c),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureSpec {
    Single(Target),
    Double(Target),
    Combo { hold: Target, button: Target },
}

impl GestureSpec {
    /// La manette annonce-t-elle tous les boutons de ce geste ?
    pub fn available(&self, keys: &[u16], abs: &[u16]) -> bool {
        self.targets().iter().all(|t| t.available(keys, abs))
    }
}

impl GestureSpec {
    pub fn targets(self) -> Vec<Target> {
        match self {
            GestureSpec::Single(t) | GestureSpec::Double(t) => vec![t],
            GestureSpec::Combo { hold, button } => vec![hold, button],
        }
    }

    pub fn gesture(self) -> Gesture {
        match self {
            GestureSpec::Single(t) => Gesture::SingleClick(t.button_id()),
            GestureSpec::Double(t) => Gesture::DoubleClick(t.button_id()),
            GestureSpec::Combo { hold, button } => Gesture::HoldCombo { modifier: hold.button_id(), button: button.button_id() },
        }
    }

    pub fn describe(self) -> String {
        match self {
            GestureSpec::Single(t) => format!("single click {}", t.name()),
            GestureSpec::Double(t) => format!("double click {}", t.name()),
            GestureSpec::Combo { hold, button } => format!("hold {} + {}", hold.name(), button.name()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub gesture: GestureSpec,
    pub action: Action,
    /// Désactivé : gardé dans la configuration, ignoré par le service.
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub mode: Mode,
    /// Apparence de l'interface `cds`.
    pub look: Look,
    /// cds : enregistrer et appliquer tout seul, peu après la dernière modification.
    pub autosave: bool,
    /// Couleurs de l'interface `cds`.
    pub colors: Colors,
    /// cds : prendre les 16 couleurs du thème du terminal au lieu de la palette de cds.
    pub terminal_theme: bool,
    /// cds : clics et molette (désactivable pour garder la sélection de texte du terminal).
    pub mouse: bool,
    /// cds : navigation à la manette quand sa fenêtre a le focus.
    pub controller_nav: ControllerNav,
    /// Langue de l'interface `cds`.
    pub language: Language,
    /// Windows : autoriser le rattachement de fil (`AttachThreadInput`) quand Windows refuse
    /// le premier plan. Désactivé par défaut : contourne une protection du système.
    pub windows_focus_assist: bool,
    /// Windows : lecture des manettes par XInput (défaut) ou par Raw Input (HID).
    pub windows_input: WindowsInput,
    /// Mises à jour : jamais, proposées, ou automatiques.
    pub updates: UpdateMode,
    /// Ce que suivent les mises à jour : les releases (tags) ou chaque commit de main.
    pub update_channel: UpdateChannel,
    pub engine: EngineConfig,
    /// Arrêt d'urgence : la combinaison coupe ou rétablit tous les raccourcis.
    pub emergency_enabled: bool,
    pub emergency: (Target, Target),
    /// Notification du bureau quand l'arrêt d'urgence coupe ou rétablit les raccourcis.
    pub emergency_notify: bool,
    pub cycle: Cycle,
    pub ignore_virtual: bool,
    /// Manettes autorisées (VID, PID). Vide = toutes.
    pub only: Vec<(u16, u16)>,
    pub apps: Vec<AppSpec>,
    pub shortcuts: Vec<Shortcut>,
}

/// Réglage à choix fermé, écrit en toutes lettres dans le fichier : la liste des choix,
/// leur nom dans le fichier, la lecture et le passage au choix suivant / précédent.
macro_rules! choice {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub enum $name {
            #[default]
            $($(#[$vm])* $variant),+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            pub fn name(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            pub fn parse(text: &str) -> Option<$name> {
                Self::ALL.iter().copied().find(|c| c.name() == text)
            }

            /// Choix suivant (`delta` = 1) ou précédent (-1), en boucle.
            pub fn step(self, delta: i64) -> $name {
                let i = Self::ALL.iter().position(|c| *c == self).unwrap_or(0) as i64;
                Self::ALL[(i + delta).rem_euclid(Self::ALL.len() as i64) as usize]
            }

            /// Les noms acceptés dans le fichier, pour les messages d'erreur.
            pub fn names() -> String {
                Self::ALL.iter().map(|c| format!("\"{}\"", c.name())).collect::<Vec<_>>().join(", ")
            }
        }
    };
}

/// Lit un choix (`section` : « [interface] »…) : absent = valeur par défaut ; inconnu = erreur
/// qui liste les choix.
fn choice_value<T: Default>(
    section: &str,
    key: &str,
    value: Option<&str>,
    parse: fn(&str) -> Option<T>,
    names: fn() -> String,
) -> Result<T, ConfigError> {
    match value {
        None => Ok(T::default()),
        Some(v) => parse(v).map_or_else(|| err(format!("{section}: unknown {key} \"{v}\" (use {}).", names())), Ok),
    }
}

choice! {
    /// Apparence : coins et pastilles arrondis (police Nerd Font), carrés, ou ASCII seul
    /// (terminal ou police sans caractères de dessin).
    Look {
        /// Arrondi si la police du terminal le permet, ASCII si le terminal n'est pas en UTF-8.
        Auto = "auto",
        Rounded = "rounded",
        Square = "square",
        Ascii = "ascii",
    }
}

impl Look {
    pub fn next(self) -> Look {
        self.step(1)
    }

    pub fn previous(self) -> Look {
        self.step(-1)
    }
}

choice! {
    /// Couleurs de l'interface.
    Colors {
        /// Palette de l'application adaptée au fond (clair ou sombre, détecté) ;
        /// couleurs du terminal s'il n'a pas assez de couleurs ; aucune avec `NO_COLOR`.
        Auto = "auto",
        Dark = "dark",
        Light = "light",
        None = "none",
    }
}

choice! {
    /// Ce que suivent les mises à jour.
    UpdateChannel {
        /// Les releases publiées (tags `vX.Y.Z`) : par défaut.
        Stable = "stable",
        /// Chaque nouveau commit de `main` (développement).
        Dev = "dev",
    }
}

choice! {
    /// Navigation dans cds à la manette, quand sa fenêtre a le focus.
    ControllerNav {
        Off = "off",
        /// Croix, A, B, X, Y, LB, RB pilotent cds ; seuls leurs raccourcis sont en pause.
        Buttons = "buttons",
        /// Tous les raccourcis en pause tant que cds a le focus (sauf l'arrêt d'urgence).
        All = "all",
    }
}

choice! {
    /// Langue de l'interface.
    Language {
        /// Langue du système (anglais si elle n'est pas disponible).
        Auto = "auto",
        English = "en",
        French = "fr",
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawInterface {
    look: Option<String>,
    autosave: Option<bool>,
    colors: Option<String>,
    terminal_theme: Option<bool>,
    mouse: Option<bool>,
    language: Option<String>,
    controller_nav: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawWindows {
    focus_assist: Option<bool>,
    input: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawUpdates {
    mode: Option<String>,
    channel: Option<String>,
    /// Ancienne forme (0.11.0) : `auto = true` = proposer à l'ouverture de cds.
    auto: Option<bool>,
}

/// Mises à jour par git.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdateMode {
    /// Ne jamais chercher.
    #[default]
    Off,
    /// À chaque ouverture de cds, chercher et demander avant d'installer.
    Ask,
    /// Windows : à l'ouverture de session, en arrière-plan, sans rien demander.
    /// Linux : à l'ouverture de cds, sans question (pacman demande quand même le mot de passe).
    Auto,
}

impl UpdateMode {
    pub const ALL: [UpdateMode; 3] = [UpdateMode::Off, UpdateMode::Ask, UpdateMode::Auto];

    pub fn name(self) -> &'static str {
        match self {
            UpdateMode::Off => "off",
            UpdateMode::Ask => "ask",
            UpdateMode::Auto => "auto",
        }
    }

    pub fn parse(text: &str) -> Option<UpdateMode> {
        UpdateMode::ALL.into_iter().find(|m| m.name() == text)
    }

    /// Choix suivant (ou précédent) dans l'ordre off → ask → auto.
    pub fn step(self, delta: i64) -> UpdateMode {
        let i = UpdateMode::ALL.iter().position(|m| *m == self).unwrap_or(0) as i64;
        UpdateMode::ALL[(i + delta).rem_euclid(UpdateMode::ALL.len() as i64) as usize]
    }

    /// Ce que fait ce choix sur ce système, en clair.
    pub fn describe(self) -> &'static str {
        match self {
            UpdateMode::Off => "off",
            UpdateMode::Ask => "ask when cds opens",
            UpdateMode::Auto if cfg!(windows) => "automatic (at sign-in, in the background, silent)",
            UpdateMode::Auto => "automatic (when cds opens, no question; pacman asks your password)",
        }
    }
}

/// Lecture des manettes sous Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowsInput {
    /// XInput : manettes Xbox et compatibles XInput.
    #[default]
    XInput,
    /// Raw Input (HID) : manettes PlayStation et autres manettes non XInput.
    RawInput,
}

impl WindowsInput {
    pub fn name(self) -> &'static str {
        match self {
            WindowsInput::XInput => "xinput",
            WindowsInput::RawInput => "rawinput",
        }
    }

    pub fn toggled(self) -> WindowsInput {
        match self {
            WindowsInput::XInput => WindowsInput::RawInput,
            WindowsInput::RawInput => WindowsInput::XInput,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawGestures {
    double_click_ms: Option<u64>,
    max_press_ms: Option<u64>,
    cooldown_ms: Option<u64>,
    debounce_ms: Option<u64>,
    max_actions_per_minute: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawEmergency {
    enabled: Option<bool>,
    buttons: Option<Vec<String>>,
    hold_ms: Option<u64>,
    notify: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawWorkspaces {
    cycle: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawControllers {
    ignore_virtual: Option<bool>,
    #[serde(default)]
    only: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawShortcut {
    gesture: String,
    button: String,
    hold: Option<String>,
    action: String,
    number: Option<u32>,
    app: Option<String>,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawApp {
    name: String,
    class: String,
    launch: Option<String>,
    if_focused: Option<String>,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    #[serde(default)]
    gestures: RawGestures,
    #[serde(default)]
    emergency: RawEmergency,
    #[serde(default)]
    workspaces: RawWorkspaces,
    #[serde(default)]
    controllers: RawControllers,
    #[serde(default)]
    interface: RawInterface,
    #[serde(default)]
    windows: RawWindows,
    #[serde(default)]
    updates: RawUpdates,
    #[serde(default)]
    apps: Vec<RawApp>,
    #[serde(default)]
    shortcuts: Vec<RawShortcut>,
}

fn parse_target(s: &str, ctx: &str) -> Result<Target, ConfigError> {
    Target::parse(s).ok_or_else(|| {
        ConfigError(format!("{ctx}: unknown button \"{s}\". Use a code shown by \"cds-probe identify\" (e.g. BTN_THUMBR, ABS_Z)."))
    })
}

fn parse_vid_pid(s: &str) -> Option<(u16, u16)> {
    let (v, p) = s.trim().split_once(':')?;
    Some((u16::from_str_radix(v, 16).ok()?, u16::from_str_radix(p, 16).ok()?))
}

/// Ancien fichier (étape 3, clés en français) : reconnu pour être mis de côté automatiquement.
pub fn is_legacy_french(text: &str) -> bool {
    ["[[raccourcis]]", "[gestes]", "[urgence]", "[manettes]", "[bureaux]", "mode = \"test\"", "mode = \"actif\""]
        .iter()
        .any(|marker| text.contains(marker))
}

impl Config {
    /// Valeurs intégrées.
    /// Réglages par défaut du système courant : sous Windows, pas de bureaux virtuels,
    /// donc un seul raccourci par défaut (double clic R3 → retour au jeu).
    pub fn platform_defaults() -> Config {
        if cfg!(windows) {
            let mut c = Config::defaults();
            c.shortcuts = vec![Shortcut { gesture: GestureSpec::Double(Target::Key(0x13e)), action: Action::BackToGame, enabled: true }];
            c
        } else {
            Config::defaults()
        }
    }

    pub fn defaults() -> Config {
        Config::from_toml(DEFAULT_TOML).expect("built-in defaults are valid")
    }

    pub fn from_toml(text: &str) -> Result<Config, ConfigError> {
        let raw: RawConfig = toml::from_str(text).map_err(|e| ConfigError(format!("unreadable configuration file: {e}")))?;

        let d = EngineConfig::default();
        let g = raw.gestures;
        let engine = EngineConfig {
            double_click_window_ms: g.double_click_ms.unwrap_or(d.double_click_window_ms),
            max_press_ms: g.max_press_ms.unwrap_or(d.max_press_ms),
            cooldown_ms: g.cooldown_ms.unwrap_or(d.cooldown_ms),
            debounce_ms: g.debounce_ms.unwrap_or(d.debounce_ms),
            emergency_hold_ms: raw.emergency.hold_ms.unwrap_or(d.emergency_hold_ms),
            max_actions_per_minute: g.max_actions_per_minute.unwrap_or(d.max_actions_per_minute),
        };
        engine.validate().map_err(|e| ConfigError(format!("[gestures] / [emergency]: {e}")))?;

        let buttons = raw.emergency.buttons.unwrap_or_else(|| vec!["BTN_SELECT".into(), "BTN_START".into()]);
        let emergency = match buttons.as_slice() {
            [a, b] => (parse_target(a, "[emergency]")?, parse_target(b, "[emergency]")?),
            _ => return err("[emergency]: \"buttons\" must contain exactly two buttons."),
        };
        if emergency.0 == emergency.1 {
            return err("[emergency]: the two buttons must be different.");
        }

        let look = choice_value("[interface]", "look", raw.interface.look.as_deref(), Look::parse, Look::names)?;
        // Ancienne forme (0.12) : colors = "terminal" = thème du terminal, palette automatique.
        let legacy_terminal = raw.interface.colors.as_deref() == Some("terminal");
        let colors = if legacy_terminal {
            Colors::Auto
        } else {
            choice_value("[interface]", "colors", raw.interface.colors.as_deref(), Colors::parse, Colors::names)?
        };
        let terminal_theme = raw.interface.terminal_theme.unwrap_or(legacy_terminal);
        let language = choice_value("[interface]", "language", raw.interface.language.as_deref(), Language::parse, Language::names)?;
        let controller_nav = choice_value(
            "[interface]",
            "controller_nav",
            raw.interface.controller_nav.as_deref(),
            ControllerNav::parse,
            ControllerNav::names,
        )?;
        let cycle = match raw.workspaces.cycle.as_deref() {
            None | Some("monitor") => Cycle::Monitor,
            Some("all") => Cycle::All,
            Some(other) => return err(format!("[workspaces]: unknown cycle \"{other}\" (use \"monitor\" or \"all\").")),
        };

        let mut only = Vec::new();
        for s in &raw.controllers.only {
            only.push(parse_vid_pid(s).ok_or_else(|| ConfigError(format!("[controllers]: \"{s}\" is not a vid:pid (e.g. 045e:0b12).")))?);
        }

        if raw.apps.len() > MAX_APPS || raw.shortcuts.len() > MAX_SHORTCUTS {
            return err(format!("too many entries (at most {MAX_APPS} apps and {MAX_SHORTCUTS} shortcuts)."));
        }
        let mut apps: Vec<AppSpec> = Vec::new();
        for (i, a) in raw.apps.iter().enumerate() {
            let ctx = format!("app #{}", i + 1);
            let name = clean_text(&ctx, "name", &a.name, MAX_NAME)?;
            let class = clean_text(&ctx, "class", &a.class, MAX_CLASS)?;
            if name.is_empty() || class.is_empty() || class == "*" {
                return err(format!("{ctx}: \"name\" and \"class\" must not be empty."));
            }
            if apps.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
                return err(format!("{ctx}: two apps are called \"{name}\"."));
            }
            let if_focused = match a.if_focused.as_deref() {
                None | Some("back") => IfFocused::Back,
                Some("stay") => IfFocused::Stay,
                Some(other) => return err(format!("{ctx}: unknown if_focused \"{other}\" (use \"back\" or \"stay\").")),
            };
            let launch = match a.launch.as_deref() {
                Some(l) => Some(clean_text(&ctx, "launch", l, MAX_LAUNCH)?).filter(|l| !l.is_empty()),
                None => None,
            };
            apps.push(AppSpec { name, class, launch, if_focused, enabled: a.enabled.unwrap_or(true) });
        }

        let mut shortcuts = Vec::new();
        for (i, r) in raw.shortcuts.iter().enumerate() {
            let ctx = format!("shortcut #{}", i + 1);
            let button = parse_target(&r.button, &ctx)?;
            let gesture = match r.gesture.as_str() {
                "single_click" => GestureSpec::Single(button),
                "double_click" => GestureSpec::Double(button),
                "combo" => {
                    let Some(h) = &r.hold else {
                        return err(format!("{ctx}: a combo needs hold = \"...\"."));
                    };
                    let hold = parse_target(h, &ctx)?;
                    if hold == button {
                        return err(format!("{ctx}: \"hold\" and \"button\" must be different."));
                    }
                    GestureSpec::Combo { hold, button }
                }
                other => return err(format!("{ctx}: unknown gesture \"{other}\" (single_click, double_click or combo).")),
            };
            if r.hold.is_some() && !matches!(gesture, GestureSpec::Combo { .. }) {
                return err(format!("{ctx}: \"hold\" is only used with gesture = \"combo\"."));
            }
            let action = if r.action == "focus_app" {
                if r.number.is_some() {
                    return err(format!("{ctx}: \"number\" is not used with action \"focus_app\"."));
                }
                let Some(app) = &r.app else {
                    return err(format!("{ctx}: action \"focus_app\" needs app = \"...\" (an app name from [[apps]])."));
                };
                let index = apps
                    .iter()
                    .position(|a| a.name.eq_ignore_ascii_case(app.trim()))
                    .ok_or_else(|| ConfigError(format!("{ctx}: unknown app \"{app}\" (add it to [[apps]] first).")))?;
                Action::FocusApp(index)
            } else {
                if r.app.is_some() {
                    return err(format!("{ctx}: \"app\" is only used with action \"focus_app\"."));
                }
                Action::parse(&r.action, r.number).map_err(|e| ConfigError(format!("{ctx}: {e}.")))?
            };
            shortcuts.push(Shortcut { gesture, action, enabled: r.enabled.unwrap_or(true) });
        }

        let updates = match (raw.updates.mode.as_deref(), raw.updates.auto) {
            (Some(text), _) => match UpdateMode::parse(text) {
                Some(m) => m,
                None => return err(format!("[updates]: unknown mode \"{text}\" (use \"off\", \"ask\" or \"auto\").")),
            },
            (None, Some(true)) => UpdateMode::Ask,
            (None, _) => UpdateMode::Off,
        };
        let update_channel =
            choice_value("[updates]", "channel", raw.updates.channel.as_deref(), UpdateChannel::parse, UpdateChannel::names)?;
        let windows_input = match raw.windows.input.as_deref() {
            None | Some("xinput") => WindowsInput::XInput,
            Some("rawinput") => WindowsInput::RawInput,
            Some(other) => return err(format!("[windows]: unknown input \"{other}\" (use \"xinput\" or \"rawinput\").")),
        };
        Ok(Config {
            mode: Mode::Active,
            look,
            autosave: raw.interface.autosave.unwrap_or(false),
            colors,
            terminal_theme,
            mouse: raw.interface.mouse.unwrap_or(true),
            language,
            controller_nav,
            windows_focus_assist: raw.windows.focus_assist.unwrap_or(false),
            windows_input,
            updates,
            update_channel,
            engine,
            emergency_enabled: raw.emergency.enabled.unwrap_or(true),
            emergency,
            emergency_notify: raw.emergency.notify.unwrap_or(true),
            cycle,
            ignore_virtual: raw.controllers.ignore_virtual.unwrap_or(true),
            only,
            apps,
            shortcuts,
        })
    }

    /// Description d'une action avec le nom réel de l'application.
    pub fn describe_action(&self, action: &Action) -> String {
        match action {
            Action::FocusApp(i) => match self.apps.get(*i) {
                Some(app) => format!("show {}", app.name),
                None => action.describe(),
            },
            other => other.describe(),
        }
    }

    /// Supprime une application et les raccourcis qui l'affichent ; renvoie le nombre de raccourcis retirés.
    pub fn remove_app(&mut self, index: usize) -> usize {
        if index >= self.apps.len() {
            return 0;
        }
        self.apps.remove(index);
        let before = self.shortcuts.len();
        self.shortcuts.retain(|s| s.action != Action::FocusApp(index));
        for s in &mut self.shortcuts {
            if let Action::FocusApp(i) = &mut s.action {
                if *i > index {
                    *i -= 1;
                }
            }
        }
        before - self.shortcuts.len()
    }

    /// Raccourcis actifs qu'une manette ne peut pas produire (bouton non annoncé).
    pub fn unavailable_on(&self, keys: &[u16], abs: &[u16]) -> Vec<&Shortcut> {
        self.shortcuts.iter().filter(|s| self.is_active(s) && !s.gesture.available(keys, abs)).collect()
    }

    /// La combinaison d'urgence est-elle possible sur cette manette ?
    pub fn emergency_available(&self, keys: &[u16], abs: &[u16]) -> bool {
        self.emergency.0.available(keys, abs) && self.emergency.1.available(keys, abs)
    }

    /// Raccourci réellement utilisé : activé, et son application (s'il en a une) aussi.
    pub fn is_active(&self, s: &Shortcut) -> bool {
        s.enabled
            && match s.action {
                Action::FocusApp(i) => self.apps.get(i).is_some_and(|a| a.enabled),
                _ => true,
            }
    }

    /// Raccourcis actifs pour le moteur ; l'identifiant est l'indice dans `shortcuts`.
    pub fn bindings(&self) -> Vec<Binding> {
        self.shortcuts
            .iter()
            .enumerate()
            .filter(|(_, s)| self.is_active(s))
            .map(|(i, s)| Binding { id: BindingId(i as u32), gesture: s.gesture.gesture() })
            .collect()
    }

    pub fn emergency_ids(&self) -> (ButtonId, ButtonId) {
        (self.emergency.0.button_id(), self.emergency.1.button_id())
    }

    /// Combinaison d'urgence en service (`None` si l'arrêt d'urgence est désactivé).
    pub fn emergency_combo(&self) -> Option<(ButtonId, ButtonId)> {
        self.emergency_enabled.then(|| self.emergency_ids())
    }

    /// Gâchettes analogiques utilisées par un raccourci ou par l'urgence.
    pub fn trigger_axes(&self) -> Vec<u16> {
        let mut axes: Vec<u16> = self
            .shortcuts
            .iter()
            .filter(|s| self.is_active(s))
            .flat_map(|s| s.gesture.targets())
            .chain(if self.emergency_enabled { vec![self.emergency.0, self.emergency.1] } else { Vec::new() })
            .filter_map(|t| match t {
                Target::Axis(c) => Some(c),
                Target::Key(_) => None,
            })
            .collect();
        axes.sort_unstable();
        axes.dedup();
        axes
    }

    pub fn allows_device(&self, vendor: u16, product: u16, is_virtual: bool) -> bool {
        if is_virtual && self.ignore_virtual {
            return false;
        }
        self.only.is_empty() || self.only.contains(&(vendor, product))
    }
}

impl Action {
    /// Nom et numéro tels qu'écrits dans la configuration.
    pub fn config_name(&self) -> (&'static str, Option<u32>) {
        match self {
            Action::NextWorkspace => ("next_workspace", None),
            Action::PreviousWorkspace => ("previous_workspace", None),
            Action::LastWorkspace => ("last_workspace", None),
            Action::Workspace(n) => ("workspace", Some(*n)),
            Action::FocusApp(_) => ("focus_app", None),
            Action::BackToGame => ("back_to_game", None),
            Action::OpenCds => ("open_cds", None),
        }
    }
}

fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Config {
    /// Moteur de gestes et convertisseur evdev pour une manette qui annonce `keys` / `abs`
    /// (service et diagnostic). `range` donne la plage d'une gâchette (0 à 255 si inconnue).
    /// Renvoie aussi les remarques à afficher (raccourcis indisponibles sur cette manette).
    pub fn engine_for(&self, keys: &[u16], abs: &[u16], range: impl Fn(u16) -> Option<(i32, i32)>) -> (EvdevAdapter, Engine, Vec<String>) {
        let mut notes: Vec<String> = self
            .unavailable_on(keys, abs)
            .iter()
            .map(|s| format!("shortcut not available on this controller: {} (button not reported)", s.gesture.describe()))
            .collect();
        let emergency = if !self.emergency_enabled {
            None
        } else if self.emergency_available(keys, abs) {
            Some(self.emergency_ids())
        } else {
            notes.push(format!(
                "emergency combo not available on this controller ({} + {})",
                self.emergency.0.name(),
                self.emergency.1.name()
            ));
            None
        };
        let axes: Vec<(u16, Option<(i32, i32)>)> = self.trigger_axes().into_iter().map(|c| (c, range(c))).collect();
        (EvdevAdapter::new(&axes), Engine::new(self.engine.clone(), &self.bindings(), emergency), notes)
    }
}

impl Config {
    /// Écrit la configuration au format du fichier (utilisé par l'interface `cds`).
    pub fn to_toml(&self) -> String {
        let e = &self.engine;
        let restart = if cfg!(windows) { "in cds, press r on the dashboard" } else { "systemctl --user restart cds-daemon" };
        let mut s = format!(
            "# Controller Desktop Switcher configuration.\n# Written by the cds interface; you can still edit it by hand.\n# After editing by hand: {restart}\n\n"
        );
        s.push_str(&format!(
            "[gestures]\ndouble_click_ms = {}\nmax_press_ms = {}\ncooldown_ms = {}\ndebounce_ms = {}\nmax_actions_per_minute = {}\n\n",
            e.double_click_window_ms, e.max_press_ms, e.cooldown_ms, e.debounce_ms, e.max_actions_per_minute
        ));
        s.push_str(&format!(
            "[emergency]\nenabled = {}\nbuttons = [\"{}\", \"{}\"]\nhold_ms = {}\nnotify = {}\n\n",
            self.emergency_enabled,
            self.emergency.0.name(),
            self.emergency.1.name(),
            e.emergency_hold_ms,
            self.emergency_notify
        ));
        let cycle = match self.cycle {
            Cycle::Monitor => "monitor",
            Cycle::All => "all",
        };
        s.push_str(&format!("[workspaces]\ncycle = \"{cycle}\"\n\n"));
        let only: Vec<String> = self.only.iter().map(|(v, p)| format!("\"{v:04x}:{p:04x}\"")).collect();
        s.push_str(&format!("[controllers]\nignore_virtual = {}\nonly = [{}]\n", self.ignore_virtual, only.join(", ")));
        s.push_str(&format!(
            "\n[interface]\nlook = \"{}\"\ncolors = \"{}\"\nterminal_theme = {}\nlanguage = \"{}\"\nmouse = {}\ncontroller_nav = \"{}\"\nautosave = {}\n",
            self.look.name(),
            self.colors.name(),
            self.terminal_theme,
            self.language.name(),
            self.mouse,
            self.controller_nav.name(),
            self.autosave
        ));
        s.push_str(&format!("\n[windows]\nfocus_assist = {}\ninput = \"{}\"\n", self.windows_focus_assist, self.windows_input.name()));
        s.push_str(&format!("\n[updates]\nmode = \"{}\"\nchannel = \"{}\"\n", self.updates.name(), self.update_channel.name()));
        for app in &self.apps {
            s.push_str(&format!("\n[[apps]]\nname = {}\nclass = {}\n", toml_string(&app.name), toml_string(&app.class)));
            if let Some(launch) = &app.launch {
                s.push_str(&format!("launch = {}\n", toml_string(launch)));
            }
            let if_focused = match app.if_focused {
                IfFocused::Back => "back",
                IfFocused::Stay => "stay",
            };
            s.push_str(&format!("if_focused = \"{if_focused}\"\n"));
            if !app.enabled {
                s.push_str("enabled = false\n");
            }
        }
        for sc in &self.shortcuts {
            s.push_str("\n[[shortcuts]]\n");
            match sc.gesture {
                GestureSpec::Single(t) => s.push_str(&format!("gesture = \"single_click\"\nbutton = \"{}\"\n", t.name())),
                GestureSpec::Double(t) => s.push_str(&format!("gesture = \"double_click\"\nbutton = \"{}\"\n", t.name())),
                GestureSpec::Combo { hold, button } => {
                    s.push_str(&format!("gesture = \"combo\"\nhold = \"{}\"\nbutton = \"{}\"\n", hold.name(), button.name()))
                }
            }
            let (name, number) = sc.action.config_name();
            s.push_str(&format!("action = \"{name}\"\n"));
            if let Some(n) = number {
                s.push_str(&format!("number = {n}\n"));
            }
            if let Action::FocusApp(i) = sc.action {
                if let Some(app) = self.apps.get(i) {
                    s.push_str(&format!("app = {}\n", toml_string(&app.name)));
                }
            }
            if !sc.enabled {
                s.push_str("enabled = false\n");
            }
        }
        s
    }
}

/// Configuration chargée, avec sa provenance et une remarque éventuelle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub config: Config,
    pub source: String,
    pub note: Option<String>,
}

/// Charge la configuration. Sans fichier : valeurs intégrées. Ancien fichier en
/// français : mis de côté automatiquement, valeurs intégrées utilisées.
pub fn load(path: &Path) -> Result<Loaded, String> {
    if !path.exists() {
        return Ok(Loaded { config: Config::platform_defaults(), source: "built-in defaults".into(), note: None });
    }
    let size = std::fs::metadata(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?.len();
    if size > MAX_CONFIG_BYTES {
        return Err(format!(
            "{}: the file is too large ({size} bytes, at most {MAX_CONFIG_BYTES}).\nThe configuration was not applied.",
            path.display()
        ));
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if is_legacy_french(&text) {
        let old = path.with_extension("toml.old-french");
        std::fs::rename(path, &old).map_err(|e| format!("cannot move the old configuration aside: {e}"))?;
        return Ok(Loaded {
            config: Config::platform_defaults(),
            source: "built-in defaults".into(),
            note: Some(format!("old configuration format moved to {} (built-in defaults are used now)", old.display())),
        });
    }
    let config = Config::from_toml(&text).map_err(|e| format!("{}: {e}\nThe configuration was not applied.", path.display()))?;
    Ok(Loaded { config, source: path.display().to_string(), note: None })
}

/// Enregistre la configuration (validée d'abord ; copie .bak de l'ancienne version).
pub fn save(config: &Config, path: &Path) -> Result<(), String> {
    let text = config.to_toml();
    let reread = Config::from_toml(&text).map_err(|e| format!("refusing to save an invalid configuration: {e}"))?;
    if &reread != config {
        return Err("refusing to save: the written configuration would not read back identically".into());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    if path.exists() {
        std::fs::copy(path, path.with_extension("toml.bak")).map_err(|e| format!("cannot make a backup copy: {e}"))?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// `$XDG_CONFIG_HOME/controller-desktop-switcher/config.toml`, sinon `~/.config/…`.
/// Fichier de configuration du système courant, d'après l'environnement :
/// `%APPDATA%\controller-desktop-switcher\config.toml` sous Windows,
/// `$XDG_CONFIG_HOME` (ou `~/.config`) `/controller-desktop-switcher/config.toml` ailleurs.
pub fn platform_path() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    if cfg!(windows) {
        Some(var("APPDATA")?.join("controller-desktop-switcher").join("config.toml"))
    } else {
        default_path(var("XDG_CONFIG_HOME").as_deref(), var("HOME").as_deref())
    }
}

pub fn default_path(xdg_config_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let base = match xdg_config_home.filter(|p| p.is_absolute()) {
        Some(p) => p.to_path_buf(),
        None => home?.join(".config"),
    };
    Some(base.join("controller-desktop-switcher").join("config.toml"))
}

#[cfg(test)]
mod tests {

    #[test]
    fn interface_choices_default_and_validate() {
        // Ancien fichier, sans les nouvelles clés : valeurs par défaut.
        let old = Config::from_toml("[interface]\nlook = \"square\"\nautosave = true\n").unwrap();
        assert_eq!((old.look, old.colors, old.language, old.mouse), (Look::Square, Colors::Auto, Language::Auto, true));
        let c = Config::from_toml("[interface]\nlook = \"ascii\"\ncolors = \"light\"\nlanguage = \"fr\"\nmouse = false\n").unwrap();
        assert_eq!((c.look, c.colors, c.language, c.mouse), (Look::Ascii, Colors::Light, Language::French, false));
        let back = Config::from_toml(&c.to_toml()).unwrap();
        assert_eq!(back, c, "written then read back identically");
        let e = Config::from_toml("[interface]\ncolors = \"purple\"\n").unwrap_err().to_string();
        assert!(e.contains("unknown colors \"purple\"") && e.contains("\"light\""), "{e}");
        let legacy = Config::from_toml("[interface]\ncolors = \"terminal\"\n").unwrap();
        assert_eq!((legacy.colors, legacy.terminal_theme), (Colors::Auto, true), "0.12 files keep their choice");
        assert!(!Config::from_toml("").unwrap().terminal_theme, "the cds palette by default");
        let t = Config::from_toml("[interface]\nterminal_theme = true\ncolors = \"none\"\n").unwrap();
        assert!(Config::from_toml(&t.to_toml()).unwrap().terminal_theme, "written and read back");
        assert_eq!(Config::defaults().controller_nav, ControllerNav::Off, "off by default");
        let nav = Config::from_toml("[interface]\ncontroller_nav = \"buttons\"\n").unwrap();
        assert_eq!(Config::from_toml(&nav.to_toml()).unwrap().controller_nav, ControllerNav::Buttons, "written and read back");
        assert!(Config::from_toml("[interface]\ncontroller_nav = \"yes\"\n").unwrap_err().to_string().contains("\"all\""));
        let e = Config::from_toml("[interface]\nlanguage = \"de\"\n").unwrap_err().to_string();
        assert!(e.contains("\"en\", \"fr\""), "{e}");
    }

    use super::*;

    #[test]
    fn defaults_are_valid_active_and_conflict_free() {
        let c = Config::defaults();
        assert_eq!(c.mode, Mode::Active, "turnkey: actions run by default");
        assert_eq!(c.engine, EngineConfig::default());
        assert_eq!(c.emergency, (Target::Key(0x13a), Target::Key(0x13b)));
        assert!(c.ignore_virtual);
        assert_eq!(c.cycle, Cycle::Monitor);
        assert_eq!(
            c.shortcuts,
            vec![
                Shortcut { gesture: GestureSpec::Double(Target::Key(0x13e)), action: Action::NextWorkspace, enabled: true },
                Shortcut { gesture: GestureSpec::Double(Target::Key(0x13d)), action: Action::PreviousWorkspace, enabled: true },
                Shortcut { gesture: GestureSpec::Single(Target::Key(167)), action: Action::LastWorkspace, enabled: true },
            ]
        );
        let issues = gestures::find_issues(&c.bindings(), Some(c.emergency_ids()));
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn empty_file_has_no_shortcut() {
        let c = Config::from_toml("").unwrap();
        assert_eq!(c.mode, Mode::Active);
        assert!(c.shortcuts.is_empty());
    }

    #[test]
    fn combo_number_and_trigger() {
        let c = Config::from_toml(
            r#"
            [[shortcuts]]
            gesture = "combo"
            hold = "BTN_SELECT"
            button = "BTN_THUMBR"
            action = "workspace"
            number = 3
            [[shortcuts]]
            gesture = "double_click"
            button = "ABS_RZ"
            action = "last_workspace"
            "#,
        )
        .unwrap();
        assert_eq!(c.shortcuts[0].gesture, GestureSpec::Combo { hold: Target::Key(0x13a), button: Target::Key(0x13e) });
        assert_eq!(c.shortcuts[0].action, Action::Workspace(3));
        assert_eq!(c.trigger_axes(), vec![5]);
        assert_eq!(c.bindings()[1].id, BindingId(1));
    }

    fn error_of(text: &str) -> String {
        Config::from_toml(text).unwrap_err().to_string()
    }

    #[test]
    fn unknown_button_is_rejected_with_index() {
        let e = error_of("[[shortcuts]]\ngesture = \"double_click\"\nbutton = \"BTN_THUMBR\"\naction = \"next_workspace\"\n[[shortcuts]]\ngesture = \"double_click\"\nbutton = \"R3\"\naction = \"next_workspace\"\n");
        assert!(e.contains("shortcut #2") && e.contains("\"R3\""), "{e}");
    }

    #[test]
    fn invalid_values_are_rejected_in_english() {
        assert!(error_of("[gestures]\ndouble_click_ms = 2000").contains("out of range"));
        assert!(error_of("[emergency]\nbuttons = [\"BTN_SELECT\"]").contains("exactly two"));
        let d = Config::defaults();
        assert!(d.emergency_enabled && d.emergency_notify && d.emergency_combo().is_some(), "on, with a notification, by default");
        let off = Config::from_toml("[emergency]\nenabled = false\nnotify = false\nbuttons = [\"BTN_THUMBL\", \"BTN_THUMBR\"]\n").unwrap();
        assert!(!off.emergency_enabled && !off.emergency_notify && off.emergency_combo().is_none());
        let back = Config::from_toml(&off.to_toml()).unwrap();
        assert_eq!((back.emergency_enabled, back.emergency_notify, back.emergency), (false, false, off.emergency), "written and read back");
        let (_, engine, notes) = off.engine_for(&[0x13d], &[], |_| None);
        assert!(notes.iter().all(|n| !n.contains("emergency")), "no warning about a combo that is off: {notes:?}");
        drop(engine);
        assert!(error_of("[emergency]\nbuttons = [\"BTN_SELECT\", \"BTN_SELECT\"]").contains("different"));
        assert!(error_of("[controllers]\nonly = [\"xbox\"]").contains("vid:pid"));
        assert!(error_of("[workspaces]\ncycle = \"everywhere\"").contains("unknown cycle"));
        assert!(
            error_of("[[shortcuts]]\ngesture = \"triple\"\nbutton = \"BTN_A\"\naction = \"next_workspace\"").contains("unknown gesture")
        );
        assert!(error_of("[[shortcuts]]\ngesture = \"combo\"\nbutton = \"BTN_A\"\naction = \"next_workspace\"").contains("hold"));
        assert!(
            error_of("[[shortcuts]]\ngesture = \"double_click\"\nbutton = \"BTN_A\"\naction = \"workspace\"").contains("needs a number")
        );
        assert!(error_of("[[shortcuts]]\ngesture = \"double_click\"\nbutton = \"BTN_A\"\naction = \"workspace\"\nnumber = 0")
            .contains("out of range"));
        assert!(error_of("[[shortcuts]]\ngesture = \"double_click\"\nbutton = \"BTN_A\"\naction = \"fly\"").contains("unknown action"));
        assert!(error_of("typo = 1").contains("unreadable"));
    }

    #[test]
    fn legacy_french_file_is_recognised() {
        assert!(is_legacy_french("mode = \"test\"\n[[raccourcis]]\ngeste = \"double_clic\""));
        assert!(!is_legacy_french(DEFAULT_TOML));
        assert!(Config::from_toml("mode = \"actif\"\n[gestes]\n").is_err(), "the old format is not silently accepted");
    }

    #[test]
    fn action_names() {
        assert_eq!(Action::parse("next_workspace", None), Ok(Action::NextWorkspace));
        assert_eq!(Action::parse("workspace", Some(4)), Ok(Action::Workspace(4)));
        assert!(Action::parse("next_workspace", Some(2)).is_err());
    }

    #[test]
    fn device_filtering() {
        let mut c = Config::from_toml("").unwrap();
        assert!(c.allows_device(0x045e, 0x0b12, false));
        assert!(!c.allows_device(0x045e, 0x0b12, true), "virtual pad ignored");
        c.only = vec![(0x045e, 0x0b12)];
        assert!(!c.allows_device(0x045e, 0x028e, false));
        let c = Config::from_toml("[controllers]\nonly = [\"045e:028e\"]\nignore_virtual = false").unwrap();
        assert_eq!(c.only, vec![(0x045e, 0x028e)]);
        assert!(c.allows_device(0x045e, 0x028e, true));
    }

    #[test]
    fn game_exposure_messages() {
        assert!(Target::Key(0x13e).game_exposure().contains("ALSO"));
        assert!(Target::Key(167).game_exposure().contains("rarely"));
        assert!(Target::Key(0x2c4).game_exposure().contains("extra"));
    }

    #[test]
    fn to_toml_round_trips() {
        let mut c = Config::defaults();
        c.cycle = Cycle::All;
        c.look = Look::Square;
        c.autosave = true;
        c.windows_focus_assist = true;
        c.windows_input = WindowsInput::RawInput;
        c.updates = UpdateMode::Auto;
        c.only = vec![(0x045e, 0x0b12)];
        c.ignore_virtual = false;
        c.engine.double_click_window_ms = 350;
        c.shortcuts.push(Shortcut {
            gesture: GestureSpec::Combo { hold: Target::Key(0x13a), button: Target::Axis(5) },
            action: Action::Workspace(7),
            enabled: true,
        });
        let text = c.to_toml();
        assert_eq!(Config::from_toml(&text).unwrap(), c, "{text}");
        assert_eq!(Config::from_toml(&Config::defaults().to_toml()).unwrap(), Config::defaults());
        assert!(!is_legacy_french(&text));
    }

    #[test]
    fn load_and_save() {
        let dir = std::env::temp_dir().join(format!("cds-config-io-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("sub/config.toml");
        assert_eq!(load(&path).unwrap().config, Config::platform_defaults());
        assert!(!path.exists());
        let mut c = Config::defaults();
        c.cycle = Cycle::All;
        save(&c, &path).unwrap();
        assert_eq!(load(&path).unwrap().config, c);
        c.cycle = Cycle::Monitor;
        save(&c, &path).unwrap();
        assert!(path.with_extension("toml.bak").exists());
        std::fs::write(&path, "mode = \"actif\"\n[[raccourcis]]\n").unwrap();
        let l = load(&path).unwrap();
        assert!(l.note.unwrap().contains("old configuration"));
        assert!(dir.join("sub/config.toml.old-french").exists());
        std::fs::write(&path, "[workspaces]\ncycle = \"x\"").unwrap();
        assert!(load(&path).unwrap_err().contains("not applied"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn text_fields_are_validated() {
        let app = |field: &str| format!("[[apps]]\nname = \"A\"\nclass = \"a\"\n{field}\n");
        let e = Config::from_toml(&app("launch = \"discord\\ndispatch exit\"")).unwrap_err().to_string();
        assert!(e.contains("control character"), "{e}");
        let long = "x".repeat(MAX_LAUNCH + 1);
        assert!(Config::from_toml(&app(&format!("launch = \"{long}\""))).unwrap_err().to_string().contains("too long"));
        assert!(Config::from_toml(&app("launch = \"  \"")).unwrap().apps[0].launch.is_none(), "blank launch = none");
        let many: String = (0..=MAX_APPS).map(|i| format!("[[apps]]\nname = \"A{i}\"\nclass = \"a\"\n")).collect();
        assert!(Config::from_toml(&many).unwrap_err().to_string().contains("too many"));
    }

    #[test]
    fn oversized_file_is_refused() {
        let dir = std::env::temp_dir().join(format!("cds-config-big-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "#".repeat(MAX_CONFIG_BYTES as usize + 1)).unwrap();
        assert!(load(&path).unwrap_err().contains("too large"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn windows_defaults_only_use_what_windows_can_do() {
        let c = Config::platform_defaults();
        if cfg!(windows) {
            assert_eq!(c.shortcuts.len(), 1);
            assert_eq!(c.shortcuts[0].action, Action::BackToGame);
        } else {
            assert_eq!(c, Config::defaults());
        }
        assert_eq!(Config::from_toml(&c.to_toml()).unwrap(), c, "round trip");
    }

    #[test]
    fn disabled_shortcuts_and_apps_are_kept_but_inactive() {
        let mut c = with_apps();
        c.shortcuts.push(Shortcut { gesture: GestureSpec::Single(Target::Key(0x130)), action: Action::FocusApp(0), enabled: true });
        let n = c.shortcuts.len();
        c.shortcuts[0].enabled = false;
        assert!(c.bindings().iter().all(|b| b.id.0 != 0), "disabled shortcut not given to the engine");
        c.apps[0].enabled = false;
        assert!(c.bindings().iter().all(|b| b.id.0 as usize != n - 1), "shortcut of a disabled app not given to the engine");
        let text = c.to_toml();
        assert_eq!(text.matches("enabled = false").count(), 2);
        let back = Config::from_toml(&text).unwrap();
        assert_eq!(back, c, "round trip keeps the disabled state");
        assert!(!back.shortcuts[0].enabled && !back.apps[0].enabled);
    }

    fn with_apps() -> Config {
        Config::from_toml(
            r#"
            [[apps]]
            name = "Discord"
            class = "discord"
            launch = "discord --start-minimized"
            [[apps]]
            name = "Browser"
            class = "chromium*"
            if_focused = "stay"
            [[shortcuts]]
            gesture = "double_click"
            button = "BTN_THUMBR"
            action = "focus_app"
            app = "discord"
            [[shortcuts]]
            gesture = "combo"
            hold = "BTN_SELECT"
            button = "BTN_THUMBR"
            action = "focus_app"
            app = "Browser"
            [[shortcuts]]
            gesture = "double_click"
            button = "BTN_THUMBL"
            action = "back_to_game"
            "#,
        )
        .unwrap()
    }

    #[test]
    fn apps_and_focus_shortcuts() {
        let c = with_apps();
        assert_eq!(c.apps.len(), 2);
        assert_eq!(c.apps[0].launch.as_deref(), Some("discord --start-minimized"));
        assert_eq!(c.apps[1].if_focused, IfFocused::Stay);
        assert_eq!(c.shortcuts[0].action, Action::FocusApp(0), "app names are case-insensitive");
        assert_eq!(c.shortcuts[1].action, Action::FocusApp(1));
        assert_eq!(c.shortcuts[2].action, Action::BackToGame);
        assert_eq!(c.describe_action(&c.shortcuts[1].action), "show Browser");
        assert_eq!(Config::from_toml(&c.to_toml()).unwrap(), c);
    }

    #[test]
    fn class_matching() {
        let c = with_apps();
        assert!(c.apps[0].matches("discord") && c.apps[0].matches("Discord"));
        assert!(!c.apps[0].matches("discord-canary"));
        assert!(c.apps[1].matches("chromium-browser") && c.apps[1].matches("Chromium"));
        assert!(!c.apps[1].matches("firefox"));
    }

    #[test]
    fn app_errors() {
        assert!(error_of("[[shortcuts]]\ngesture = \"double_click\"\nbutton = \"BTN_A\"\naction = \"focus_app\"").contains("needs app"));
        assert!(error_of("[[shortcuts]]\ngesture = \"double_click\"\nbutton = \"BTN_A\"\naction = \"focus_app\"\napp = \"Steam\"")
            .contains("unknown app"));
        assert!(error_of("[[apps]]\nname = \"A\"\nclass = \"a\"\n[[apps]]\nname = \"a\"\nclass = \"b\"").contains("two apps"));
        assert!(error_of("[[apps]]\nname = \"\"\nclass = \"a\"").contains("must not be empty"));
        assert!(error_of("[[apps]]\nname = \"A\"\nclass = \"a\"\nif_focused = \"maybe\"").contains("if_focused"));
        assert!(error_of("[[shortcuts]]\ngesture = \"double_click\"\nbutton = \"BTN_A\"\naction = \"next_workspace\"\napp = \"X\"")
            .contains("only used with"));
    }

    #[test]
    fn removing_an_app_removes_its_shortcuts_and_shifts_indices() {
        let mut c = with_apps();
        assert_eq!(c.remove_app(0), 1);
        assert_eq!(c.apps.len(), 1);
        assert_eq!(c.shortcuts[0].action, Action::FocusApp(0), "Browser moved from #1 to #0");
        assert_eq!(c.shortcuts[1].action, Action::BackToGame);
        assert_eq!(Config::from_toml(&c.to_toml()).unwrap(), c);
        assert_eq!(c.remove_app(9), 0);
    }

    #[test]
    fn special_characters_survive_saving() {
        let mut c = Config::defaults();
        c.apps.push(AppSpec {
            name: "My \"App\"".into(),
            class: "my\\app".into(),
            launch: Some("sh -c 'echo \"hi\"'".into()),
            if_focused: IfFocused::Back,
            enabled: true,
        });
        assert_eq!(Config::from_toml(&c.to_toml()).unwrap(), c);
    }

    #[test]
    #[cfg(unix)]
    fn config_path() {
        assert_eq!(
            default_path(None, Some(Path::new("/home/a"))),
            Some(PathBuf::from("/home/a/.config/controller-desktop-switcher/config.toml"))
        );
        assert_eq!(
            default_path(Some(Path::new("/x")), Some(Path::new("/home/a"))),
            Some(PathBuf::from("/x/controller-desktop-switcher/config.toml"))
        );
        assert_eq!(default_path(Some(Path::new("relatif")), None), None);
    }

    #[test]
    fn windows_input_and_updates() {
        let c = Config::from_toml("[windows]\ninput = \"rawinput\"\n[updates]\nmode = \"auto\"\n").unwrap();
        assert_eq!(c.windows_input, WindowsInput::RawInput);
        assert_eq!(c.updates, UpdateMode::Auto);
        let d = Config::defaults();
        assert_eq!((d.windows_input, d.updates), (WindowsInput::XInput, UpdateMode::Off), "off by default");
        let legacy = Config::from_toml("[updates]\nauto = true\n").unwrap();
        assert_eq!(legacy.updates, UpdateMode::Ask, "0.11.0 files keep working");
        assert_eq!(Config::from_toml("[updates]\nmode = \"ask\"\n").unwrap().update_channel, UpdateChannel::Stable, "releases by default");
        let dev = Config::from_toml("[updates]\nchannel = \"dev\"\n").unwrap();
        assert_eq!(dev.update_channel, UpdateChannel::Dev);
        assert_eq!(Config::from_toml(&dev.to_toml()).unwrap().update_channel, UpdateChannel::Dev, "written and read back");
        let e = Config::from_toml("[updates]\nchannel = \"nightly\"\n").unwrap_err().to_string();
        assert!(e.contains("[updates]: unknown channel \"nightly\"") && e.contains("\"stable\", \"dev\""), "{e}");
        let e = Config::from_toml("[updates]\nmode = \"daily\"\n").unwrap_err().to_string();
        assert!(e.contains("off") && e.contains("ask") && e.contains("auto"), "{e}");
        assert_eq!(UpdateMode::Off.step(1), UpdateMode::Ask);
        assert_eq!(UpdateMode::Off.step(-1), UpdateMode::Auto, "wraps around");
        assert_eq!(UpdateMode::Auto.step(1), UpdateMode::Off);
        let e = Config::from_toml("[windows]\ninput = \"dinput\"\n").unwrap_err().to_string();
        assert!(e.contains("xinput") && e.contains("rawinput"), "{e}");
    }
}
