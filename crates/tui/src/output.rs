//! Sortie des commandes de cds, indépendante de l'endroit où elle s'affiche.
//!
//! Les commandes (`commands.rs`) n'écrivent jamais directement : elles produisent des
//! lignes étiquetées ([`Line`], chaque morceau avec son [`Tone`]) vers un [`Out`] :
//! - [`TermOut`] : le terminal, en couleurs ANSI (sauf `NO_COLOR` ou sortie redirigée) ;
//! - [`BufOut`] : une liste (tests) ;
//! - le canal d'une tâche de la console intégrée (voir `console.rs`).
//!
//! La même commande s'affiche donc à l'identique en ligne de commande et dans la console.

use std::io::{IsTerminal, Write};

/// Sens d'un morceau de texte (la couleur vient de l'endroit où il s'affiche).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Ok,
    Warn,
    Bad,
    Dim,
    /// Titre, étiquette d'une ligne de tableau.
    Heading,
    /// Commande ou valeur à taper.
    Command,
    /// Paramètre obligatoire (`<action>`).
    Required,
    /// Paramètre ou option facultatif (`[-f]`, `--follow`).
    Optional,
}

/// Une ligne de sortie : morceaux de texte avec leur sens.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
    pub spans: Vec<(Tone, String)>,
}

impl Line {
    pub fn new() -> Line {
        Line::default()
    }

    /// Ajoute un morceau (vide : ignoré).
    pub fn push(mut self, tone: Tone, text: impl Into<String>) -> Line {
        let text = text.into();
        if !text.is_empty() {
            self.spans.push((tone, text));
        }
        self
    }

    pub fn plain(text: impl Into<String>) -> Line {
        Line::new().push(Tone::Plain, text)
    }
    pub fn ok(text: impl Into<String>) -> Line {
        Line::new().push(Tone::Ok, text)
    }
    pub fn warn(text: impl Into<String>) -> Line {
        Line::new().push(Tone::Warn, text)
    }
    pub fn bad(text: impl Into<String>) -> Line {
        Line::new().push(Tone::Bad, text)
    }
    pub fn dim(text: impl Into<String>) -> Line {
        Line::new().push(Tone::Dim, text)
    }
    pub fn heading(text: impl Into<String>) -> Line {
        Line::new().push(Tone::Heading, text)
    }

    /// Ligne de tableau : « étiquette  valeur », étiquette alignée sur 12 colonnes.
    pub fn row(label: &str) -> Line {
        Line::new().push(Tone::Plain, "  ").push(Tone::Heading, format!("{label:<12}")).push(Tone::Plain, " ")
    }

    /// Texte seul, sans les sens (tests, copie).
    pub fn text(&self) -> String {
        self.spans.iter().map(|(_, t)| t.as_str()).collect()
    }
}

/// Destination des lignes d'une commande.
pub trait Out {
    fn line(&mut self, line: Line);
}

/// Retire les séquences de couleur ANSI (sortie d'un programme lancé par cds, aide de clap).
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                // Paramètres puis une lettre finale.
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if c != '\r' {
            out.push(c);
        }
    }
    out
}

/// Le terminal (sortie standard).
pub struct TermOut {
    color: bool,
}

impl TermOut {
    /// Couleurs seulement vers un terminal, et jamais avec `NO_COLOR`.
    pub fn stdout() -> TermOut {
        TermOut { color: std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none() }
    }

    /// Texte d'une ligne pour le terminal.
    pub fn render(&self, line: &Line) -> String {
        line.spans
            .iter()
            .map(|(tone, text)| {
                let code = match tone {
                    Tone::Plain => return text.clone(),
                    Tone::Ok => "32",
                    Tone::Warn => "33",
                    Tone::Bad => "31",
                    Tone::Dim => "2",
                    Tone::Heading => "1",
                    Tone::Command => "1;36",
                    Tone::Required => "1;33",
                    Tone::Optional => "32",
                };
                if self.color {
                    format!("\x1b[{code}m{text}\x1b[0m")
                } else {
                    text.clone()
                }
            })
            .collect()
    }
}

impl Out for TermOut {
    fn line(&mut self, line: Line) {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{}", self.render(&line));
        let _ = out.flush();
    }
}

/// Lignes gardées en mémoire (tests).
#[cfg(test)]
#[derive(Debug, Default)]
pub struct BufOut(pub Vec<Line>);

#[cfg(test)]
impl Out for BufOut {
    fn line(&mut self, line: Line) {
        self.0.push(line);
    }
}

#[cfg(test)]
impl BufOut {
    /// Tout le texte, une ligne par ligne (tests).
    pub fn text(&self) -> String {
        self.0.iter().map(|l| l.text() + "\n").collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_terminal_rendering() {
        let l = Line::row("Service").push(Tone::Ok, "● running").push(Tone::Dim, "");
        assert_eq!(l.text(), "  Service      ● running");
        assert_eq!(l.spans.len(), 4, "empty pieces are dropped");
        let plain = TermOut { color: false };
        assert_eq!(plain.render(&Line::bad("no")), "no");
        let color = TermOut { color: true };
        assert_eq!(color.render(&Line::ok("yes")), "\x1b[32myes\x1b[0m");
    }

    #[test]
    fn ansi_is_removed() {
        assert_eq!(strip_ansi("\x1b[1;33mUsage:\x1b[0m cds\r"), "Usage: cds");
        assert_eq!(strip_ansi("plain"), "plain");
    }
}
