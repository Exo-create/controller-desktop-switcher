//! Console intégrée de cds : un interpréteur des commandes de cds, pas un shell.
//!
//! Tout vient des définitions existantes, rien n'est écrit deux fois :
//! - analyse : l'arbre clap de `cli::command()` (le même que `cds <commande>`) ;
//! - aide : celle de clap, traduite par Fluent (`help`, `help config`, `?`) ;
//! - suggestions : le moteur de l'autocomplétion des shells (`complete::candidates`) ;
//! - exécution : `commands::run`, sur un fil à part (la fenêtre ne se fige jamais).
//!
//! Seules les commandes de cds sont acceptées ; aucun programme du système ne peut être lancé
//! depuis ici (voir les règles de `commands.rs`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

use clap::FromArgMatches;

use crate::app::TextInput;
use crate::cli::{Cli, Cmd};
use crate::commands::{self, Ctx};
use crate::complete::{Candidate, Dynamic};
use crate::output::{strip_ansi, Line, Out, Tone};

/// Lignes gardées à l'écran (les plus anciennes partent).
pub const MAX_OUTPUT: usize = 2000;
/// Commandes gardées dans l'historique.
pub const MAX_HISTORY: usize = 200;
/// Fichier de l'historique, dans le dossier d'état de cds.
pub const HISTORY_FILE: &str = "console-history";

/// Commandes propres à la console (en plus de celles de cds).
const OWN: [&str; 2] = ["help", "clear"];

fn own_text(name: &str) -> &'static str {
    match name {
        "help" => t!("console-cmd-help"),
        _ => t!("console-cmd-clear"),
    }
}

// ---- découpage de la ligne -------------------------------------------------------

/// Mot de la ligne et sa position (en caractères) dans le texte.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Word {
    text: String,
    start: usize,
}

/// Découpe comme un shell simple : espaces, "…" et '…', `\` devant une guillemet ou une
/// espace. Ailleurs `\` reste tel quel (chemins Windows). Renvoie les mots, si une guillemet
/// reste ouverte, et si la ligne finit par une espace (nouveau mot commencé).
fn scan(line: &str) -> (Vec<Word>, bool, bool) {
    let mut words: Vec<Word> = Vec::new();
    let mut current: Option<Word> = None;
    let mut quote: Option<char> = None;
    let mut chars = line.chars().enumerate().peekable();
    while let Some((i, c)) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                current.get_or_insert(Word { text: String::new(), start: i });
            }
            (q, '\\') if q != Some('\'') && chars.peek().is_some_and(|(_, n)| matches!(n, '"' | '\'' | ' ' | '\\')) => {
                let (_, n) = chars.next().unwrap_or((i, '\\'));
                current.get_or_insert(Word { text: String::new(), start: i }).text.push(n);
            }
            (None, c) if c.is_whitespace() => words.extend(current.take()),
            (_, c) => current.get_or_insert(Word { text: String::new(), start: i }).text.push(c),
        }
    }
    let trailing_space = current.is_none() && line.chars().last().is_some_and(char::is_whitespace);
    words.extend(current);
    (words, quote.is_some(), trailing_space)
}

/// Mots de la ligne ; erreur expliquée si une guillemet n'est pas refermée.
pub fn tokenize(line: &str) -> Result<Vec<String>, String> {
    let (words, open, _) = scan(line);
    if open {
        return Err(t!("console-unclosed-quote").into());
    }
    Ok(words.into_iter().map(|w| w.text).collect())
}

/// Mot prêt à être tapé : entre guillemets s'il contient une espace ou une guillemet.
pub fn quote(word: &str) -> String {
    if word.is_empty() || word.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'') {
        format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        word.to_string()
    }
}

/// « cds status » se tape aussi « status » : le « cds » du début est ignoré.
fn without_cds(mut words: Vec<String>) -> Vec<String> {
    if words.first().is_some_and(|w| w == "cds" || w == "cds.exe") {
        words.remove(0);
    }
    words
}

// ---- analyse -----------------------------------------------------------------------

/// Ce que demande une ligne tapée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Empty,
    Help(Vec<String>),
    Clear,
    /// Commande de cds, et la ligne telle qu'elle sera rappelée.
    Run(Cmd),
    /// Rien à exécuter : lignes à afficher (erreur expliquée, version…).
    Show(Vec<Line>),
}

/// Analyse une ligne avec la définition des commandes de cds.
pub fn parse(line: &str) -> Parsed {
    let words = match tokenize(line) {
        Ok(w) => without_cds(w),
        Err(e) => return Parsed::Show(vec![Line::bad(e)]),
    };
    let Some(first) = words.first() else { return Parsed::Empty };
    if first == "help" {
        return Parsed::Help(words[1..].to_vec());
    }
    if first == "clear" && words.len() == 1 {
        return Parsed::Clear;
    }
    if commands::console_hidden(first) {
        return Parsed::Show(vec![Line::warn(t!("console-hidden", command = first.as_str()))]);
    }
    let matches = crate::cli::command().try_get_matches_from(std::iter::once("cds".to_string()).chain(words.iter().cloned()));
    match matches {
        Ok(m) => match Cli::from_arg_matches(&m) {
            Ok(Cli { command: Some(cmd) }) => Parsed::Run(cmd),
            Ok(Cli { command: None }) => Parsed::Help(Vec::new()),
            Err(e) => Parsed::Show(error_lines(&e)),
        },
        Err(e) => match e.kind() {
            // « config --help » : l'aide de la console, pour cette commande.
            clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
                Parsed::Help(words.iter().take_while(|w| !w.starts_with('-')).cloned().collect())
            }
            clap::error::ErrorKind::DisplayVersion => Parsed::Show(vec![Line::plain(format!("cds {}", crate::cli::VERSION))]),
            _ => Parsed::Show(error_lines(&e)),
        },
    }
}

/// Erreur de clap en lignes lisibles : la suggestion de correction est gardée, la fin
/// (« try '--help' ») remplacée par l'aide de la console.
fn error_lines(e: &clap::Error) -> Vec<Line> {
    let text = strip_ansi(&e.render().to_string());
    let mut lines: Vec<Line> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.contains("For more information"))
        .map(|l| {
            let t = l.trim_end();
            if t.starts_with("error:") {
                Line::bad(t)
            } else if t.trim_start().starts_with("tip:") {
                Line::warn(t)
            } else {
                Line::dim(t)
            }
        })
        .collect();
    lines.push(Line::dim(t!("console-error-hint")));
    lines
}

// ---- aide --------------------------------------------------------------------------

/// Aide d'une commande (`path` vide : la liste des commandes de la console).
pub fn help_lines(path: &[String]) -> Result<Vec<Line>, String> {
    let mut root = crate::cli::command();
    root.build();
    let path = without_cds(path.to_vec());
    if path.is_empty() {
        let mut lines = vec![Line::heading(t!("console-help-title"))];
        let names: Vec<(String, String)> = root
            .get_subcommands()
            .filter(|c| !c.is_hide_set() && c.get_name() != "help" && !commands::console_hidden(c.get_name()))
            .map(|c| (c.get_name().to_string(), c.get_about().map(|a| a.to_string()).unwrap_or_default()))
            .chain(OWN.iter().map(|n| (n.to_string(), own_text(n).to_string())))
            .collect();
        let width = names.iter().map(|(n, _)| n.len()).max().unwrap_or(0) + 3;
        for (name, about) in names {
            lines.push(Line::new().push(Tone::Plain, "  ").push(Tone::Command, format!("{name:<width$}")).push(Tone::Plain, about));
        }
        lines.push(Line::new());
        lines.push(Line::dim(t!("console-help-footer")));
        return Ok(lines);
    }
    if path.len() == 1 && OWN.contains(&path[0].as_str()) {
        return Ok(vec![Line::new().push(Tone::Command, path[0].clone()).push(Tone::Plain, format!("  {}", own_text(&path[0])))]);
    }
    let mut node = &mut root;
    for name in &path {
        if commands::console_hidden(name) {
            return Err(t!("console-hidden", command = name.as_str()));
        }
        node = node.find_subcommand_mut(name).ok_or_else(|| t!("console-help-unknown", command = name.as_str()))?;
    }
    let text = strip_ansi(&node.render_long_help().to_string());
    Ok(text
        .lines()
        .map(|l| {
            let l = l.trim_end();
            // Titres de clap (« Usage: », « Options: », « Commandes : ») : en gras.
            if !l.starts_with(' ') && l.ends_with(':') || l.starts_with("Usage:") || l.starts_with("Utilisation") {
                Line::heading(l)
            } else {
                Line::plain(l)
            }
        })
        .collect())
}

/// `?` pendant la saisie : l'aide de la commande la plus précise reconnue dans la ligne
/// (« config reset --y » → aide de `config reset` ; ligne vide → liste des commandes).
pub fn help_for_input(input: &str) -> Vec<Line> {
    let (words, _, _) = scan(input);
    let words = without_cds(words.into_iter().map(|w| w.text).filter(|w| !w.starts_with('-')).collect());
    let words = if words.first().is_some_and(|w| w == "help") { words[1..].to_vec() } else { words };
    for n in (0..=words.len()).rev() {
        if let Ok(lines) = help_lines(&words[..n]) {
            return lines;
        }
    }
    help_lines(&[]).unwrap_or_default()
}

// ---- suggestions -------------------------------------------------------------------

/// Propositions pour le mot qui finit au curseur : position du début du mot (en caractères)
/// et propositions (valeur, explication courte), sans les commandes absentes de la console.
pub fn suggest(before_cursor: &str, dynamic: &Dynamic) -> (usize, Vec<Candidate>) {
    let (words, _, trailing) = scan(before_cursor);
    let cursor = before_cursor.chars().count();
    let (done, current, start): (Vec<String>, String, usize) = match (trailing, words.split_last()) {
        (false, Some((last, rest))) => (rest.iter().map(|w| w.text.clone()).collect(), last.text.clone(), last.start),
        _ => (words.iter().map(|w| w.text.clone()).collect(), String::new(), cursor),
    };
    // « cds » au début : seulement si l'on ne vient pas de le taper (sinon proposer « cds »… rien).
    let done = without_cds(done);
    let mut root = crate::cli::command();
    root.build();
    let low = current.to_lowercase();
    let list: Vec<Candidate> = match done.first().map(String::as_str) {
        None => {
            let mut all: Vec<Candidate> = crate::complete::candidates(&root, &[], &current, dynamic)
                .into_iter()
                .filter(|(n, _)| n != "help" && !commands::console_hidden(n))
                .collect();
            all.extend(OWN.iter().filter(|n| n.starts_with(&low)).map(|n| (n.to_string(), own_text(n).to_string())));
            all
        }
        // « help <commande> » : les mêmes noms que les commandes elles-mêmes.
        Some("help") => crate::complete::candidates(&root, &done[1..], &current, dynamic)
            .into_iter()
            .filter(|(n, _)| !n.starts_with('-') && n != "help" && !commands::console_hidden(n))
            .collect(),
        Some("clear") => Vec::new(),
        Some(first) if commands::console_hidden(first) => Vec::new(),
        Some(_) => crate::complete::candidates(&root, &done, &current, dynamic).into_iter().filter(|(n, _)| n != "help").collect(),
    };
    (start, list)
}

/// Début commun de toutes les propositions (sans tenir compte des majuscules).
fn common_prefix(items: &[Candidate]) -> String {
    let Some((first, _)) = items.first() else { return String::new() };
    let mut prefix: Vec<char> = first.chars().collect();
    for (other, _) in &items[1..] {
        let same = prefix.iter().zip(other.chars()).take_while(|(a, b)| a.to_lowercase().eq(b.to_lowercase())).count();
        prefix.truncate(same);
    }
    prefix.into_iter().collect()
}

// ---- historique --------------------------------------------------------------------

/// Commandes déjà tapées, rappelées avec ↑ / ↓.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct History {
    pub entries: Vec<String>,
    /// Position dans l'historique pendant qu'on le parcourt.
    pos: Option<usize>,
    /// Ligne en cours d'écriture avant de remonter (rendue en redescendant).
    draft: String,
}

impl History {
    /// Ajoute une commande : ni ligne vide, ni deux fois la même de suite ; bornée.
    pub fn push(&mut self, line: &str) {
        let line = line.trim();
        self.pos = None;
        if line.is_empty() || self.entries.last().is_some_and(|l| l == line) {
            return;
        }
        self.entries.push(line.to_string());
        if self.entries.len() > MAX_HISTORY {
            let extra = self.entries.len() - MAX_HISTORY;
            self.entries.drain(..extra);
        }
    }

    /// Commande précédente (`current` : ce qui est tapé, gardé pour le retour).
    pub fn up(&mut self, current: &str) -> Option<String> {
        if self.entries.is_empty() {
            return None;
        }
        let pos = match self.pos {
            None => {
                self.draft = current.to_string();
                self.entries.len() - 1
            }
            Some(p) => p.saturating_sub(1),
        };
        self.pos = Some(pos);
        Some(self.entries[pos].clone())
    }

    /// Commande suivante ; après la dernière, la ligne qu'on était en train d'écrire.
    pub fn down(&mut self) -> Option<String> {
        let p = self.pos?;
        if p + 1 < self.entries.len() {
            self.pos = Some(p + 1);
            Some(self.entries[p + 1].clone())
        } else {
            self.pos = None;
            Some(std::mem::take(&mut self.draft))
        }
    }

    pub fn load(path: &Path) -> History {
        let mut h = History::default();
        if let Ok(text) = std::fs::read_to_string(path) {
            for l in text.lines() {
                h.push(l);
            }
        }
        h
    }

    /// Enregistre ; une erreur n'empêche jamais la console de marcher.
    pub fn save(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text: String = self.entries.iter().map(|l| format!("{l}\n")).collect();
        let _ = std::fs::write(path, text);
    }
}

/// Fichier de l'historique : `~/.local/state/controller-desktop-switcher/console-history`
/// (Windows : `%LOCALAPPDATA%\controller-desktop-switcher\console-history`).
pub fn history_path() -> Option<PathBuf> {
    platform::update::state_base().map(|b| b.join(platform::APP_DIR).join(HISTORY_FILE))
}

// ---- tâches en arrière-plan --------------------------------------------------------

/// Message d'une tâche vers la console.
enum JobMsg {
    Line(Line),
    Done(Result<i32, String>),
}

struct ChanOut(mpsc::Sender<JobMsg>);

impl Out for ChanOut {
    fn line(&mut self, line: Line) {
        let _ = self.0.send(JobMsg::Line(line));
    }
}

/// Fabrique du contexte, appelée sur le fil de la tâche (le service réel n'a pas à
/// traverser les fils ; les tests en donnent un faux).
pub type CtxFactory = Box<dyn FnOnce() -> Result<Ctx, String> + Send>;

/// Commande en cours d'exécution sur un fil à part.
pub struct Job {
    rx: mpsc::Receiver<JobMsg>,
    cancel: Arc<AtomicBool>,
    pub cancellable: bool,
    pub started: Instant,
    pub line: String,
}

impl Job {
    /// Lance `cmd` ; `lang` : langue des textes produits sur ce fil.
    pub fn spawn(cmd: Cmd, line: String, lang: crate::i18n::Lang, factory: CtxFactory) -> Job {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let cancellable = commands::cancellable(&cmd);
        std::thread::spawn(move || {
            crate::i18n::set(lang);
            let result = factory().and_then(|ctx| {
                let ctx = Ctx { cancel: flag, ..ctx };
                commands::run(&cmd, &ctx, &mut ChanOut(tx.clone()))
            });
            let _ = tx.send(JobMsg::Done(result));
        });
        Job { rx, cancel, cancellable, started: Instant::now(), line }
    }

    /// Demande l'arrêt (seulement si la commande ne fait que lire).
    pub fn cancel(&self) -> bool {
        if self.cancellable {
            self.cancel.store(true, Ordering::Relaxed);
        }
        self.cancellable
    }

    /// Lignes arrivées depuis le dernier appel ; le résultat quand la tâche est finie.
    fn poll(&mut self, out: &mut Vec<Line>) -> Option<Result<i32, String>> {
        loop {
            match self.rx.try_recv() {
                Ok(JobMsg::Line(l)) => out.push(l),
                Ok(JobMsg::Done(r)) => return Some(r),
                Err(mpsc::TryRecvError::Empty) => return None,
                // Fil arrêté sans réponse (plantage) : le dire plutôt que d'attendre toujours.
                Err(mpsc::TryRecvError::Disconnected) => return Some(Err(t!("console-job-lost").into())),
            }
        }
    }
}

// ---- état de la console ------------------------------------------------------------

/// Ce que doit faire l'interface après Entrée.
#[derive(Debug, PartialEq, Eq)]
pub enum Submit {
    /// Rien (ligne vide) ou déjà fait (aide, effacer, erreur affichée).
    Done,
    /// Commande à lancer.
    Run(Cmd),
    /// Commande à confirmer d'abord (fenêtre de confirmation).
    Confirm(Cmd),
    /// Commande qui a besoin du vrai terminal (installer une mise à jour).
    Terminal(Cmd),
}

pub struct Console {
    pub input: TextInput,
    pub output: Vec<Line>,
    /// Lignes remontées depuis le bas (0 : on suit la fin).
    pub scroll: usize,
    pub history: History,
    pub suggestions: Vec<Candidate>,
    /// Début (en caractères) du mot que remplacent les suggestions.
    pub suggest_start: usize,
    /// Suggestion choisie en tapant Tab plusieurs fois.
    pub suggest_sel: Option<usize>,
    pub job: Option<Job>,
    pub dynamic: Dynamic,
    history_file: Option<PathBuf>,
}

impl Console {
    /// Console vide ; `history_file` : où garder l'historique (`None` : en mémoire seulement).
    pub fn new(history_file: Option<PathBuf>, dynamic: Dynamic) -> Console {
        let history = history_file.as_deref().map(History::load).unwrap_or_default();
        let mut c = Console {
            input: TextInput::new(""),
            output: Vec::new(),
            scroll: 0,
            history,
            suggestions: Vec::new(),
            suggest_start: 0,
            suggest_sel: None,
            job: None,
            dynamic,
            history_file,
        };
        c.refresh();
        c
    }

    /// Ajoute des lignes en bas (bornées).
    pub fn print(&mut self, lines: impl IntoIterator<Item = Line>) {
        self.output.extend(lines);
        if self.output.len() > MAX_OUTPUT {
            let extra = self.output.len() - MAX_OUTPUT;
            self.output.drain(..extra);
        }
    }

    /// Suggestions recalculées après une modification de la ligne.
    pub fn refresh(&mut self) {
        let (start, list) = suggest(self.input.before_cursor(), &self.dynamic);
        self.suggest_start = start;
        self.suggestions = list;
        self.suggest_sel = None;
    }

    /// Met la suggestion `i` à la place du mot en cours ; `space` : passe au mot suivant.
    pub fn apply(&mut self, i: usize, space: bool) {
        let Some((value, _)) = self.suggestions.get(i) else { return };
        let mut text = quote(value);
        if space {
            text.push(' ');
        }
        self.input.replace_before_cursor(self.suggest_start, &text);
    }

    /// Tab : une seule proposition → elle est prise ; sinon le début commun, puis chaque
    /// proposition à tour de rôle.
    pub fn tab(&mut self) {
        match self.suggestions.len() {
            0 => {}
            1 => {
                self.apply(0, true);
                self.refresh();
            }
            n => {
                let typed: String = self.input.before_cursor().chars().skip(self.suggest_start).collect();
                let prefix = common_prefix(&self.suggestions);
                if self.suggest_sel.is_none() && prefix.chars().count() > typed.chars().count() {
                    self.input.replace_before_cursor(self.suggest_start, &prefix);
                    self.refresh();
                } else {
                    let next = self.suggest_sel.map_or(0, |s| (s + 1) % n);
                    self.apply(next, false);
                    self.suggest_sel = Some(next);
                }
            }
        }
    }

    /// ↑ / ↓ : parcourt l'historique.
    pub fn history_up(&mut self) {
        if let Some(l) = self.history.up(&self.input.text) {
            self.input = TextInput::new(l);
            self.refresh();
        }
    }

    pub fn history_down(&mut self) {
        if let Some(l) = self.history.down() {
            self.input = TextInput::new(l);
            self.refresh();
        }
    }

    /// Entrée : la ligne part dans l'historique et à l'écran, puis est analysée.
    pub fn submit(&mut self) -> Submit {
        let line = std::mem::take(&mut self.input.text);
        self.input = TextInput::new("");
        self.scroll = 0;
        let parsed = parse(&line);
        if parsed != Parsed::Empty {
            self.history.push(&line);
            if let Some(f) = &self.history_file {
                self.history.save(f);
            }
            self.print([Line::new().push(Tone::Command, format!("› {}", line.trim()))]);
        }
        let submit = match parsed {
            Parsed::Empty => Submit::Done,
            Parsed::Clear => {
                self.output.clear();
                Submit::Done
            }
            Parsed::Help(path) => {
                match help_lines(&path) {
                    Ok(lines) => self.print(lines),
                    Err(e) => self.print([Line::bad(e), Line::dim(t!("console-error-hint"))]),
                }
                Submit::Done
            }
            Parsed::Show(lines) => {
                self.print(lines);
                Submit::Done
            }
            Parsed::Run(cmd) if commands::class(&cmd) == commands::Class::Terminal => Submit::Terminal(cmd),
            Parsed::Run(cmd) if commands::needs_confirmation(&cmd) => Submit::Confirm(cmd),
            Parsed::Run(cmd) => Submit::Run(cmd),
        };
        self.refresh();
        submit
    }

    /// Lance une commande sur un fil à part (une seule à la fois).
    pub fn start(&mut self, cmd: Cmd, lang: crate::i18n::Lang, factory: CtxFactory) {
        if self.job.is_some() {
            self.print([Line::warn(t!("console-busy"))]);
            return;
        }
        let line = self.history.entries.last().cloned().unwrap_or_default();
        self.job = Some(Job::spawn(cmd, line, lang, factory));
    }

    /// En quittant cds : arrête une commande qui ne fait que lire (un `logs -f` ne doit pas
    /// survivre à cds) et attend un peu qu'elle se termine.
    pub fn shutdown(&mut self) {
        if let Some(job) = &self.job {
            job.cancel();
            for _ in 0..20 {
                if self.poll().1.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }

    /// À appeler à chaque tour de la boucle : récupère la sortie de la tâche en cours.
    /// Vrai si quelque chose a changé (à redessiner) ; `Some(ok)` quand une tâche vient de finir.
    pub fn poll(&mut self) -> (bool, Option<bool>) {
        let Some(job) = self.job.as_mut() else { return (false, None) };
        let mut lines = Vec::new();
        let done = job.poll(&mut lines);
        let changed = !lines.is_empty() || done.is_some();
        self.print(lines);
        let finished = done.map(|r| {
            self.job = None;
            match r {
                Ok(0) | Ok(commands::STOPPED) => true,
                Ok(code) => {
                    self.print([Line::warn(t!("console-exit-code", code = code))]);
                    false
                }
                Err(e) => {
                    self.print([Line::bad(e)]);
                    false
                }
            }
        });
        (changed, finished)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dynamic() -> Dynamic {
        Dynamic {
            actions: crate::cli::actions().iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            apps: vec!["Discord".into(), "My App".into()],
        }
    }

    fn names(list: &[Candidate]) -> Vec<&str> {
        list.iter().map(|(n, _)| n.as_str()).collect()
    }

    #[test]
    fn words_quotes_and_escapes() {
        assert_eq!(tokenize("action focus_app \"My App\"").unwrap(), ["action", "focus_app", "My App"]);
        assert_eq!(tokenize("  status  ").unwrap(), ["status"]);
        assert_eq!(tokenize("report -o 'C:\\Users\\me\\r.txt'").unwrap(), ["report", "-o", "C:\\Users\\me\\r.txt"]);
        assert_eq!(tokenize("report -o C:\\Users\\me").unwrap()[2], "C:\\Users\\me", "Windows paths keep their backslashes");
        assert_eq!(tokenize(r#"say \"hi\" a\ b"#).unwrap(), ["say", "\"hi\"", "a b"]);
        assert_eq!(tokenize(r#"x "a""b""#).unwrap(), ["x", "ab"]);
        assert!(tokenize("action focus_app \"My App").unwrap_err().contains("quote"));
        assert_eq!(quote("My App"), "\"My App\"");
        assert_eq!(quote("Discord"), "Discord");
        assert_eq!(tokenize(&format!("x {}", quote("a \"b\""))).unwrap(), ["x", "a \"b\""], "quote and tokenize agree");
    }

    #[test]
    fn lines_are_parsed_with_the_cli_definition() {
        crate::i18n::set(crate::i18n::Lang::En);
        assert_eq!(parse("status"), Parsed::Run(Cmd::Status));
        assert_eq!(parse("cds status"), Parsed::Run(Cmd::Status), "a leading cds is ignored");
        assert_eq!(parse("   "), Parsed::Empty);
        assert_eq!(parse("help config"), Parsed::Help(vec!["config".into()]));
        assert_eq!(parse("config --help"), Parsed::Help(vec!["config".into()]));
        assert_eq!(parse("clear"), Parsed::Clear);
        assert_eq!(
            parse("action focus_app \"My App\""),
            Parsed::Run(Cmd::Action { action: "focus_app".into(), value: Some("My App".into()) })
        );
        match parse("stauts") {
            Parsed::Show(lines) => {
                let text: String = lines.iter().map(Line::text).collect::<Vec<_>>().join("\n");
                assert!(text.contains("status") && text.contains("help"), "typo: suggestion and console hint\n{text}");
                assert!(!text.contains("--help'"), "no CLI-only hint\n{text}");
            }
            other => panic!("{other:?}"),
        }
        match parse("completions bash") {
            Parsed::Show(lines) => assert!(lines[0].text().contains("terminal"), "{lines:?}"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(parse("logs -n abc"), Parsed::Show(_)), "bad value: explained error");
    }

    #[test]
    fn help_comes_from_the_definitions() {
        crate::i18n::set(crate::i18n::Lang::En);
        let all: String = help_lines(&[]).unwrap().iter().map(|l| l.text() + "\n").collect();
        for name in ["status", "config", "update", "help", "clear"] {
            assert!(all.contains(name), "{name} missing\n{all}");
        }
        assert!(
            !all.contains("completions") && !all.lines().any(|l| l.trim_start().starts_with("ui ")),
            "terminal-only commands hidden\n{all}"
        );
        let config: String = help_lines(&["config".into()]).unwrap().iter().map(|l| l.text() + "\n").collect();
        assert!(config.contains("reset") && config.contains("channel"), "{config}");
        assert!(help_lines(&["nope".into()]).unwrap_err().contains("nope"));
        crate::i18n::set(crate::i18n::Lang::Fr);
        let aide: String = help_lines(&[]).unwrap().iter().map(|l| l.text() + "\n").collect();
        assert!(aide.contains("Effacer"), "French help\n{aide}");
        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    fn question_mark_finds_the_closest_help() {
        crate::i18n::set(crate::i18n::Lang::En);
        let reset: String = help_for_input("config reset --y").iter().map(|l| l.text() + "\n").collect();
        assert!(reset.contains("--yes"), "{reset}");
        let action: String = help_for_input("cds action focus_app Disc").iter().map(|l| l.text() + "\n").collect();
        assert!(action.contains("back_to_game"), "positional values: help of the command\n{action}");
        let all: String = help_for_input("").iter().map(|l| l.text() + "\n").collect();
        assert!(all.contains("clear"));
    }

    #[test]
    fn suggestions_follow_the_command_tree() {
        crate::i18n::set(crate::i18n::Lang::En);
        let d = dynamic();
        let (start, first) = suggest("", &d);
        assert_eq!(start, 0);
        let first = names(&first);
        assert!(first.contains(&"status") && first.contains(&"help") && first.contains(&"clear"), "{first:?}");
        assert!(!first.contains(&"completions") && !first.contains(&"ui"), "{first:?}");
        assert_eq!(names(&suggest("con", &d).1), ["config"]);
        let (start, sub) = suggest("config ", &d);
        assert_eq!(start, 7);
        assert!(names(&sub).contains(&"reset") && names(&sub).contains(&"channel"), "{sub:?}");
        assert!(sub.iter().all(|(_, help)| !help.is_empty()), "each suggestion is explained");
        let actions = names(&suggest("action ", &d).1).join(" ");
        assert!(actions.contains("focus_app") && actions.contains("back_to_game"), "{actions}");
        assert_eq!(names(&suggest("action focus_app ", &d).1), ["Discord", "My App"], "apps from the configuration");
        assert_eq!(names(&suggest("action focus_app \"My", &d).1), ["My App"], "inside a quote");
        assert_eq!(names(&suggest("cds sta", &d).1), ["status", "start"], "order of the definition");
        assert!(names(&suggest("help con", &d).1) == ["config"]);
        assert!(suggest("logs -", &d).1.iter().any(|(n, _)| n == "--follow"));
    }

    #[test]
    fn tab_completes_then_cycles() {
        crate::i18n::set(crate::i18n::Lang::En);
        let mut c = Console::new(None, dynamic());
        c.input = TextInput::new("con");
        c.refresh();
        c.tab();
        assert_eq!(c.input.text, "config ", "single choice: taken, with a space");
        c.dynamic.apps = vec!["Discord".into(), "Discovery".into()];
        c.input = TextInput::new("action focus_app D");
        c.refresh();
        c.tab();
        assert_eq!(c.input.text, "action focus_app Disco", "common start first");
        c.tab();
        assert_eq!(c.input.text, "action focus_app Discord", "then each choice in turn");
        c.tab();
        assert_eq!(c.input.text, "action focus_app Discovery");
        c.dynamic = dynamic();
        c.input = TextInput::new("action focus_app My");
        c.refresh();
        c.tab();
        assert_eq!(c.input.text, "action focus_app \"My App\" ", "quoted when needed");
    }

    #[test]
    fn history_up_down_bound_and_file() {
        let mut h = History::default();
        for l in ["status", "status", "", "logs", "config path"] {
            h.push(l);
        }
        assert_eq!(h.entries, ["status", "logs", "config path"], "no empty line, no repeat in a row");
        assert_eq!(h.up("draft").as_deref(), Some("config path"));
        assert_eq!(h.up("").as_deref(), Some("logs"));
        assert_eq!(h.up("").as_deref(), Some("status"));
        assert_eq!(h.up("").as_deref(), Some("status"), "stays on the oldest");
        assert_eq!(h.down().as_deref(), Some("logs"));
        assert_eq!(h.down().as_deref(), Some("config path"));
        assert_eq!(h.down().as_deref(), Some("draft"), "back to what was being typed");
        assert_eq!(h.down(), None);
        for i in 0..MAX_HISTORY + 20 {
            h.push(&format!("c{i}"));
        }
        assert_eq!(h.entries.len(), MAX_HISTORY);
        let path = std::env::temp_dir().join(format!("cds-history-{}", std::process::id())).join(HISTORY_FILE);
        h.save(&path);
        assert_eq!(History::load(&path).entries, h.entries, "kept between sessions");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn submit_routes_each_kind_of_command() {
        crate::i18n::set(crate::i18n::Lang::En);
        let mut c = Console::new(None, dynamic());
        c.input = TextInput::new("config path");
        assert_eq!(c.submit(), Submit::Run(Cmd::Config { command: crate::cli::ConfigCmd::Path }));
        assert_eq!(c.output.last().unwrap().text(), "› config path", "the command is echoed");
        c.input = TextInput::new("config reset");
        assert!(matches!(c.submit(), Submit::Confirm(_)), "destructive: confirmed first");
        c.input = TextInput::new("config reset --yes");
        assert!(matches!(c.submit(), Submit::Run(_)));
        c.input = TextInput::new("update");
        assert!(matches!(c.submit(), Submit::Terminal(_)), "the install needs the terminal");
        c.input = TextInput::new("help");
        assert_eq!(c.submit(), Submit::Done);
        assert!(c.output.iter().any(|l| l.text().contains("clear")));
        c.input = TextInput::new("clear");
        c.submit();
        assert!(c.output.is_empty());
        assert_eq!(c.history.entries.last().map(String::as_str), Some("clear"));
    }

    #[test]
    fn jobs_stream_finish_and_stop() {
        crate::i18n::set(crate::i18n::Lang::En);
        let mut c = Console::new(None, dynamic());
        let factory = || -> CtxFactory {
            Box::new(|| {
                let dir = std::env::temp_dir().join(format!("cds-job-{}", std::process::id()));
                let _ = std::fs::create_dir_all(&dir);
                Ok(Ctx {
                    config_path: dir.join("config.toml"),
                    service: Box::<crate::commands::tests::FakeService>::default(),
                    cancel: Arc::default(),
                })
            })
        };
        c.start(Cmd::Config { command: crate::cli::ConfigCmd::Path }, crate::i18n::Lang::En, factory());
        let mut finished = None;
        for _ in 0..200 {
            if let (_, Some(ok)) = c.poll() {
                finished = Some(ok);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(finished, Some(true));
        assert!(c.output.last().unwrap().text().ends_with("config.toml"), "{:?}", c.output);
        assert!(c.job.is_none());
        // Une commande qui agit ne s'arrête pas en route.
        let job = Job::spawn(Cmd::Start, String::new(), crate::i18n::Lang::En, factory());
        assert!(!job.cancel(), "starting the service is never stopped half-way");
    }
}
