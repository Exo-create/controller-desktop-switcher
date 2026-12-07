//! Autocomplétion dynamique : les scripts des shells appellent
//! `cds __complete --current=<mot en cours> -- <mots déjà tapés>` et affichent
//! une proposition par ligne (`valeur<TAB>explication`).
//!
//! Les commandes et options viennent des définitions clap (toujours à jour) ;
//! les valeurs dynamiques (noms des applications configurées, actions possibles
//! sur ce système) sont calculées à chaque appui sur Tab.

use clap::Command;

use crate::cli::{actions, ShellKind};

/// Préfixe de l'argument qui porte le mot en cours (toujours non vide, même pour un mot vide :
/// Windows PowerShell 5.1 supprime les arguments vides des programmes externes).
pub const CURRENT_FLAG: &str = "--current=";

/// Proposition : valeur et explication courte.
pub type Candidate = (String, String);

/// Valeurs qui ne dépendent pas de clap : actions, applications, numéros.
pub struct Dynamic {
    pub actions: Vec<(String, String)>,
    pub apps: Vec<String>,
}

impl Dynamic {
    /// Valeurs réelles : actions de ce système, applications du fichier de configuration.
    pub fn current() -> Dynamic {
        let apps = crate::commands::config_path()
            .ok()
            .and_then(|p| config::load(&p).ok())
            .map(|l| l.config.apps.into_iter().map(|a| a.name).collect())
            .unwrap_or_default();
        Dynamic { actions: actions().iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), apps }
    }
}

/// Point d'entrée de `cds __complete` : `args` sont les arguments après `__complete`.
pub fn run(args: &[String]) -> String {
    let current = args.iter().find_map(|a| a.strip_prefix(CURRENT_FLAG)).unwrap_or("").to_string();
    let words: Vec<String> = match args.iter().position(|a| a == "--") {
        Some(i) => args[i + 1..].to_vec(),
        None => Vec::new(),
    };
    let mut cmd = crate::cli::command();
    cmd.build();
    let mut out = String::new();
    for (value, help) in candidates(&cmd, &words, &current, &Dynamic::current()) {
        out.push_str(&value);
        if !help.is_empty() {
            out.push('\t');
            out.push_str(&help.replace(['\t', '\n'], " "));
        }
        out.push('\n');
    }
    out
}

/// Première ligne d'un texte d'aide de clap.
pub fn text(s: Option<&clap::builder::StyledStr>) -> String {
    s.map(|s| s.to_string().lines().next().unwrap_or("").to_string()).unwrap_or_default()
}

/// Où mènent les mots déjà tapés dans l'arbre des commandes (partagé par l'autocomplétion
/// des shells et la console intégrée).
pub struct Walk<'a> {
    /// Commande atteinte (`config reset`…).
    pub node: &'a Command,
    /// Noms des commandes traversées (sans « cds »).
    pub path: Vec<String>,
    /// Valeurs positionnelles déjà tapées.
    pub positionals: Vec<String>,
    /// Le dernier mot est une option qui attend sa valeur (« -n », « --output »).
    pub expects_value: bool,
    /// Options déjà tapées (forme longue, sans tirets, quand elle existe).
    pub used: Vec<String>,
}

/// Suit les mots `done` dans l'arbre des commandes.
pub fn walk<'a>(root: &'a Command, done: &[String]) -> Walk<'a> {
    let mut w = Walk { node: root, path: Vec::new(), positionals: Vec::new(), expects_value: false, used: Vec::new() };
    for word in done {
        if w.expects_value {
            w.expects_value = false;
            continue;
        }
        if word.starts_with('-') {
            let name = word.split('=').next().unwrap_or(word);
            let arg = w.node.get_arguments().find(|a| {
                name.strip_prefix("--").is_some_and(|l| a.get_long() == Some(l))
                    || (name.len() == 2 && !name.starts_with("--") && a.get_short().is_some_and(|s| name.ends_with(s)))
            });
            if let Some(a) = arg {
                w.used.push(a.get_id().to_string());
                // Une option qui attend une valeur séparée (« -n 40 », « --output fichier »).
                w.expects_value = !word.contains('=') && a.get_action().takes_values();
            }
            continue;
        }
        if w.positionals.is_empty() {
            if let Some(sub) = w.node.find_subcommand(word) {
                w.node = sub;
                w.path.push(sub.get_name().to_string());
                continue;
            }
        }
        w.positionals.push(word.clone());
    }
    w
}

/// Propositions pour `current`, après les mots `done` (sans « cds »).
pub fn candidates(root: &Command, done: &[String], current: &str, dynamic: &Dynamic) -> Vec<Candidate> {
    let w = walk(root, done);
    let node = w.node;
    if w.expects_value {
        // Valeur d'option (fichier, nombre) : laisser le shell proposer des fichiers.
        return Vec::new();
    }

    let mut all: Vec<Candidate> = Vec::new();
    if current.starts_with('-') {
        for a in node.get_arguments().filter(|a| !a.is_positional() && !a.is_hide_set()) {
            if let Some(l) = a.get_long() {
                all.push((format!("--{l}"), text(a.get_help())));
            }
            if let Some(s) = a.get_short() {
                all.push((format!("-{s}"), text(a.get_help())));
            }
        }
    } else if node.has_subcommands() && w.positionals.is_empty() {
        for sub in node.get_subcommands().filter(|s| !s.is_hide_set()) {
            all.push((sub.get_name().to_string(), text(sub.get_about())));
        }
    } else {
        all = positional_values(node, &w.path, &w.positionals, dynamic);
    }
    let low = current.to_lowercase();
    all.retain(|(v, _)| v.to_lowercase().starts_with(&low));
    all
}

/// Valeurs du prochain argument positionnel.
pub fn positional_values(node: &Command, path: &[String], before: &[String], dynamic: &Dynamic) -> Vec<Candidate> {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    if path == ["action"] {
        return match before {
            [] => dynamic.actions.clone(),
            [a] if a == "focus_app" => dynamic.apps.iter().map(|n| (n.clone(), t!("cli-complete-app").into())).collect(),
            [a] if a == "workspace" => (1..=10).map(|n| (n.to_string(), t!("action-workspace", n = n))).collect(),
            _ => Vec::new(),
        };
    }
    // Sinon : valeurs déclarées dans clap (shell, on / off…).
    node.get_positionals()
        .nth(before.len())
        .map(|arg| {
            arg.get_possible_values().iter().filter(|v| !v.is_hide_set()).map(|v| (v.get_name().to_string(), text(v.get_help()))).collect()
        })
        .unwrap_or_default()
}

// ---- scripts des shells ------------------------------------------------------

const BASH: &str = r#"# bash completion for cds (Controller Desktop Switcher)
_cds() {
    local cur="${COMP_WORDS[COMP_CWORD]}" line value
    local IFS=$'\n'
    COMPREPLY=()
    for line in $(cds __complete "--current=${cur}" -- "${COMP_WORDS[@]:1:COMP_CWORD-1}" 2>/dev/null); do
        value="${line%%$'\t'*}"
        COMPREPLY+=("$(printf '%q' "${value}")")
    done
}
complete -o default -F _cds cds
"#;

const ZSH: &str = r#"#compdef cds
# zsh completion for cds (Controller Desktop Switcher)
_cds() {
    local -a items
    local line value desc
    for line in "${(@f)$(cds __complete "--current=${words[CURRENT]}" -- "${(@)words[2,CURRENT-1]}" 2>/dev/null)}"; do
        [[ -z "$line" ]] && continue
        value="${line%%$'\t'*}"
        desc=""
        [[ "$line" == *$'\t'* ]] && desc="${line#*$'\t'}"
        items+=("${value//:/\\:}:${desc}")
    done
    if (( ${#items} )); then
        _describe -t cds-values 'cds' items
    else
        _files
    fi
}
if [[ "${zsh_eval_context[-1]}" == loadautofunc ]]; then
    _cds "$@"
else
    compdef _cds cds
fi
"#;

const FISH: &str = r#"# fish completion for cds (Controller Desktop Switcher)
function __cds_complete
    set -l done (commandline -opc)
    set -e done[1]
    cds __complete "--current="(commandline -ct) -- $done 2>/dev/null
end
complete -c cds -f -a '(__cds_complete)'
"#;

const POWERSHELL: &str = r#"# PowerShell completion for cds (Controller Desktop Switcher)
Register-ArgumentCompleter -Native -CommandName 'cds', 'cds.exe' -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)
    # Mots déjà terminés : ceux qui finissent avant le curseur (le mot en cours est à part).
    $done = @($commandAst.CommandElements | Select-Object -Skip 1 |
        Where-Object { $_.Extent.EndOffset -lt $cursorPosition } |
        ForEach-Object { $_.ToString().Trim("'", '"') })
    & cds.exe __complete "--current=$wordToComplete" -- @done 2>$null | ForEach-Object {
        $parts = $_ -split "`t", 2
        $value = $parts[0]
        $help = if ($parts.Count -gt 1 -and $parts[1]) { $parts[1] } else { $value }
        $text = if ($value -match '\s') { "'" + $value + "'" } else { $value }
        [System.Management.Automation.CompletionResult]::new($text, $value, 'ParameterValue', $help)
    }
}
"#;

/// Script d'autocomplétion pour un shell.
pub fn script(shell: ShellKind) -> &'static str {
    match shell {
        ShellKind::Bash => BASH,
        ShellKind::Zsh => ZSH,
        ShellKind::Fish => FISH,
        ShellKind::Powershell => POWERSHELL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dynamic() -> Dynamic {
        Dynamic {
            actions: vec![("focus_app".into(), "bring an app".into()), ("back_to_game".into(), "go back".into())],
            apps: vec!["Discord".into(), "Google Chrome".into()],
        }
    }

    fn values(done: &[&str], current: &str) -> Vec<String> {
        let mut cmd = crate::cli::command();
        cmd.build();
        let done: Vec<String> = done.iter().map(std::string::ToString::to_string).collect();
        candidates(&cmd, &done, current, &dynamic()).into_iter().map(|(v, _)| v).collect()
    }

    #[test]
    fn commands_with_descriptions() {
        let v = values(&[], "");
        for c in ["status", "start", "action", "update", "config", "completions"] {
            assert!(v.contains(&c.to_string()), "{c} in {v:?}");
        }
        assert_eq!(values(&[], "st"), vec!["status", "start", "stop"]);
        let mut cmd = crate::cli::command();
        cmd.build();
        let all = candidates(&cmd, &[], "upd", &dynamic());
        assert!(all[0].1.contains("new version"), "{all:?}");
    }

    #[test]
    fn dynamic_actions_and_app_names() {
        assert_eq!(values(&["action"], ""), vec!["focus_app", "back_to_game"]);
        assert_eq!(values(&["action", "focus_app"], ""), vec!["Discord", "Google Chrome"]);
        assert_eq!(values(&["action", "focus_app"], "goo"), vec!["Google Chrome"], "case-insensitive");
        assert!(values(&["action", "focus_app", "Discord"], "").is_empty(), "nothing after the app");
        assert_eq!(values(&["action", "workspace"], "1").first().map(String::as_str), Some("1"));
    }

    #[test]
    fn nested_subcommands_options_and_values() {
        assert!(values(&["config"], "").contains(&"updates".to_string()));
        assert_eq!(values(&["config", "updates"], ""), vec!["off", "ask", "auto"]);
        assert_eq!(values(&["completions"], "p"), vec!["powershell"]);
        let flags = values(&["logs"], "--");
        assert!(flags.contains(&"--follow".to_string()) && flags.contains(&"--lines".to_string()), "{flags:?}");
        assert!(values(&["logs", "-n"], "").is_empty(), "a number is expected: no proposal");
        assert_eq!(values(&["logs", "-n", "20"], "--f"), vec!["--follow"]);
        assert!(values(&["help"], "sta").contains(&"status".to_string()), "cds help <command>");
    }

    #[test]
    fn hidden_and_unknown_words() {
        assert!(!values(&[], "__").iter().any(|v| v.starts_with("__")), "the hidden command is never proposed");
        assert!(values(&["nonsense"], "").is_empty());
    }

    #[test]
    fn protocol_output() {
        let out = run(&["--current=sta".into(), "--".into()]);
        assert!(out.lines().any(|l| l.starts_with("status\t")), "{out}");
        for shell in [ShellKind::Bash, ShellKind::Zsh, ShellKind::Fish, ShellKind::Powershell] {
            assert!(script(shell).contains("__complete") && script(shell).contains(CURRENT_FLAG), "{shell:?}");
        }
    }
}
