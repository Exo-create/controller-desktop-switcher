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
use crate::complete::Dynamic;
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
    /// Commande commencée mais pas finie (« config », « action ») : chemin reconnu.
    Incomplete(Vec<String>),
    /// Rien à exécuter : lignes à afficher (erreur expliquée, version…).
    Show(Vec<Line>),
}

/// La ligne fait-elle quelque chose avec Entrée (commande complète, aide, effacer) ?
pub fn runnable(line: &str) -> bool {
    matches!(parse(line), Parsed::Run(_) | Parsed::Help(_) | Parsed::Clear)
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
            clap::error::ErrorKind::DisplayHelp => Parsed::Help(words.iter().take_while(|w| !w.starts_with('-')).cloned().collect()),
            clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
            | clap::error::ErrorKind::MissingRequiredArgument
            | clap::error::ErrorKind::MissingSubcommand => {
                Parsed::Incomplete(words.iter().take_while(|w| !w.starts_with('-')).cloned().collect())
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
            .map(|c| (c.get_name().to_string(), c.get_about().map(std::string::ToString::to_string).unwrap_or_default()))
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

// ---- liste des commandes -----------------------------------------------------------

/// Groupe d'une proposition (titres de la liste quand rien n'est tapé).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Recent,
    Service,
    Diagnostics,
    Configuration,
    Updates,
    Actions,
    Console,
    /// Suite d'une commande commencée (sous-commandes, valeurs, options).
    Next,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Group::Recent => t!("console-group-recent"),
            Group::Service => t!("console-group-service"),
            Group::Diagnostics => t!("console-group-diagnostics"),
            Group::Configuration => t!("console-group-configuration"),
            Group::Updates => t!("console-group-updates"),
            Group::Actions => t!("console-group-actions"),
            Group::Console => t!("console-group-console"),
            Group::Next => t!("console-group-next"),
        }
    }

    fn of(name: &str) -> Group {
        match name {
            "status" | "start" | "stop" | "restart" => Group::Service,
            "check" | "logs" | "report" => Group::Diagnostics,
            "config" => Group::Configuration,
            "update" => Group::Updates,
            "action" => Group::Actions,
            _ => Group::Console,
        }
    }
}

/// Une proposition de la liste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Ce qui remplace le mot en cours (toute la ligne pour une commande récente).
    pub insert: String,
    /// Forme affichée : « logs [-f] [-n N] », « config › », « -f, --follow ».
    pub form: String,
    pub help: String,
    pub group: Group,
    /// Remplace toute la ligne (commande récente).
    pub whole_line: bool,
    /// Une fois prise, la ligne fait quelque chose avec Entrée (sinon : il reste à choisir).
    pub runs: bool,
    /// Après cette valeur, une autre est à choisir (focus_app → l'application).
    pub more: bool,
    /// Commande que décrit le panneau de détail.
    pub path: Vec<String>,
}

/// Correspondance avec ce qui est tapé : 0 = commence pareil, 1 = contient, 2 = trouvé dans
/// l'explication (« journal » trouve `logs`) ; `None` : écartée.
fn score(typed: &str, name: &str, help: &str) -> Option<u8> {
    if typed.is_empty() {
        return Some(0);
    }
    let (t, n) = (typed.to_lowercase(), name.to_lowercase());
    if n.starts_with(&t) {
        Some(0)
    } else if n.contains(&t) {
        Some(1)
    } else if t.chars().count() >= 4 && help.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&t)) {
        Some(2)
    } else {
        None
    }
}

fn value_name(a: &clap::Arg) -> String {
    a.get_value_names()
        .and_then(|v| v.first())
        .map(std::string::ToString::to_string)
        .unwrap_or_else(|| a.get_id().to_string().to_uppercase())
}

fn shown_args(cmd: &clap::Command) -> impl Iterator<Item = &clap::Arg> {
    cmd.get_arguments().filter(|a| !a.is_hide_set() && !matches!(a.get_id().as_str(), "help" | "version"))
}

/// Paramètre dans la forme d'une commande : `<obligatoire>`, `[facultatif]`, `[-f]`, `[-n LINES]`.
fn arg_form(a: &clap::Arg) -> String {
    if a.is_positional() {
        let n = value_name(a).to_lowercase();
        return if a.is_required_set() { format!("<{n}>") } else { format!("[{n}]") };
    }
    let flag = a.get_short().map(|s| format!("-{s}")).or_else(|| a.get_long().map(|l| format!("--{l}"))).unwrap_or_default();
    if a.get_action().takes_values() {
        format!("[{flag} {}]", value_name(a))
    } else {
        format!("[{flag}]")
    }
}

/// Option telle que listée : « -f, --follow », « -n, --lines LINES ».
fn option_form(a: &clap::Arg) -> String {
    let mut names = Vec::new();
    names.extend(a.get_short().map(|s| format!("-{s}")));
    names.extend(a.get_long().map(|l| format!("--{l}")));
    let mut f = names.join(", ");
    if a.get_action().takes_values() {
        f.push(' ');
        f.push_str(&value_name(a));
    }
    f
}

/// Forme découpée pour la colorer : nom et sous-commandes, `<obligatoire>`, `[facultatif]`
/// et options (`-f`, `--follow`), « › » (il y a des sous-commandes).
pub fn form_spans(form: &str) -> Vec<(Tone, String)> {
    let mut spans = Vec::new();
    let mut depth = 0i32; // dans des crochets : « [-n N] » reste facultatif en entier
    for (i, word) in form.split(' ').enumerate() {
        if i > 0 {
            spans.push((Tone::Plain, " ".to_string()));
        }
        let tone = if depth > 0 || word.starts_with('[') || word.starts_with('-') {
            Tone::Optional
        } else if word.starts_with('<') {
            Tone::Required
        } else {
            Tone::Command
        };
        depth += word.matches('[').count() as i32 - word.matches(']').count() as i32;
        spans.push((tone, word.to_string()));
    }
    spans
}

fn form_line(indent: &str, form: &str) -> Line {
    let mut line = Line::new().push(Tone::Plain, indent);
    for (tone, text) in form_spans(form) {
        line = line.push(tone, text);
    }
    line
}

/// Forme d'une commande : son nom puis ses paramètres ; « › » si elle a des sous-commandes.
pub fn form_of(cmd: &clap::Command) -> String {
    let mut parts = vec![cmd.get_name().to_string()];
    if cmd.has_subcommands() {
        parts.push("›".into());
    } else {
        parts.extend(shown_args(cmd).map(arg_form));
    }
    parts.join(" ")
}

fn own_form(name: &str) -> String {
    if name == "help" {
        format!("help [{}]", t!("console-arg-command"))
    } else {
        name.to_string()
    }
}

/// Chemin de commande d'une ligne (« config reset --yes » → config reset).
fn path_of_line(root: &clap::Command, line: &str) -> Vec<String> {
    let words = without_cds(tokenize(line).unwrap_or_default());
    if words.first().is_some_and(|w| OWN.contains(&w.as_str())) {
        return vec![words[0].clone()];
    }
    crate::complete::walk(root, &words).path
}

/// Propositions pour la ligne jusqu'au curseur : début du mot remplacé (en caractères) et
/// liste, de la meilleure à la moins bonne. Rien de tapé : toutes les commandes, par groupe,
/// les récentes d'abord.
pub fn entries(before_cursor: &str, dynamic: &Dynamic, history: &History) -> (usize, Vec<Entry>) {
    let (words, _, trailing) = scan(before_cursor);
    let cursor = before_cursor.chars().count();
    let (done, current, start): (Vec<String>, String, usize) = match (trailing, words.split_last()) {
        (false, Some((last, rest))) => (rest.iter().map(|w| w.text.clone()).collect(), last.text.clone(), last.start),
        _ => (words.iter().map(|w| w.text.clone()).collect(), String::new(), cursor),
    };
    let done = without_cds(done);
    let mut root = crate::cli::command();
    root.build();
    let entry = |insert: &str, form: String, help: String, group: Group, path: Vec<String>| Entry {
        insert: insert.to_string(),
        form,
        help,
        group,
        whole_line: false,
        runs: false,
        more: false,
        path,
    };
    let mut scored: Vec<(u8, Entry)> = Vec::new();
    match done.first().map(String::as_str) {
        None => {
            // Commandes récentes (les plus récentes d'abord, sans doublon).
            let mut seen: Vec<&String> = Vec::new();
            for line in history.entries.iter().rev() {
                if seen.contains(&line) || seen.len() >= 5 {
                    continue;
                }
                seen.push(line);
                if let Some(sc) = score(&current, line, "") {
                    let mut e = entry(line, line.clone(), t!("console-recent").into(), Group::Recent, path_of_line(&root, line));
                    e.whole_line = true;
                    scored.push((sc, e));
                }
            }
            for sub in
                root.get_subcommands().filter(|c| !c.is_hide_set() && c.get_name() != "help" && !commands::console_hidden(c.get_name()))
            {
                let about = crate::complete::text(sub.get_about());
                if let Some(sc) = score(&current, sub.get_name(), &about) {
                    scored.push((
                        sc,
                        entry(sub.get_name(), form_of(sub), about, Group::of(sub.get_name()), vec![sub.get_name().to_string()]),
                    ));
                }
            }
            for name in OWN {
                if let Some(sc) = score(&current, name, own_text(name)) {
                    scored.push((sc, entry(name, own_form(name), own_text(name).into(), Group::Console, vec![name.to_string()])));
                }
            }
        }
        // « help <commande> » : les noms des commandes.
        Some("help") if done.len() == 1 => {
            for sub in
                root.get_subcommands().filter(|c| !c.is_hide_set() && c.get_name() != "help" && !commands::console_hidden(c.get_name()))
            {
                let about = crate::complete::text(sub.get_about());
                if let Some(sc) = score(&current, sub.get_name(), &about) {
                    scored.push((sc, entry(sub.get_name(), form_of(sub), about, Group::Next, vec![sub.get_name().to_string()])));
                }
            }
        }
        Some(first) if OWN.contains(&first) || commands::console_hidden(first) => {}
        Some(_) => {
            let w = crate::complete::walk(&root, &done);
            if !w.expects_value {
                if w.node.has_subcommands() && w.positionals.is_empty() {
                    for sub in w.node.get_subcommands().filter(|c| !c.is_hide_set() && c.get_name() != "help") {
                        let about = crate::complete::text(sub.get_about());
                        if let Some(sc) = score(&current, sub.get_name(), &about) {
                            let mut path = w.path.clone();
                            path.push(sub.get_name().to_string());
                            scored.push((sc, entry(sub.get_name(), form_of(sub), about, Group::Next, path)));
                        }
                    }
                } else {
                    if !current.starts_with('-') {
                        for (value, help) in crate::complete::positional_values(w.node, &w.path, &w.positionals, dynamic) {
                            if let Some(sc) = score(&current, &value, &help) {
                                let mut e = entry(&value, value.clone(), help, Group::Next, w.path.clone());
                                // Il reste une valeur à choisir après celle-ci (focus_app → l'app) :
                                // Entrée passera à ce choix au lieu d'exécuter.
                                let mut next = w.positionals.clone();
                                next.push(value.clone());
                                e.more = !crate::complete::positional_values(w.node, &w.path, &next, dynamic).is_empty();
                                scored.push((sc, e));
                            }
                        }
                    }
                    // Options pas encore tapées.
                    let typed = current.trim_start_matches('-');
                    for a in shown_args(w.node).filter(|a| !a.is_positional() && !w.used.contains(&a.get_id().to_string())) {
                        let insert =
                            a.get_long().map(|l| format!("--{l}")).or_else(|| a.get_short().map(|s| format!("-{s}"))).unwrap_or_default();
                        let help = crate::complete::text(a.get_help());
                        let sc = if current.is_empty() || current.starts_with('-') {
                            score(typed, insert.trim_start_matches('-'), &help)
                        } else {
                            None
                        };
                        if let Some(sc) = sc {
                            scored.push((sc + 1, entry(&insert, option_form(a), help, Group::Next, w.path.clone())));
                        }
                    }
                }
            }
        }
    }
    // Meilleures correspondances d'abord ; rien de tapé : par groupe (ordre de la définition).
    scored.sort_by_key(|(sc, e)| if current.is_empty() { (0, e.group) } else { (*sc, e.group) });
    let typed_before: String = before_cursor.chars().take(start).collect();
    let list = scored
        .into_iter()
        .map(|(_, mut e)| {
            let line = if e.whole_line { e.insert.clone() } else { format!("{typed_before}{}", quote(&e.insert)) };
            e.runs = !e.more && runnable(&line);
            e
        })
        .collect();
    (start, list)
}

/// Panneau de détail : à quoi sert la commande, sa forme, ses paramètres (obligatoires,
/// facultatifs, valeurs acceptées), ce qu'elle change, un exemple. Tout vient de la définition.
pub fn details(path: &[String], dynamic: &Dynamic) -> Vec<Line> {
    let mut root = crate::cli::command();
    root.build();
    let Some(first) = path.first() else { return vec![Line::dim(t!("console-detail-empty"))] };
    if OWN.contains(&first.as_str()) {
        return vec![Line::new().push(Tone::Command, own_form(first)), Line::plain(own_text(first))];
    }
    let mut node = &root;
    for name in path {
        match node.find_subcommand(name) {
            Some(n) => node = n,
            None => break,
        }
    }
    let mut lines = vec![
        form_line("", format!("{} {}", path[..path.len().saturating_sub(1)].join(" "), form_of(node)).trim()),
        Line::plain(crate::complete::text(node.get_long_about().or(node.get_about()))),
    ];
    if node.has_subcommands() {
        lines.push(Line::new());
        lines.push(Line::heading(t!("console-detail-choose")));
        for sub in node.get_subcommands().filter(|c| !c.is_hide_set() && c.get_name() != "help") {
            lines.push(
                Line::new()
                    .push(Tone::Command, format!("  {:<9}", sub.get_name()))
                    .push(Tone::Plain, crate::complete::text(sub.get_about())),
            );
        }
        return lines;
    }
    let positionals: Vec<&clap::Arg> = shown_args(node).filter(|a| a.is_positional()).collect();
    let options: Vec<&clap::Arg> = shown_args(node).filter(|a| !a.is_positional()).collect();
    if !positionals.is_empty() {
        lines.push(Line::new());
        lines.push(Line::heading(t!("console-detail-parameters")));
        for (i, a) in positionals.iter().enumerate() {
            let need = if a.is_required_set() { t!("console-detail-required") } else { t!("console-detail-optional") };
            lines.push(
                form_line("  ", &arg_form(a))
                    .push(Tone::Dim, format!("  {need} · "))
                    .push(Tone::Plain, crate::complete::text(a.get_help())),
            );
            let before: Vec<String> = Vec::new();
            let values: Vec<String> = if i == 0 {
                crate::complete::positional_values(node, path, &before, dynamic).into_iter().map(|(v, _)| v).collect()
            } else {
                Vec::new()
            };
            if !values.is_empty() {
                lines.push(
                    Line::new().push(Tone::Dim, format!("    {} ", t!("console-detail-values"))).push(Tone::Plain, values.join(", ")),
                );
            }
        }
    }
    if !options.is_empty() {
        lines.push(Line::new());
        lines.push(Line::heading(t!("console-detail-options")));
        for a in options {
            // Valeur par défaut : seulement pour une option qui prend une valeur (pas « false »).
            let default: Vec<String> = if a.get_action().takes_values() {
                a.get_default_values().iter().map(|v| v.to_string_lossy().into_owned()).collect()
            } else {
                Vec::new()
            };
            let mut l = Line::new()
                .push(Tone::Plain, "  ")
                .push(Tone::Optional, option_form(a))
                .push(Tone::Plain, format!("  {}", crate::complete::text(a.get_help())));
            if !default.is_empty() {
                l = l.push(Tone::Dim, format!(" ({} {})", t!("console-detail-default"), default.join(", ")));
            }
            lines.push(l);
        }
    }
    lines.push(Line::new());
    if let Some(class) = path_class(path) {
        let (tone, text) = match class {
            commands::Class::Read => (Tone::Ok, t!("console-class-read")),
            commands::Class::Config => (Tone::Warn, t!("console-class-config")),
            commands::Class::Act => (Tone::Warn, t!("console-class-act")),
            commands::Class::Destructive => (Tone::Bad, t!("console-class-destructive")),
            commands::Class::Terminal => (Tone::Warn, t!("console-class-terminal")),
        };
        lines.push(Line::new().push(tone, text));
    }
    let wanted = format!("cds {}", path.join(" "));
    for (example, what) in crate::cli::example_list() {
        if example == wanted || example.starts_with(&format!("{wanted} ")) {
            lines.push(
                Line::new()
                    .push(Tone::Dim, format!("{} ", t!("console-detail-example")))
                    .push(Tone::Command, example.trim_start_matches("cds ").to_string())
                    .push(Tone::Dim, format!("  {what}")),
            );
        }
    }
    lines
}

/// Nature d'une commande d'après son chemin (badge du détail) : la commande seule, ou avec
/// une valeur quelconque si elle en attend une (« action x »).
fn path_class(path: &[String]) -> Option<commands::Class> {
    let line = path.join(" ");
    [line.clone(), format!("{line} x")].iter().find_map(|l| match parse(l) {
        Parsed::Run(cmd) => Some(commands::class(&cmd)),
        _ => None,
    })
}

/// Rangées d'écran d'une ligne de `width` colonnes (une ligne longue en prend plusieurs).
pub fn rows_of(line: &Line, width: usize) -> usize {
    line.text().chars().count().div_ceil(width.max(1)).max(1)
}

/// Défilement maximal : quand les premières lignes remplissent la place, on ne remonte plus.
pub fn max_scroll(output: &[Line], width: usize, height: usize) -> usize {
    let mut rows = 0;
    let mut fit = 0;
    for l in output {
        let need = rows_of(l, width);
        if rows + need > height {
            break;
        }
        rows += need;
        fit += 1;
    }
    output.len() - fit
}

// ---- historique --------------------------------------------------------------------

/// Commandes déjà tapées (proposées en tête de liste, gardées entre les sessions).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct History {
    pub entries: Vec<String>,
}

impl History {
    /// Ajoute une commande : ni ligne vide, ni deux fois la même de suite ; bornée.
    pub fn push(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() || self.entries.last().is_some_and(|l| l == line) {
            return;
        }
        self.entries.push(line.to_string());
        if self.entries.len() > MAX_HISTORY {
            let extra = self.entries.len() - MAX_HISTORY;
            self.entries.drain(..extra);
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
    /// La ligne de commande a le focus : les touches s'y écrivent (sinon Tab et ←/→
    /// changent d'onglet comme ailleurs).
    pub focused: bool,
    pub output: Vec<Line>,
    /// Lignes remontées depuis le bas (0 : on suit la fin).
    pub scroll: usize,
    pub history: History,
    /// Propositions pour la ligne en cours (toutes les commandes si elle est vide).
    pub entries: Vec<Entry>,
    /// Début (en caractères) du mot que remplacent les propositions.
    pub start: usize,
    /// Proposition en surbrillance.
    pub sel: usize,
    /// La surbrillance a été déplacée avec ↑ / ↓ (Entrée prend alors la proposition).
    pub moved: bool,
    /// Lignes du détail remontées (molette sur le panneau Détail).
    pub detail_scroll: u16,
    /// Place des résultats à l'écran (largeur, hauteur), notée au dernier dessin : le
    /// défilement s'arrête quand le haut est affiché.
    pub view: std::cell::Cell<(u16, u16)>,
    /// Défilement maximal du détail, noté au dernier dessin.
    pub detail_max: std::cell::Cell<u16>,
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
            focused: false,
            output: Vec::new(),
            scroll: 0,
            history,
            entries: Vec::new(),
            start: 0,
            sel: 0,
            moved: false,
            detail_scroll: 0,
            view: std::cell::Cell::new((80, 10)),
            detail_max: std::cell::Cell::new(0),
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

    /// Propositions recalculées après une modification de la ligne.
    pub fn refresh(&mut self) {
        let (start, list) = entries(self.input.before_cursor(), &self.dynamic, &self.history);
        self.start = start;
        self.entries = list;
        self.sel = 0;
        self.moved = false;
        self.detail_scroll = 0;
    }

    /// ↑ / ↓ dans la liste.
    pub fn select(&mut self, down: bool) {
        if self.entries.is_empty() {
            return;
        }
        self.sel = if down { (self.sel + 1).min(self.entries.len() - 1) } else { self.sel.saturating_sub(1) };
        self.moved = true;
        self.detail_scroll = 0;
    }

    /// Fait défiler les résultats (positif : vers le haut), sans dépasser le début.
    pub fn scroll_by(&mut self, delta: i64) {
        let (w, h) = self.view.get();
        let max = max_scroll(&self.output, w as usize, h as usize) as i64;
        self.scroll = (self.scroll as i64 + delta).clamp(0, max) as usize;
    }

    /// Fait défiler le détail (positif : vers le bas), sans dépasser la fin.
    pub fn scroll_details(&mut self, delta: i64) {
        self.detail_scroll = (self.detail_scroll as i64 + delta).clamp(0, self.detail_max.get() as i64) as u16;
    }

    /// Proposition en surbrillance.
    pub fn selected(&self) -> Option<&Entry> {
        self.entries.get(self.sel)
    }

    /// Ce que Tab ajouterait, affiché en gris après le curseur.
    pub fn ghost(&self) -> Option<String> {
        let e = self.selected()?;
        if self.input.before_cursor().len() != self.input.text.len() {
            return None;
        }
        let typed: String = if e.whole_line { self.input.text.clone() } else { self.input.text.chars().skip(self.start).collect() };
        let low = typed.to_lowercase();
        // Valeur à mettre entre guillemets (« My App ») : la suite de la valeur elle-même,
        // tant que l'utilisateur n'a pas ouvert la guillemet.
        let insert = if e.whole_line || !typed.starts_with('"') { e.insert.clone() } else { quote(&e.insert) };
        (insert.to_lowercase().starts_with(&low) && insert.chars().count() > typed.chars().count())
            .then(|| insert.chars().skip(typed.chars().count()).collect())
    }

    /// Tab (ou un clic) : la proposition en surbrillance remplace le mot en cours.
    pub fn accept(&mut self) {
        let Some(e) = self.selected().cloned() else { return };
        if e.whole_line {
            self.input = TextInput::new(e.insert.as_str());
        } else {
            self.input.replace_before_cursor(self.start, &format!("{} ", quote(&e.insert)));
        }
        self.refresh();
    }

    /// Entrée : une commande complète tapée s'exécute ; sinon la proposition en surbrillance
    /// est prise, et s'exécute si la commande est alors complète (sinon on choisit la suite).
    pub fn enter(&mut self) -> Submit {
        let line = self.input.text.trim().to_string();
        if !self.moved && !line.is_empty() && runnable(&line) {
            return self.submit();
        }
        if let Some(e) = self.selected().cloned() {
            self.accept();
            return if e.runs { self.submit() } else { Submit::Done };
        }
        self.submit()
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
            Parsed::Incomplete(path) => {
                self.print([Line::warn(t!("console-incomplete"))]);
                self.input = TextInput::new(format!("{} ", path.join(" ")).trim_start());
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
mod tests;
