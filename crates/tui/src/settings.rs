//! Réglages de l'onglet Settings : sections, textes courts, choix séparés.
//!
//! Seuls les réglages utiles sur le système en cours sont listés : rien de propre à
//! Windows sous Linux, rien de propre à Linux (Hyprland) sous Windows. Les valeurs de
//! l'autre système restent dans le fichier (une configuration copiée d'un système à
//! l'autre est conservée telle quelle), elles ne sont simplement ni montrées ni utilisées.

use config::{Colors as ColorChoice, Config, Cycle, Look as LookStyle, UpdateMode, WindowsInput};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Interface,
    General,
    Controller,
    Behavior,
    Linux,
    Windows,
    About,
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Section::Interface => "Interface",
            Section::General => "General",
            Section::Controller => "Controller",
            Section::Behavior => "Behavior",
            Section::Linux => "Linux (Hyprland)",
            Section::Windows => "Windows",
            Section::About => "About",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Colors,
    Look,
    Mouse,
    Autosave,
    Updates,
    DoubleClick,
    EmergencyHold,
    Cooldown,
    RateLimit,
    Workspaces,
    SteamCopies,
    ControllerInput,
    FocusAssist,
    About,
}

/// Une possibilité d'un réglage à choix, avec sa phrase d'explication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub label: &'static str,
    pub text: &'static str,
}

/// Nature d'un réglage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Choices(Vec<Choice>),
    /// Nombre entier, réglé par pas ; `unit` est affichée après la valeur.
    Number {
        min: u64,
        max: u64,
        step: u64,
        unit: Unit,
    },
    /// Informations seulement (About).
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Ms,
    /// Stocké en millisecondes, affiché en secondes.
    Seconds,
    PerMinute,
}

impl Unit {
    pub fn format(self, value: u64) -> String {
        match self {
            Unit::Ms => format!("{value} ms"),
            Unit::Seconds => format!("{:.1} s", value as f64 / 1000.0),
            Unit::PerMinute => format!("{value} per minute"),
        }
    }
}

const fn choice(label: &'static str, text: &'static str) -> Choice {
    Choice { label, text }
}

/// Réglages listés, dans l'ordre d'affichage, pour ce système.
pub fn visible(windows: bool) -> Vec<Setting> {
    use Setting::*;
    let mut list = vec![Colors, Look, Mouse, Autosave, Updates, DoubleClick, EmergencyHold, Cooldown, RateLimit];
    if windows {
        list.extend([ControllerInput, FocusAssist]);
    } else {
        list.extend([Workspaces, SteamCopies]);
    }
    list.push(About);
    list
}

impl Setting {
    pub fn section(self) -> Section {
        use Setting::*;
        match self {
            Colors | Look | Mouse => Section::Interface,
            Autosave | Updates => Section::General,
            DoubleClick | EmergencyHold => Section::Controller,
            Cooldown | RateLimit => Section::Behavior,
            Workspaces | SteamCopies => Section::Linux,
            ControllerInput | FocusAssist => Section::Windows,
            About => Section::About,
        }
    }

    pub fn title(self) -> &'static str {
        use Setting::*;
        match self {
            Colors => "Colors",
            Look => "Look",
            Mouse => "Mouse",
            Autosave => "Autosave",
            Updates => "Automatic updates",
            DoubleClick => "Double-click speed",
            EmergencyHold => "Emergency switch",
            Cooldown => "Pause between actions",
            RateLimit => "Safety limit",
            Workspaces => "Workspace switching",
            SteamCopies => "Steam virtual controllers",
            ControllerInput => "Controller reading",
            FocusAssist => "Focus assist",
            About => "Version and help",
        }
    }

    /// Une phrase : ce que fait le réglage.
    pub fn summary(self) -> &'static str {
        use Setting::*;
        match self {
            Colors => "Colors of cds, adapted to your terminal.",
            Look => "How cds draws its panels and symbols.",
            Mouse => "Click, double-click and scroll in cds.",
            Autosave => "Saves and applies your changes without pressing s.",
            Updates => "Checks for new versions and installs them according to your preference.",
            DoubleClick => "Longest pause between the two presses of a double click.",
            EmergencyHold => "How long to hold the emergency combo to turn every shortcut off or back on.",
            Cooldown => "Shortest time between two actions, so one burst of presses acts only once.",
            RateLimit => "Shortcuts pause if more actions than this happen in one minute.",
            Workspaces => "Which workspaces \"next\" and \"previous\" go through.",
            SteamCopies => "What to do with the copies of your controller made by Steam Input.",
            ControllerInput => "How cds reads your controller.",
            FocusAssist => "Helps when Windows refuses to bring an app to the front.",
            About => "Version, system, updates, documentation and diagnostics.",
        }
    }

    /// Explication supplémentaire, affichée seulement sur demande (touche i).
    pub fn more(self) -> Option<&'static str> {
        use Setting::*;
        match self {
            Colors => Some("Auto asks your terminal whether its background is light or dark. If colors look wrong, choose Dark or Light."),
            Look => Some("Rounded needs a Nerd Font in your terminal. If you see boxes or question marks, choose Square, or ASCII."),
            Mouse => Some("With the mouse on, most terminals still select text while you hold Shift."),
            Autosave => Some("Never in the middle of a form, a question or a value being adjusted. q saves and quits."),
            Updates => Some("New versions are new commits on main, fetched with git in your clone. Check now: cds update --check."),
            DoubleClick => Some("Raise it if double clicks are missed. Lower it if a single press on the same button feels slow."),
            EmergencyHold => Some("The combo is View + Menu unless you changed it in the configuration file."),
            Cooldown => Some("0 turns the pause off."),
            RateLimit => Some("Protects against a stuck button or a loop. Hold the emergency combo to turn shortcuts back on."),
            SteamCopies => Some("Steam Input copies your controller; reading both makes one press act twice."),
            ControllerInput => Some("Test it: cds-probe background-check (add --rawinput to try Raw Input)."),
            FocusAssist => Some("It briefly attaches to the input of the window in front, and is skipped if that window does not respond."),
            Workspaces | About => None,
        }
    }

    pub fn kind(self) -> Kind {
        use Setting::*;
        match self {
            Colors => Kind::Choices(vec![
                choice("Auto", "Follows your terminal: light or dark background, number of colors."),
                choice("Dark", "Colors made for a dark background."),
                choice("Light", "Colors made for a light background."),
                choice("Terminal", "The 16 colors of your terminal theme."),
                choice("None", "No colors: bold and reversed text only."),
            ]),
            Look => Kind::Choices(vec![
                choice("Auto", "Rounded if your terminal font allows it, square otherwise."),
                choice("Rounded", "Rounded corners and badges."),
                choice("Square", "Plain corners; works with most fonts."),
                choice("ASCII", "Letters and + - | only, for terminals that show boxes."),
            ]),
            Mouse => Kind::Choices(vec![
                choice("On", "Click tabs, rows, values and buttons; scroll with the wheel."),
                choice("Off", "Keyboard only; the terminal keeps its own text selection."),
            ]),
            Autosave => Kind::Choices(vec![
                choice("Off", "Changes wait until you press s."),
                choice("On", "Saved and applied 1 second after your last change."),
            ]),
            Updates => Kind::Choices(vec![
                choice("Off", "Never install updates automatically."),
                choice("Ask", "Ask for confirmation before installing each update."),
                if cfg!(windows) {
                    choice("Auto", "Check at sign-in and install silently in the background.")
                } else {
                    choice("Auto", "Check when cds opens and install. Your password may be requested.")
                },
            ]),
            DoubleClick => Kind::Number { min: 150, max: 600, step: 25, unit: Unit::Ms },
            EmergencyHold => Kind::Number { min: 1000, max: 10_000, step: 500, unit: Unit::Seconds },
            Cooldown => Kind::Number { min: 0, max: 3000, step: 100, unit: Unit::Ms },
            RateLimit => Kind::Number { min: 5, max: 60, step: 5, unit: Unit::PerMinute },
            Workspaces => Kind::Choices(vec![
                choice("Current screen", "Only the workspaces of the screen you are on."),
                choice("All screens", "Every workspace, on every screen."),
            ]),
            SteamCopies => Kind::Choices(vec![
                choice("Ignore", "Recommended: one press, one action."),
                choice("Use", "Read them too, only if your real controller is not seen."),
            ]),
            ControllerInput => Kind::Choices(vec![
                choice("XInput", "Xbox and compatible controllers. Recommended."),
                choice("Raw Input", "PlayStation and other controllers, or if XInput fails in the background."),
            ]),
            FocusAssist => Kind::Choices(vec![
                choice("Off", "Respect Windows' focus protection. Recommended."),
                choice("On", "Work around it when the app's taskbar button only blinks."),
            ]),
            About => Kind::Info,
        }
    }

    /// Position du choix en cours (réglages à choix).
    pub fn choice_index(self, cfg: &Config) -> usize {
        use Setting::*;
        match self {
            Colors => ColorChoice::ALL.iter().position(|c| *c == cfg.colors).unwrap_or(0),
            Look => LookStyle::ALL.iter().position(|l| *l == cfg.look).unwrap_or(0),
            Mouse => usize::from(!cfg.mouse),
            Autosave => usize::from(cfg.autosave),
            Updates => match cfg.updates {
                UpdateMode::Off => 0,
                UpdateMode::Ask => 1,
                UpdateMode::Auto => 2,
            },
            Workspaces => match cfg.cycle {
                Cycle::Monitor => 0,
                Cycle::All => 1,
            },
            SteamCopies => usize::from(!cfg.ignore_virtual),
            ControllerInput => match cfg.windows_input {
                WindowsInput::XInput => 0,
                WindowsInput::RawInput => 1,
            },
            FocusAssist => usize::from(cfg.windows_focus_assist),
            _ => 0,
        }
    }

    /// Prend directement le choix n° `index` (clic sur une possibilité) ; ignoré hors limites.
    pub fn choose(self, cfg: &mut Config, index: usize) {
        if let Kind::Choices(choices) = self.kind() {
            if index < choices.len() {
                self.set_choice(cfg, index);
            }
        }
    }

    fn set_choice(self, cfg: &mut Config, index: usize) {
        use Setting::*;
        match self {
            Colors => cfg.colors = ColorChoice::ALL[index],
            Look => cfg.look = LookStyle::ALL[index],
            Mouse => cfg.mouse = index == 0,
            Autosave => cfg.autosave = index == 1,
            Updates => cfg.updates = UpdateMode::ALL[index],
            Workspaces => cfg.cycle = [Cycle::Monitor, Cycle::All][index],
            SteamCopies => cfg.ignore_virtual = index == 0,
            ControllerInput => cfg.windows_input = [WindowsInput::XInput, WindowsInput::RawInput][index],
            FocusAssist => cfg.windows_focus_assist = index == 1,
            _ => {}
        }
    }

    /// Valeur des réglages numériques.
    pub fn number(self, cfg: &Config) -> u64 {
        let e = &cfg.engine;
        match self {
            Setting::DoubleClick => e.double_click_window_ms,
            Setting::EmergencyHold => e.emergency_hold_ms,
            Setting::Cooldown => e.cooldown_ms,
            Setting::RateLimit => u64::from(e.max_actions_per_minute),
            _ => 0,
        }
    }

    fn set_number(self, cfg: &mut Config, value: u64) {
        let e = &mut cfg.engine;
        match self {
            Setting::DoubleClick => e.double_click_window_ms = value,
            Setting::EmergencyHold => e.emergency_hold_ms = value,
            Setting::Cooldown => e.cooldown_ms = value,
            Setting::RateLimit => e.max_actions_per_minute = u32::try_from(value).unwrap_or(u32::MAX),
            _ => {}
        }
    }

    /// Change la valeur d'un cran : choix suivant / précédent (en boucle), nombre ± un pas (borné).
    pub fn adjust(self, cfg: &mut Config, delta: i64) {
        match self.kind() {
            Kind::Choices(choices) => {
                let n = choices.len() as i64;
                let next = (self.choice_index(cfg) as i64 + delta).rem_euclid(n);
                self.set_choice(cfg, next as usize);
            }
            Kind::Number { min, max, step, .. } => {
                let v = self.number(cfg) as i64 + delta * step as i64;
                self.set_number(cfg, v.clamp(min as i64, max as i64) as u64);
            }
            Kind::Info => {}
        }
    }

    /// Valeur courte affichée dans la liste.
    pub fn value_text(self, cfg: &Config) -> String {
        match self.kind() {
            Kind::Choices(choices) => choices[self.choice_index(cfg)].label.to_string(),
            Kind::Number { unit, .. } => unit.format(self.number(cfg)),
            Kind::Info => format!("v{}", env!("CARGO_PKG_VERSION")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_platform_only_lists_its_own_settings() {
        let linux = visible(false);
        assert!(linux.contains(&Setting::Workspaces) && linux.contains(&Setting::SteamCopies));
        assert!(!linux.contains(&Setting::ControllerInput) && !linux.contains(&Setting::FocusAssist));
        let windows = visible(true);
        assert!(windows.contains(&Setting::ControllerInput) && windows.contains(&Setting::FocusAssist));
        assert!(!windows.contains(&Setting::Workspaces) && !windows.contains(&Setting::SteamCopies));
        for list in [linux, windows] {
            assert_eq!(list.last(), Some(&Setting::About));
            // Sections groupées, jamais entremêlées.
            let sections: Vec<Section> = list.iter().map(|s| s.section()).collect();
            let mut seen = Vec::new();
            for s in sections {
                if seen.last() != Some(&s) {
                    assert!(!seen.contains(&s), "section {s:?} split in two");
                    seen.push(s);
                }
            }
        }
    }

    #[test]
    fn texts_stay_short() {
        for s in visible(false).into_iter().chain(visible(true)) {
            assert!(s.summary().len() <= 90, "{s:?}: summary too long");
            if let Kind::Choices(choices) = s.kind() {
                for c in choices {
                    assert!(c.label.len() <= 15 && c.text.len() <= 80, "{s:?}/{}: too long", c.label);
                }
            }
            if let Some(more) = s.more() {
                assert!(more.len() <= 130, "{s:?}: details too long");
            }
        }
    }

    #[test]
    fn choices_cycle_and_numbers_stay_in_bounds() {
        let mut cfg = Config::defaults();
        assert_eq!(Setting::Updates.value_text(&cfg), "Off");
        Setting::Updates.adjust(&mut cfg, 1);
        assert_eq!((cfg.updates, Setting::Updates.value_text(&cfg).as_str()), (UpdateMode::Ask, "Ask"));
        Setting::Updates.adjust(&mut cfg, 2);
        assert_eq!(cfg.updates, UpdateMode::Off, "wraps around");
        Setting::SteamCopies.adjust(&mut cfg, 1);
        assert!(!cfg.ignore_virtual);
        for _ in 0..50 {
            Setting::DoubleClick.adjust(&mut cfg, 1);
        }
        assert_eq!(cfg.engine.double_click_window_ms, 600);
        for _ in 0..50 {
            Setting::Cooldown.adjust(&mut cfg, -1);
        }
        assert_eq!(cfg.engine.cooldown_ms, 0);
        assert_eq!(Setting::EmergencyHold.value_text(&cfg), "3.0 s");
        assert_eq!(Setting::RateLimit.value_text(&cfg), format!("{} per minute", cfg.engine.max_actions_per_minute));
        let before = cfg.clone();
        Setting::About.adjust(&mut cfg, 1);
        assert_eq!(cfg, before, "About changes nothing");
    }
}
