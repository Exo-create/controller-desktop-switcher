//! Réglages de l'onglet Settings : sections, textes courts, choix séparés.
//!
//! Seuls les réglages utiles sur le système en cours sont listés : rien de propre à
//! Windows sous Linux, rien de propre à Linux (Hyprland) sous Windows. Les valeurs de
//! l'autre système restent dans le fichier (une configuration copiée d'un système à
//! l'autre est conservée telle quelle), elles ne sont simplement ni montrées ni utilisées.

use config::{
    Colors as ColorChoice, Config, Cycle, Language as LanguageChoice, Look as LookStyle, Target, UpdateChannel as Channel, UpdateMode,
    WindowsInput,
};

/// Combinaisons d'urgence proposées (View + Menu par défaut). Une autre paire reste
/// possible dans le fichier de réglages : elle est alors montrée comme « Autre ».
pub const EMERGENCY_PAIRS: [(Target, Target); 3] = [
    (Target::Key(0x13a), Target::Key(0x13b)), // View + Menu
    (Target::Key(0x13d), Target::Key(0x13e)), // L3 + R3
    (Target::Key(0x136), Target::Key(0x137)), // LB + RB
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Interface,
    General,
    Controller,
    Emergency,
    Behavior,
    Linux,
    Windows,
    About,
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Section::Interface => t!("section-interface"),
            Section::General => t!("section-general"),
            Section::Controller => t!("section-controller"),
            Section::Emergency => t!("section-emergency"),
            Section::Behavior => t!("section-behavior"),
            Section::Linux => t!("section-linux"),
            Section::Windows => t!("section-windows"),
            Section::About => t!("section-about"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Language,
    Colors,
    TerminalTheme,
    Look,
    Mouse,
    ControllerNav,
    Autosave,
    Updates,
    UpdateChannel,
    DoubleClick,
    EmergencyEnabled,
    EmergencyButtons,
    EmergencyHold,
    EmergencyNotify,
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
            Unit::Seconds => format!("{} s", crate::i18n::decimal(value as f64 / 1000.0, 1)),
            Unit::PerMinute => t!("unit-per-minute", n = value),
        }
    }
}

const fn choice(label: &'static str, text: &'static str) -> Choice {
    Choice { label, text }
}

/// Réglages listés, dans l'ordre d'affichage, pour ce système.
pub fn visible(windows: bool) -> Vec<Setting> {
    use Setting::*;
    let mut list = vec![Language, Colors, TerminalTheme, Look, Mouse, ControllerNav, Autosave, Updates, UpdateChannel, DoubleClick];
    list.extend([EmergencyEnabled, EmergencyButtons, EmergencyHold, EmergencyNotify, Cooldown, RateLimit]);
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
            Language | Colors | TerminalTheme | Look | Mouse | ControllerNav => Section::Interface,
            Autosave | Updates | UpdateChannel => Section::General,
            DoubleClick => Section::Controller,
            EmergencyEnabled | EmergencyButtons | EmergencyHold | EmergencyNotify => Section::Emergency,
            Cooldown | RateLimit => Section::Behavior,
            Workspaces | SteamCopies => Section::Linux,
            ControllerInput | FocusAssist => Section::Windows,
            About => Section::About,
        }
    }

    pub fn title(self) -> &'static str {
        use Setting::*;
        match self {
            Language => t!("setting-language"),
            Colors => t!("setting-colors"),
            Look => t!("setting-look"),
            TerminalTheme => t!("setting-terminal-theme"),
            ControllerNav => t!("setting-controller-nav"),
            Mouse => t!("setting-mouse"),
            Autosave => t!("setting-autosave"),
            Updates => t!("setting-updates"),
            UpdateChannel => t!("setting-update-channel"),
            DoubleClick => t!("setting-double-click"),
            EmergencyEnabled => t!("setting-emergency-enabled"),
            EmergencyButtons => t!("setting-emergency-buttons"),
            EmergencyHold => t!("setting-emergency"),
            EmergencyNotify => t!("setting-emergency-notify"),
            Cooldown => t!("setting-cooldown"),
            RateLimit => t!("setting-rate-limit"),
            Workspaces => t!("setting-workspaces"),
            SteamCopies => t!("setting-steam-copies"),
            ControllerInput => t!("setting-controller-input"),
            FocusAssist => t!("setting-focus-assist"),
            About => t!("setting-about"),
        }
    }

    /// Une phrase : ce que fait le réglage.
    pub fn summary(self) -> &'static str {
        use Setting::*;
        match self {
            Language => t!("setting-language-summary"),
            Colors => t!("setting-colors-summary"),
            Look => t!("setting-look-summary"),
            TerminalTheme => t!("setting-terminal-theme-summary"),
            ControllerNav => t!("setting-controller-nav-summary"),
            Mouse => t!("setting-mouse-summary"),
            Autosave => t!("setting-autosave-summary"),
            Updates => t!("setting-updates-summary"),
            UpdateChannel => t!("setting-update-channel-summary"),
            DoubleClick => t!("setting-double-click-summary"),
            EmergencyEnabled => t!("setting-emergency-enabled-summary"),
            EmergencyButtons => t!("setting-emergency-buttons-summary"),
            EmergencyHold => t!("setting-emergency-summary"),
            EmergencyNotify => t!("setting-emergency-notify-summary"),
            Cooldown => t!("setting-cooldown-summary"),
            RateLimit => t!("setting-rate-limit-summary"),
            Workspaces => t!("setting-workspaces-summary"),
            SteamCopies => t!("setting-steam-copies-summary"),
            ControllerInput => t!("setting-controller-input-summary"),
            FocusAssist => t!("setting-focus-assist-summary"),
            About => t!("setting-about-summary"),
        }
    }

    /// Explication supplémentaire, affichée seulement sur demande (touche i).
    pub fn more(self) -> Option<&'static str> {
        use Setting::*;
        Some(match self {
            Language => t!("setting-language-more"),
            Colors => t!("setting-colors-more"),
            Look => t!("setting-look-more"),
            TerminalTheme => t!("setting-terminal-theme-more"),
            ControllerNav => t!("setting-controller-nav-more"),
            Mouse => t!("setting-mouse-more"),
            Autosave => t!("setting-autosave-more"),
            Updates => t!("setting-updates-more"),
            UpdateChannel => t!("setting-update-channel-more"),
            DoubleClick => t!("setting-double-click-more"),
            EmergencyEnabled => t!("setting-emergency-enabled-more"),
            EmergencyButtons => t!("setting-emergency-buttons-more"),
            EmergencyHold => t!("setting-emergency-more"),
            EmergencyNotify => t!("setting-emergency-notify-more"),
            Cooldown => t!("setting-cooldown-more"),
            RateLimit => t!("setting-rate-limit-more"),
            SteamCopies => t!("setting-steam-copies-more"),
            ControllerInput => t!("setting-controller-input-more"),
            FocusAssist => t!("setting-focus-assist-more"),
            Workspaces | About => return None,
        })
    }

    pub fn kind(self) -> Kind {
        use Setting::*;
        match self {
            // Noms des langues dans leur propre langue : on reconnaît la sienne même sans la lire.
            Language => Kind::Choices(vec![
                choice(t!("choice-auto"), t!("choice-language-auto")),
                choice("English", t!("choice-language-en")),
                choice("Français", t!("choice-language-fr")),
            ]),
            Colors => Kind::Choices(vec![
                choice(t!("choice-auto"), t!("choice-colors-auto")),
                choice(t!("choice-colors-dark"), t!("choice-colors-dark-text")),
                choice(t!("choice-colors-light"), t!("choice-colors-light-text")),
                choice(t!("choice-colors-none"), t!("choice-colors-none-text")),
            ]),
            Look => Kind::Choices(vec![
                choice(t!("choice-auto"), t!("choice-look-auto")),
                choice(t!("choice-look-rounded"), t!("choice-look-rounded-text")),
                choice(t!("choice-look-square"), t!("choice-look-square-text")),
                choice("ASCII", t!("choice-look-ascii-text")),
            ]),
            ControllerNav => Kind::Choices(vec![
                choice(t!("choice-off"), t!("choice-controller-nav-off")),
                choice(t!("choice-controller-nav-buttons"), t!("choice-controller-nav-buttons-text")),
                choice(t!("choice-controller-nav-all"), t!("choice-controller-nav-all-text")),
            ]),
            TerminalTheme => Kind::Choices(vec![
                choice(t!("choice-off"), t!("choice-terminal-theme-off")),
                choice(t!("choice-on"), t!("choice-terminal-theme-on")),
            ]),
            Mouse => Kind::Choices(vec![choice(t!("choice-on"), t!("choice-mouse-on")), choice(t!("choice-off"), t!("choice-mouse-off"))]),
            Autosave => {
                Kind::Choices(vec![choice(t!("choice-off"), t!("choice-autosave-off")), choice(t!("choice-on"), t!("choice-autosave-on"))])
            }
            Updates => Kind::Choices(vec![
                choice(t!("choice-off"), t!("choice-updates-off")),
                choice(t!("choice-updates-ask"), t!("choice-updates-ask-text")),
                if cfg!(windows) {
                    choice(t!("choice-auto"), t!("choice-updates-auto-windows"))
                } else {
                    choice(t!("choice-auto"), t!("choice-updates-auto-linux"))
                },
            ]),
            UpdateChannel => Kind::Choices(vec![
                choice(t!("choice-channel-stable"), t!("choice-channel-stable-text")),
                choice(t!("choice-channel-dev"), t!("choice-channel-dev-text")),
            ]),
            DoubleClick => Kind::Number { min: 150, max: 600, step: 25, unit: Unit::Ms },
            EmergencyEnabled => Kind::Choices(vec![
                choice(t!("choice-on"), t!("choice-emergency-on")),
                choice(t!("choice-off"), t!("choice-emergency-off")),
            ]),
            EmergencyButtons => Kind::Choices(vec![
                choice("View + Menu", t!("choice-emergency-view-menu")),
                choice("L3 + R3", t!("choice-emergency-sticks")),
                choice("LB + RB", t!("choice-emergency-bumpers")),
                choice(t!("choice-emergency-other"), t!("choice-emergency-other-text")),
            ]),
            EmergencyHold => Kind::Number { min: 1000, max: 10_000, step: 500, unit: Unit::Seconds },
            EmergencyNotify => Kind::Choices(vec![
                choice(t!("choice-on"), t!("choice-emergency-notify-on")),
                choice(t!("choice-off"), t!("choice-emergency-notify-off")),
            ]),
            Cooldown => Kind::Number { min: 0, max: 3000, step: 100, unit: Unit::Ms },
            RateLimit => Kind::Number { min: 5, max: 60, step: 5, unit: Unit::PerMinute },
            Workspaces => Kind::Choices(vec![
                choice(t!("choice-workspaces-monitor"), t!("choice-workspaces-monitor-text")),
                choice(t!("choice-workspaces-all"), t!("choice-workspaces-all-text")),
            ]),
            SteamCopies => Kind::Choices(vec![
                choice(t!("choice-steam-ignore"), t!("choice-steam-ignore-text")),
                choice(t!("choice-steam-use"), t!("choice-steam-use-text")),
            ]),
            ControllerInput => {
                Kind::Choices(vec![choice("XInput", t!("choice-input-xinput")), choice("Raw Input", t!("choice-input-rawinput"))])
            }
            FocusAssist => {
                Kind::Choices(vec![choice(t!("choice-off"), t!("choice-focus-off")), choice(t!("choice-on"), t!("choice-focus-on"))])
            }
            About => Kind::Info,
        }
    }

    /// Position du choix en cours (réglages à choix).
    pub fn choice_index(self, cfg: &Config) -> usize {
        use Setting::*;
        match self {
            Language => LanguageChoice::ALL.iter().position(|l| *l == cfg.language).unwrap_or(0),
            Colors => ColorChoice::ALL.iter().position(|c| *c == cfg.colors).unwrap_or(0),
            Look => LookStyle::ALL.iter().position(|l| *l == cfg.look).unwrap_or(0),
            TerminalTheme => usize::from(cfg.terminal_theme),
            ControllerNav => match cfg.controller_nav {
                config::ControllerNav::Off => 0,
                config::ControllerNav::Buttons => 1,
                config::ControllerNav::All => 2,
            },
            Mouse => usize::from(!cfg.mouse),
            EmergencyEnabled => usize::from(!cfg.emergency_enabled),
            EmergencyButtons => {
                let (a, b) = cfg.emergency;
                EMERGENCY_PAIRS.iter().position(|&(x, y)| (x, y) == (a, b) || (y, x) == (a, b)).unwrap_or(EMERGENCY_PAIRS.len())
            }
            EmergencyNotify => usize::from(!cfg.emergency_notify),
            Autosave => usize::from(cfg.autosave),
            UpdateChannel => usize::from(cfg.update_channel == Channel::Dev),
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
            Language => cfg.language = LanguageChoice::ALL[index],
            Colors => cfg.colors = ColorChoice::ALL[index],
            Look => cfg.look = LookStyle::ALL[index],
            TerminalTheme => cfg.terminal_theme = index == 1,
            ControllerNav => {
                cfg.controller_nav = [config::ControllerNav::Off, config::ControllerNav::Buttons, config::ControllerNav::All][index.min(2)]
            }
            Mouse => cfg.mouse = index == 0,
            EmergencyEnabled => cfg.emergency_enabled = index == 0,
            // « Autre » : la paire du fichier de réglages est gardée telle quelle.
            EmergencyButtons => {
                if let Some(&pair) = EMERGENCY_PAIRS.get(index) {
                    cfg.emergency = pair;
                }
            }
            EmergencyNotify => cfg.emergency_notify = index == 0,
            Autosave => cfg.autosave = index == 1,
            Updates => cfg.updates = UpdateMode::ALL[index],
            UpdateChannel => cfg.update_channel = Channel::ALL[index],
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
    fn texts_stay_short_in_every_language() {
        let len = |t: &str| t.chars().count();
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            for s in visible(false).into_iter().chain(visible(true)) {
                assert!(len(s.title()) <= 26, "{lang:?} {s:?}: title too long");
                assert!(len(s.summary()) <= 90, "{lang:?} {s:?}: summary too long");
                if let Kind::Choices(choices) = s.kind() {
                    for c in choices {
                        assert!(len(c.label) <= 15 && len(c.text) <= 80, "{lang:?} {s:?}/{}: too long ({})", c.label, len(c.text));
                    }
                }
                if let Some(more) = s.more() {
                    assert!(len(more) <= 130, "{lang:?} {s:?}: details too long ({})", len(more));
                }
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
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
        // Arrêt d'urgence : activé, View + Menu, notification ; une paire du fichier = « Other ».
        assert_eq!(Setting::EmergencyButtons.value_text(&cfg), "View + Menu");
        Setting::EmergencyButtons.choose(&mut cfg, 1);
        assert_eq!(cfg.emergency, (Target::Key(0x13d), Target::Key(0x13e)));
        cfg.emergency = (Target::Key(0x130), Target::Key(0x131));
        assert_eq!(Setting::EmergencyButtons.choice_index(&cfg), 3);
        Setting::EmergencyButtons.choose(&mut cfg, 3);
        assert_eq!(cfg.emergency, (Target::Key(0x130), Target::Key(0x131)), "« Other buttons… » is not a value: the pair stays");
        cfg.emergency = (Target::Key(0x13b), Target::Key(0x13a));
        assert_eq!(Setting::EmergencyButtons.choice_index(&cfg), 0, "order does not matter");
        Setting::EmergencyEnabled.adjust(&mut cfg, 1);
        Setting::EmergencyNotify.adjust(&mut cfg, 1);
        assert!(!cfg.emergency_enabled && !cfg.emergency_notify);
        assert_eq!(Setting::RateLimit.value_text(&cfg), format!("{} per minute", cfg.engine.max_actions_per_minute));
        let before = cfg.clone();
        Setting::About.adjust(&mut cfg, 1);
        assert_eq!(cfg, before, "About changes nothing");
    }
}
