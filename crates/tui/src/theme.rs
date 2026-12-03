//! Styles sémantiques, définis une seule fois.
//!
//! Palette fixe en couleurs 24 bits (celle de la maquette validée) : elle ne
//! dépend pas du thème du terminal, dont certaines palettes (tout orange, par
//! exemple) rendaient les états indiscernables. Si le terminal n'annonce pas
//! les couleurs 24 bits (`COLORTERM`), on revient aux couleurs ANSI nommées.
//! `NO_COLOR` non vide : aucune couleur, seulement gras / inversé.

use std::sync::OnceLock;

use ratatui::style::{Color, Modifier, Style};

/// Palette de la maquette (fond sombre).
pub mod palette {
    use ratatui::style::Color;
    pub const BLUE: Color = Color::Rgb(0x7a, 0xa2, 0xf7);
    pub const GREEN: Color = Color::Rgb(0x9e, 0xce, 0x6a);
    pub const AMBER: Color = Color::Rgb(0xe0, 0xaf, 0x68);
    pub const RED: Color = Color::Rgb(0xf7, 0x76, 0x8e);
    pub const MUTED: Color = Color::Rgb(0x9a, 0xa5, 0xce);
    pub const INK: Color = Color::Rgb(0x1a, 0x1b, 0x26);
    pub const SELECTION: Color = Color::Rgb(0x28, 0x34, 0x57);
    /// Bordures légères, proches du fond.
    pub const BORDER: Color = Color::Rgb(0x29, 0x2e, 0x42);
    /// Bordure du cadre principal : bleu atténué.
    pub const FOCUS: Color = Color::Rgb(0x3d, 0x59, 0xa1);
    pub const SURFACE: Color = Color::Rgb(0x1f, 0x23, 0x35);
}

/// Couleurs disponibles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colors {
    None,
    Ansi,
    TrueColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Sélection, onglet actif, touches du clavier.
    pub accent: Style,
    /// Bouton de manette affiché comme une touche.
    pub keycap: Style,
    /// OK, actions.
    pub ok: Style,
    /// Problème.
    pub bad: Style,
    /// Avertissement.
    pub warn: Style,
    /// Texte secondaire (gris clair, toujours lisible).
    pub muted: Style,
    /// Titres de cadres et d'en-têtes de colonnes.
    pub title: Style,
    /// Ligne sélectionnée.
    pub selected: Style,
    /// Bordures des cadres.
    pub border: Style,
    /// Bordure du cadre principal de l'onglet.
    pub focus: Style,
    /// Fond de la notification.
    pub toast: Style,
    pub colors: Colors,
}

impl Theme {
    /// Couleur sémantique : `green`, `amber`, `red`, `blue`.
    pub fn colored(colors: Colors) -> Theme {
        let bold = Style::new().add_modifier(Modifier::BOLD);
        match colors {
            Colors::None => Theme {
                accent: bold,
                keycap: Style::new().add_modifier(Modifier::REVERSED),
                ok: Style::new(),
                bad: bold,
                warn: bold,
                muted: Style::new(),
                title: bold,
                selected: Style::new().add_modifier(Modifier::REVERSED),
                border: Style::new(),
                focus: Style::new(),
                toast: Style::new(),
                colors,
            },
            Colors::Ansi => Theme {
                accent: Style::new().fg(Color::Blue).add_modifier(Modifier::BOLD),
                keycap: Style::new().fg(Color::Black).bg(Color::Yellow).add_modifier(Modifier::BOLD),
                ok: Style::new().fg(Color::Green),
                bad: Style::new().fg(Color::Red).add_modifier(Modifier::BOLD),
                warn: Style::new().fg(Color::Yellow),
                muted: Style::new().fg(Color::Gray),
                title: Style::new().fg(Color::Blue).add_modifier(Modifier::BOLD),
                selected: Style::new().add_modifier(Modifier::BOLD | Modifier::REVERSED),
                border: Style::new(),
                focus: Style::new().fg(Color::Blue),
                toast: Style::new(),
                colors,
            },
            Colors::TrueColor => Theme {
                accent: Style::new().fg(palette::BLUE).add_modifier(Modifier::BOLD),
                keycap: Style::new().fg(palette::INK).bg(palette::AMBER).add_modifier(Modifier::BOLD),
                ok: Style::new().fg(palette::GREEN),
                bad: Style::new().fg(palette::RED).add_modifier(Modifier::BOLD),
                warn: Style::new().fg(palette::AMBER),
                muted: Style::new().fg(palette::MUTED),
                title: Style::new().fg(palette::BLUE).add_modifier(Modifier::BOLD),
                selected: Style::new().bg(palette::SELECTION).add_modifier(Modifier::BOLD),
                border: Style::new().fg(palette::BORDER),
                focus: Style::new().fg(palette::FOCUS),
                toast: Style::new().bg(palette::SURFACE),
                colors,
            },
        }
    }

    /// Badge plein, texte sombre sur la couleur d'état.
    pub fn badge(&self, kind: Badge) -> Style {
        let (ansi, rgb) = match kind {
            Badge::Ok => (Color::Green, palette::GREEN),
            Badge::Warn => (Color::Yellow, palette::AMBER),
            Badge::Bad => (Color::Red, palette::RED),
            Badge::Accent => (Color::Blue, palette::BLUE),
        };
        let bold = Modifier::BOLD;
        match self.colors {
            Colors::None => Style::new().add_modifier(Modifier::REVERSED | bold),
            Colors::Ansi => Style::new().fg(Color::Black).bg(ansi).add_modifier(bold),
            Colors::TrueColor => Style::new().fg(palette::INK).bg(rgb).add_modifier(bold),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    Ok,
    Warn,
    Bad,
    Accent,
}

/// Choix des couleurs d'après l'environnement.
pub fn detect(no_color: Option<&str>, colorterm: Option<&str>) -> Colors {
    if no_color.is_some_and(|v| !v.is_empty()) {
        Colors::None
    } else if colorterm.is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "truecolor" | "24bit")) {
        Colors::TrueColor
    } else {
        Colors::Ansi
    }
}

/// Thème du processus : couleurs sauf si `NO_COLOR` est défini et non vide.
pub fn get() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(|| {
        let var = |k: &str| std::env::var(k).ok();
        Theme::colored(detect(var("NO_COLOR").as_deref(), var("COLORTERM").as_deref()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(t: &Theme) -> Vec<Style> {
        let mut v = vec![t.accent, t.keycap, t.ok, t.bad, t.warn, t.muted, t.title, t.selected, t.border, t.focus, t.toast];
        v.extend([Badge::Ok, Badge::Warn, Badge::Bad, Badge::Accent].map(|b| t.badge(b)));
        v
    }

    #[test]
    fn never_dark_gray() {
        for c in [Colors::Ansi, Colors::TrueColor] {
            for s in all(&Theme::colored(c)) {
                assert_ne!(s.fg, Some(Color::DarkGray));
                assert_ne!(s.bg, Some(Color::DarkGray));
            }
        }
    }

    #[test]
    fn no_color_has_no_colors() {
        for s in all(&Theme::colored(Colors::None)) {
            assert_eq!((s.fg, s.bg), (None, None));
        }
    }

    #[test]
    fn detection() {
        assert_eq!(detect(Some("1"), Some("truecolor")), Colors::None);
        assert_eq!(detect(Some(""), Some("truecolor")), Colors::TrueColor, "empty NO_COLOR is ignored");
        assert_eq!(detect(None, Some("24bit")), Colors::TrueColor);
        assert_eq!(detect(None, None), Colors::Ansi);
    }
}
