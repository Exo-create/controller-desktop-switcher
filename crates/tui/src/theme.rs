//! Styles sémantiques, définis une seule fois.
//!
//! Uniquement des couleurs ANSI nommées : elles suivent le thème du terminal
//! (Omarchy change ses couleurs avec le thème). Jamais de gris foncé (ANSI 8),
//! illisible sur beaucoup de thèmes sombres. `NO_COLOR` non vide : aucune
//! couleur, seulement gras / inversé.

use std::sync::OnceLock;

use ratatui::style::{Color, Modifier, Style};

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
}

impl Theme {
    pub fn colored(color: bool) -> Theme {
        let bold = Style::new().add_modifier(Modifier::BOLD);
        if !color {
            return Theme {
                accent: bold,
                keycap: Style::new().add_modifier(Modifier::REVERSED),
                ok: Style::new(),
                bad: bold,
                warn: bold,
                muted: Style::new(),
                title: bold,
                selected: Style::new().add_modifier(Modifier::REVERSED),
            };
        }
        Theme {
            accent: Style::new().fg(Color::Blue).add_modifier(Modifier::BOLD),
            keycap: Style::new().fg(Color::Black).bg(Color::Yellow).add_modifier(Modifier::BOLD),
            ok: Style::new().fg(Color::Green),
            bad: Style::new().fg(Color::Red).add_modifier(Modifier::BOLD),
            warn: Style::new().fg(Color::Yellow),
            muted: Style::new().fg(Color::Gray),
            title: Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            selected: Style::new().add_modifier(Modifier::BOLD | Modifier::REVERSED),
        }
    }

    /// Badge plein : texte noir sur la couleur donnée.
    pub fn badge(&self, color: Color) -> Style {
        if self.accent.fg.is_none() {
            return Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD);
        }
        Style::new().fg(Color::Black).bg(color).add_modifier(Modifier::BOLD)
    }
}

/// Thème du processus : couleurs sauf si `NO_COLOR` est défini et non vide.
pub fn get() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(|| Theme::colored(std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_dark_gray() {
        let t = Theme::colored(true);
        for s in [t.accent, t.keycap, t.ok, t.bad, t.warn, t.muted, t.title, t.selected, t.badge(Color::Green)] {
            assert_ne!(s.fg, Some(Color::DarkGray));
            assert_ne!(s.bg, Some(Color::DarkGray));
        }
    }

    #[test]
    fn no_color_has_no_colors() {
        let t = Theme::colored(false);
        for s in [t.accent, t.keycap, t.ok, t.bad, t.warn, t.muted, t.title, t.selected, t.badge(Color::Green)] {
            assert_eq!((s.fg, s.bg), (None, None));
        }
    }
}
