//! Langage visuel de `cds`, défini une seule fois : couleurs sémantiques et symboles.
//!
//! Look classique de cds (celui d'avant la 0.12 : titres et cadre actif en bleu, cadres
//! discrets, curseur ▶). Principes :
//! - le texte courant garde la couleur du terminal ; le fond n'est jamais peint, sauf
//!   pour les pastilles, la ligne choisie, les boutons et la notification ;
//! - les accents viennent d'une palette fixe, en deux variantes (fond sombre, fond
//!   clair) : certains thèmes de terminal rendent leurs 16 couleurs indiscernables
//!   (tout orange…), une palette fixe garde les états lisibles. « Terminal » reste
//!   proposé pour ceux qui préfèrent les couleurs de leur thème ;
//! - une couleur n'est jamais la seule information : ● / ○, ✓ / ✗, curseur ›, texte ;
//! - symboles Unicode, ou ASCII seul si le terminal ne sait pas les dessiner.
//!
//! Le thème est recalculé à chaque image à partir des réglages et de ce qu'on sait du
//! terminal ([`Terminal`]) : un changement dans Settings s'applique tout de suite.

use std::cell::Cell;

use config::Colors as Choice;
use ratatui::style::{Color, Modifier, Style};

use crate::fonts::Shape;

/// Une couleur de la palette : 24 bits, et son équivalent le plus proche en 256 couleurs.
#[derive(Debug, Clone, Copy)]
struct Tone(u8, u8, u8, u8);

impl Tone {
    fn color(self, depth: Depth) -> Color {
        match depth {
            Depth::TrueColor => Color::Rgb(self.0, self.1, self.2),
            Depth::Ansi256 | Depth::Ansi16 => Color::Indexed(self.3),
        }
    }
}

/// Palette pour un type de fond.
struct Palette {
    accent: Tone,
    heading: Tone,
    green: Tone,
    amber: Tone,
    red: Tone,
    muted: Tone,
    faint: Tone,
    /// Bordures des cadres : discrètes, proches du fond (look classique).
    border: Tone,
    /// Texte posé sur une couleur d'accent (pastilles, bouton actif).
    ink: Tone,
    selection: Tone,
    surface: Tone,
    focus: Tone,
}

/// Fond sombre : la palette classique de cds (titres bleus, cadres discrets).
const DARK: Palette = Palette {
    accent: Tone(0x7a, 0xa2, 0xf7, 111),
    heading: Tone(0x7a, 0xa2, 0xf7, 111),
    green: Tone(0x9e, 0xce, 0x6a, 149),
    amber: Tone(0xe0, 0xaf, 0x68, 179),
    red: Tone(0xf7, 0x76, 0x8e, 211),
    muted: Tone(0x9a, 0xa5, 0xce, 146),
    faint: Tone(0x56, 0x5f, 0x89, 60),
    border: Tone(0x29, 0x2e, 0x42, 236),
    ink: Tone(0x1a, 0x1b, 0x26, 234),
    selection: Tone(0x28, 0x34, 0x57, 237),
    surface: Tone(0x1f, 0x23, 0x35, 235),
    focus: Tone(0x3d, 0x59, 0xa1, 61),
};

/// Fond clair : mêmes teintes, assez sombres pour être lues sur du blanc.
const LIGHT: Palette = Palette {
    accent: Tone(0x2e, 0x5c, 0xd6, 26),
    heading: Tone(0x2e, 0x5c, 0xd6, 26),
    green: Tone(0x38, 0x7a, 0x1e, 28),
    amber: Tone(0x9a, 0x62, 0x00, 130),
    red: Tone(0xc4, 0x1a, 0x48, 161),
    muted: Tone(0x5a, 0x63, 0x87, 60),
    faint: Tone(0xa8, 0xae, 0xc8, 249),
    border: Tone(0xd5, 0xd8, 0xe4, 253),
    ink: Tone(0xff, 0xff, 0xff, 231),
    selection: Tone(0xd5, 0xdc, 0xf4, 189),
    surface: Tone(0xe8, 0xea, 0xf2, 255),
    focus: Tone(0x6b, 0x8a, 0xe6, 69),
};

/// Nombre de couleurs que le terminal sait afficher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Depth {
    #[default]
    TrueColor,
    Ansi256,
    Ansi16,
}

/// Fond du terminal, quand on a pu le savoir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Background {
    Dark,
    Light,
}

/// Ce que l'on sait du terminal, recueilli une fois au démarrage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Terminal {
    pub depth: Depth,
    /// `None` : le terminal n'a pas répondu (on suppose un fond sombre).
    pub background: Option<Background>,
    /// `NO_COLOR` défini et non vide.
    pub no_color: bool,
}

/// Variables d'environnement utiles, lues une fois (pures pour les tests).
#[derive(Debug, Default, Clone)]
pub struct Env {
    pub no_color: Option<String>,
    pub colorterm: Option<String>,
    pub term: Option<String>,
    pub term_program: Option<String>,
    pub wt_session: bool,
    pub colorfgbg: Option<String>,
}

impl Env {
    pub fn read() -> Env {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        Env {
            no_color: var("NO_COLOR"),
            colorterm: var("COLORTERM"),
            term: var("TERM"),
            term_program: var("TERM_PROGRAM"),
            wt_session: var("WT_SESSION").is_some(),
            colorfgbg: var("COLORFGBG"),
        }
    }
}

/// Nombre de couleurs, d'après l'environnement.
pub fn depth(env: &Env) -> Depth {
    let colorterm = env.colorterm.as_deref().unwrap_or("").to_ascii_lowercase();
    let program = env.term_program.as_deref().unwrap_or("").to_ascii_lowercase();
    let term = env.term.as_deref().unwrap_or("").to_ascii_lowercase();
    if matches!(colorterm.as_str(), "truecolor" | "24bit")
        || env.wt_session
        || ["iterm.app", "wezterm", "vscode", "ghostty"].contains(&program.as_str())
        || term.contains("direct")
        || term == "xterm-ghostty"
        || term == "xterm-kitty"
    {
        Depth::TrueColor
    } else if term.contains("256color") {
        Depth::Ansi256
    } else if cfg!(windows) && term.is_empty() {
        // Console Windows 10+ : séquences 24 bits gérées depuis 2017 (crossterm active le mode VT).
        Depth::TrueColor
    } else {
        Depth::Ansi16
    }
}

/// `COLORFGBG` (« 15;0 » : texte 15 sur fond 0), posé par rxvt, Konsole et d'autres.
pub fn background_from_colorfgbg(value: &str) -> Option<Background> {
    let bg: u8 = value.rsplit(';').next()?.trim().parse().ok()?;
    Some(if matches!(bg, 7 | 9..=15) { Background::Light } else { Background::Dark })
}

impl Terminal {
    /// À appeler avant d'ouvrir l'interface (la question au terminal passe par le clavier).
    pub fn detect() -> Terminal {
        let env = Env::read();
        let depth = depth(&env);
        let no_color = env.no_color.is_some();
        // Rien à demander si les couleurs ne servent pas.
        let background = if no_color {
            None
        } else {
            match terminal_colorsaurus::theme_mode(terminal_colorsaurus::QueryOptions::default()) {
                Ok(terminal_colorsaurus::ThemeMode::Dark) => Some(Background::Dark),
                Ok(terminal_colorsaurus::ThemeMode::Light) => Some(Background::Light),
                Err(_) => env.colorfgbg.as_deref().and_then(background_from_colorfgbg),
            }
        };
        Terminal { depth, background, no_color }
    }

    /// Description courte (onglet Settings → Version and help, rapports).
    pub fn describe(&self) -> String {
        let depth = match self.depth {
            Depth::TrueColor => t!("terminal-colors-24"),
            Depth::Ansi256 => t!("terminal-colors-256"),
            Depth::Ansi16 => t!("terminal-colors-16"),
        };
        let bg = match self.background {
            Some(Background::Dark) => t!("terminal-background-dark"),
            Some(Background::Light) => t!("terminal-background-light"),
            None => t!("terminal-background-unknown"),
        };
        format!("{depth}, {bg}")
    }
}

/// Mode de couleurs réellement utilisé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    None,
    Terminal,
    Palette(Background, Depth),
}

/// Réglages (couleurs, thème du terminal) + terminal → mode utilisé (pur, testé).
/// « Aucune » l'emporte ; sinon le thème du terminal, s'il est demandé, remplace la palette.
pub fn mode(choice: Choice, terminal_theme: bool, term: &Terminal) -> Mode {
    match choice {
        Choice::None => Mode::None,
        _ if terminal_theme && !term.no_color => Mode::Terminal,
        Choice::Dark => Mode::Palette(Background::Dark, term.depth),
        Choice::Light => Mode::Palette(Background::Light, term.depth),
        Choice::Auto if term.no_color => Mode::None,
        Choice::Auto if term.depth == Depth::Ansi16 => Mode::Terminal,
        Choice::Auto => Mode::Palette(term.background.unwrap_or(Background::Dark), term.depth),
    }
}

/// Styles sémantiques. Chaque élément de l'interface prend l'un d'eux, jamais une couleur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Touches du clavier, curseur, élément actif.
    pub accent: Style,
    /// Titres de section et de fenêtre.
    pub title: Style,
    /// Bouton de manette affiché comme une touche (pastille).
    pub keycap: Style,
    /// Nom d'un bouton de manette dans une liste (sans fond).
    pub button: Style,
    /// OK, actions.
    pub ok: Style,
    /// Problème.
    pub bad: Style,
    /// Avertissement.
    pub warn: Style,
    /// Texte secondaire (toujours lisible).
    pub muted: Style,
    /// Désactivé, ou indisponible ici.
    pub off: Style,
    /// Ligne choisie.
    pub selected: Style,
    /// Bordures des cadres.
    pub border: Style,
    /// Bordure du cadre où l'on agit, et des fenêtres.
    pub focus: Style,
    /// Fond de la notification.
    pub toast: Style,
    /// Bouton actif d'une fenêtre (Entrée l'actionne).
    pub button_on: Style,
    /// Autre bouton d'une fenêtre.
    pub button_idle: Style,
    pub mode: Mode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    Ok,
    Warn,
    Bad,
    Accent,
}

impl Theme {
    pub fn new(mode: Mode) -> Theme {
        let bold = Modifier::BOLD;
        match mode {
            Mode::None => Theme {
                accent: Style::new().add_modifier(bold),
                title: Style::new().add_modifier(bold),
                keycap: Style::new().add_modifier(Modifier::REVERSED),
                button: Style::new().add_modifier(bold),
                ok: Style::new(),
                bad: Style::new().add_modifier(bold),
                warn: Style::new().add_modifier(bold),
                muted: Style::new(),
                off: Style::new().add_modifier(Modifier::DIM),
                selected: Style::new().add_modifier(Modifier::REVERSED),
                border: Style::new(),
                focus: Style::new(),
                toast: Style::new(),
                button_on: Style::new().add_modifier(Modifier::REVERSED | bold),
                button_idle: Style::new(),
                mode,
            },
            // Les 16 couleurs du thème du terminal : elles suivent son fond, clair ou sombre.
            Mode::Terminal => Theme {
                accent: Style::new().fg(Color::Blue).add_modifier(bold),
                title: Style::new().fg(Color::Blue).add_modifier(bold),
                keycap: Style::new().fg(Color::Black).bg(Color::Yellow).add_modifier(bold),
                button: Style::new().fg(Color::Yellow).add_modifier(bold),
                ok: Style::new().fg(Color::Green),
                bad: Style::new().fg(Color::Red).add_modifier(bold),
                warn: Style::new().fg(Color::Yellow),
                muted: Style::new().add_modifier(Modifier::DIM),
                off: Style::new().add_modifier(Modifier::DIM | Modifier::CROSSED_OUT),
                // Pas de vidéo inverse : chaque morceau coloré deviendrait un bloc d'une autre
                // couleur. Comme Gum : le curseur › et le gras suffisent.
                selected: Style::new().add_modifier(bold),
                border: Style::new(),
                focus: Style::new().fg(Color::Blue),
                toast: Style::new(),
                button_on: Style::new().fg(Color::Black).bg(Color::Blue).add_modifier(bold),
                // Bouton non choisi : texte simple (la vidéo inverse faisait un bloc blanc avec
                // beaucoup de thèmes) ; seul le bouton choisi est en couleur.
                button_idle: Style::new(),
                mode,
            },
            Mode::Palette(bg, depth) => {
                let p = if bg == Background::Light { &LIGHT } else { &DARK };
                let c = |t: Tone| t.color(depth);
                Theme {
                    accent: Style::new().fg(c(p.accent)).add_modifier(bold),
                    title: Style::new().fg(c(p.heading)).add_modifier(bold),
                    keycap: Style::new().fg(c(p.ink)).bg(c(p.amber)).add_modifier(bold),
                    button: Style::new().fg(c(p.amber)).add_modifier(bold),
                    ok: Style::new().fg(c(p.green)),
                    bad: Style::new().fg(c(p.red)).add_modifier(bold),
                    warn: Style::new().fg(c(p.amber)),
                    muted: Style::new().fg(c(p.muted)),
                    off: Style::new().fg(c(p.faint)),
                    selected: Style::new().bg(c(p.selection)).add_modifier(bold),
                    border: Style::new().fg(c(p.border)),
                    focus: Style::new().fg(c(p.focus)),
                    toast: Style::new().bg(c(p.surface)),
                    button_on: Style::new().fg(c(p.ink)).bg(c(p.accent)).add_modifier(bold),
                    button_idle: Style::new().bg(c(p.surface)),
                    mode,
                }
            }
        }
    }

    /// Badge plein, texte sombre (ou clair) sur la couleur d'état.
    pub fn badge(&self, kind: Badge) -> Style {
        let bold = Modifier::BOLD;
        match self.mode {
            Mode::None => Style::new().add_modifier(Modifier::REVERSED | bold),
            Mode::Terminal => {
                let bg = match kind {
                    Badge::Ok => Color::Green,
                    Badge::Warn => Color::Yellow,
                    Badge::Bad => Color::Red,
                    Badge::Accent => Color::Blue,
                };
                Style::new().fg(Color::Black).bg(bg).add_modifier(bold)
            }
            Mode::Palette(bg, depth) => {
                let p = if bg == Background::Light { &LIGHT } else { &DARK };
                let tone = match kind {
                    Badge::Ok => p.green,
                    Badge::Warn => p.amber,
                    Badge::Bad => p.red,
                    Badge::Accent => p.accent,
                };
                Style::new().fg(p.ink.color(depth)).bg(tone.color(depth)).add_modifier(bold)
            }
        }
    }
}

/// Symboles, en Unicode ou en ASCII seul.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyphs {
    /// Curseur devant l'élément choisi d'une liste.
    pub cursor: &'static str,
    pub on: &'static str,
    pub off: &'static str,
    pub checked: &'static str,
    pub unchecked: &'static str,
    pub success: &'static str,
    pub failure: &'static str,
    pub info: &'static str,
    pub warning: &'static str,
    pub arrow: &'static str,
    pub times: &'static str,
    pub ellipsis: &'static str,
    pub dot: &'static str,
    pub up_down: &'static str,
    pub left_right: &'static str,
    pub spinner: &'static [&'static str],
    /// Barre verticale de la notification.
    pub bar: &'static str,
    /// Trait horizontal (après un titre de groupe).
    pub rule: &'static str,
    /// Barre de défilement : rail et curseur.
    pub scroll_track: &'static str,
    pub scroll_thumb: &'static str,
}

const UNICODE: Glyphs = Glyphs {
    cursor: "▶",
    on: "●",
    off: "○",
    checked: "✓",
    unchecked: "•",
    success: "✓",
    failure: "✗",
    info: "i",
    warning: "!",
    arrow: "→",
    times: "×",
    ellipsis: "…",
    dot: "·",
    up_down: "↑/↓",
    left_right: "←/→",
    spinner: &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"],
    bar: "▌",
    rule: "─",
    scroll_track: "║",
    scroll_thumb: "█",
};

const ASCII: Glyphs = Glyphs {
    cursor: ">",
    on: "*",
    off: "o",
    checked: "x",
    unchecked: "-",
    success: "ok",
    failure: "X",
    info: "i",
    warning: "!",
    arrow: "->",
    times: "x",
    ellipsis: "...",
    dot: "-",
    up_down: "Up/Down",
    left_right: "Left/Right",
    spinner: &["|", "/", "-", "\\"],
    bar: "|",
    rule: "-",
    scroll_track: "|",
    scroll_thumb: "#",
};

impl Glyphs {
    pub fn for_shape(shape: Shape) -> Glyphs {
        if shape == Shape::Ascii {
            ASCII
        } else {
            UNICODE
        }
    }
}

/// Style de l'image en cours de dessin. Par fil : le dessin se fait sur un seul fil, et
/// les tests en parallèle ne se gênent pas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub theme: Theme,
    pub glyphs: Glyphs,
    pub shape: Shape,
}

thread_local! {
    static CURRENT: Cell<Look> = Cell::new(Look { theme: Theme::new(Mode::Palette(Background::Dark, Depth::TrueColor)), glyphs: UNICODE, shape: Shape::Square });
}

pub fn set(look: Look) {
    CURRENT.with(|c| c.set(look));
}

pub fn current() -> Look {
    CURRENT.with(Cell::get)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(t: &Theme) -> Vec<Style> {
        let mut v = vec![
            t.accent,
            t.title,
            t.keycap,
            t.button,
            t.ok,
            t.bad,
            t.warn,
            t.muted,
            t.off,
            t.selected,
            t.border,
            t.focus,
            t.toast,
            t.button_on,
            t.button_idle,
        ];
        v.extend([Badge::Ok, Badge::Warn, Badge::Bad, Badge::Accent].map(|b| t.badge(b)));
        v
    }

    #[test]
    fn never_dark_gray_and_never_white_text() {
        // DarkGray est illisible sur certains fonds ; le blanc ANSI l'est sur fond clair.
        let modes = [
            Mode::Terminal,
            Mode::Palette(Background::Dark, Depth::TrueColor),
            Mode::Palette(Background::Light, Depth::TrueColor),
            Mode::Palette(Background::Dark, Depth::Ansi256),
            Mode::Palette(Background::Light, Depth::Ansi256),
        ];
        for m in modes {
            for s in all(&Theme::new(m)) {
                assert_ne!(s.fg, Some(Color::DarkGray), "{m:?}");
                assert_ne!(s.fg, Some(Color::White), "{m:?}");
                assert_ne!(s.fg, Some(Color::Gray), "{m:?}");
            }
        }
    }

    #[test]
    fn plain_text_keeps_the_terminal_color() {
        // Aucun style de texte courant ne fixe de fond, sauf les éléments prévus pour.
        for m in [Mode::Terminal, Mode::Palette(Background::Light, Depth::TrueColor)] {
            let t = Theme::new(m);
            for s in [t.accent, t.title, t.button, t.ok, t.bad, t.warn, t.muted, t.off, t.border, t.focus] {
                assert_eq!(s.bg, None, "{m:?}");
            }
        }
    }

    #[test]
    fn no_color_has_no_colors() {
        for s in all(&Theme::new(Mode::None)) {
            assert_eq!((s.fg, s.bg), (None, None));
        }
    }

    #[test]
    fn light_and_dark_palettes_differ_where_it_matters() {
        let dark = Theme::new(Mode::Palette(Background::Dark, Depth::TrueColor));
        let light = Theme::new(Mode::Palette(Background::Light, Depth::TrueColor));
        assert_ne!(dark.selected.bg, light.selected.bg, "a dark selection on a light background is unreadable");
        assert_ne!(dark.muted.fg, light.muted.fg);
    }

    #[test]
    fn mode_follows_the_setting_then_the_terminal() {
        let dark = Terminal { depth: Depth::TrueColor, background: Some(Background::Dark), no_color: false };
        let light = Terminal { background: Some(Background::Light), ..dark };
        assert_eq!(mode(Choice::Auto, false, &light), Mode::Palette(Background::Light, Depth::TrueColor));
        assert_eq!(mode(Choice::Auto, false, &Terminal { background: None, ..dark }), Mode::Palette(Background::Dark, Depth::TrueColor));
        assert_eq!(mode(Choice::Auto, false, &Terminal { depth: Depth::Ansi16, ..dark }), Mode::Terminal, "too few colors");
        assert_eq!(mode(Choice::Auto, false, &Terminal { no_color: true, ..dark }), Mode::None);
        assert_eq!(mode(Choice::Auto, true, &dark), Mode::Terminal, "terminal theme");
        assert_eq!(mode(Choice::Light, true, &dark), Mode::Terminal, "the terminal theme replaces the palette");
        assert_eq!(mode(Choice::None, true, &dark), Mode::None, "None still wins");
        assert_eq!(mode(Choice::Light, false, &dark), Mode::Palette(Background::Light, Depth::TrueColor), "the setting wins");
        assert_eq!(mode(Choice::Dark, true, &dark), Mode::Terminal);
        assert_eq!(mode(Choice::None, false, &dark), Mode::None);
    }

    #[test]
    fn color_depth_detection() {
        let env = |colorterm: Option<&str>, term: Option<&str>| Env {
            colorterm: colorterm.map(String::from),
            term: term.map(String::from),
            ..Env::default()
        };
        assert_eq!(depth(&env(Some("truecolor"), Some("xterm-256color"))), Depth::TrueColor);
        assert_eq!(depth(&env(None, Some("xterm-kitty"))), Depth::TrueColor);
        assert_eq!(depth(&env(None, Some("tmux-256color"))), Depth::Ansi256);
        assert_eq!(depth(&Env { wt_session: true, ..Env::default() }), Depth::TrueColor, "Windows Terminal");
        if !cfg!(windows) {
            assert_eq!(depth(&env(None, Some("linux"))), Depth::Ansi16);
        }
    }

    #[test]
    fn colorfgbg_background() {
        assert_eq!(background_from_colorfgbg("15;0"), Some(Background::Dark));
        assert_eq!(background_from_colorfgbg("0;15"), Some(Background::Light));
        assert_eq!(background_from_colorfgbg("0;default;7"), Some(Background::Light));
        assert_eq!(background_from_colorfgbg("nonsense"), None);
    }

    #[test]
    fn ascii_glyphs_are_ascii() {
        let g = Glyphs::for_shape(Shape::Ascii);
        for s in
            [g.cursor, g.on, g.off, g.checked, g.unchecked, g.success, g.failure, g.arrow, g.times, g.ellipsis, g.dot, g.up_down, g.bar]
                .iter()
                .chain(g.spinner)
        {
            assert!(s.is_ascii(), "{s:?}");
        }
    }
}
