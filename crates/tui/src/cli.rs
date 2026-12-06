//! Ligne de commande de `cds` : sans commande, l'interface ; sinon une commande.
//!
//! Les définitions (clap) servent à la fois à l'aide, à l'analyse des arguments
//! et à l'autocomplétion (`complete.rs`), pour que les trois restent d'accord.

use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::Command;

use clap::builder::styling::{AnsiColor, Effects, Styles};
use clap::{Parser, Subcommand, ValueEnum};
use config::Config;

use crate::commands::{self, Ctx};
use crate::output::{Line, Out, TermOut, Tone};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const STYLES: Styles = Styles::styled()
    .header(AnsiColor::Yellow.on_default().effects(Effects::BOLD))
    .usage(AnsiColor::Yellow.on_default().effects(Effects::BOLD))
    .literal(AnsiColor::Cyan.on_default().effects(Effects::BOLD))
    .placeholder(AnsiColor::Green.on_default())
    .valid(AnsiColor::Cyan.on_default())
    .invalid(AnsiColor::Red.on_default().effects(Effects::BOLD))
    .error(AnsiColor::Red.on_default().effects(Effects::BOLD));

/// Exemples en fin d'aide, dans la langue courante.
/// Exemples de la plateforme (commande, explication) : l'aide de `cds` et la console les montrent.
pub fn example_list() -> Vec<(String, String)> {
    let lines = if cfg!(windows) { t!("cli-examples-windows") } else { t!("cli-examples-linux") };
    lines
        .lines()
        .filter_map(|l| {
            // Colonnes séparées par au moins deux espaces.
            let l = l.trim();
            let split = l.find("  ")?;
            Some((l[..split].trim().to_string(), l[split..].trim().to_string()))
        })
        .collect()
}

fn examples() -> String {
    let lines = if cfg!(windows) { t!("cli-examples-windows") } else { t!("cli-examples-linux") };
    let body: String = lines.lines().map(|l| format!("  {l}\n")).collect();
    let footer = if cfg!(windows) { t!("cli-examples-footer-windows") } else { t!("cli-examples-footer-linux") };
    format!("\x1b[1;33m{}\x1b[0m\n{body}\n{footer}", t!("cli-examples-heading"))
}

#[derive(Parser, Debug)]
#[command(
    name = "cds",
    version,
    styles = STYLES,
    max_term_width = 100
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Cmd>,
}

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum Cmd {
    /// Open the settings window (same as cds without a command)
    Ui,
    /// Show the service, controllers, shortcuts and configuration at a glance
    Status,
    /// Start the background service
    Start,
    /// Stop the background service
    Stop,
    /// Restart the service (applies a configuration edited by hand)
    Restart,
    /// Check what is detected: desktop, controllers, shortcuts, apps (executes nothing)
    Check,
    /// Run one action now, without the controller
    Action {
        /// Action to run (Tab lists them)
        #[arg(value_name = "ACTION")]
        action: String,
        /// App name for focus_app, number for workspace
        #[arg(value_name = "APP|NUMBER")]
        value: Option<String>,
    },
    /// Show what the service did (recognised gestures, actions, errors)
    Logs {
        /// Keep printing new lines (Ctrl+C to stop)
        #[arg(short, long)]
        follow: bool,
        /// Number of lines to show
        #[arg(short = 'n', long, value_name = "N", default_value_t = 40)]
        lines: usize,
    },
    /// Look for a new version and install it
    Update {
        /// Only tell whether a new version exists
        #[arg(long)]
        check: bool,
        /// Do not ask before installing
        #[arg(short, long)]
        yes: bool,
        /// Development version: the latest commit of main instead of the latest release (this time only)
        #[arg(long)]
        dev: bool,
    },
    /// Configuration: where it is, show it, reset it, automatic updates
    Config {
        #[command(subcommand)]
        command: ConfigCmd,
    },
    /// Write a diagnostic report to share when something does not work (no serial numbers, no window titles)
    Report {
        /// Write the report to this file instead of the screen
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    /// Print the tab-completion script for a shell
    Completions {
        /// Shell to print the script for
        shell: ShellKind,
    },
}

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum ConfigCmd {
    /// Print the path of the configuration file
    Path,
    /// Print the configuration in use
    Show,
    /// Put everything back to the defaults (a .bak copy of your file is kept)
    Reset {
        /// Do not ask for confirmation
        #[arg(short, long)]
        yes: bool,
    },
    /// How updates are installed: show, or choose off, ask or auto
    Updates {
        /// off, ask or auto (nothing: show the current choice)
        mode: Option<UpdateChoice>,
    },
    /// What updates follow: releases (stable) or every commit of main (dev)
    Channel {
        /// stable or dev (nothing: show the current choice)
        channel: Option<ChannelChoice>,
    },
}

/// Canal des mises à jour (explications traduites, comme UpdateChoice).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelChoice {
    Stable,
    Dev,
}

impl ValueEnum for ChannelChoice {
    fn value_variants<'a>() -> &'a [Self] {
        &[ChannelChoice::Stable, ChannelChoice::Dev]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        let (name, help) = match self {
            ChannelChoice::Stable => ("stable", t!("cli-channel-stable")),
            ChannelChoice::Dev => ("dev", t!("cli-channel-dev")),
        };
        Some(clap::builder::PossibleValue::new(name).help(help))
    }
}

/// Choix des mises à jour (les explications servent à l'aide et à l'autocomplétion).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateChoice {
    Off,
    Ask,
    Auto,
}

// Écrit à la main (pas de `derive`) : les explications sont traduites.
impl ValueEnum for UpdateChoice {
    fn value_variants<'a>() -> &'a [Self] {
        &[UpdateChoice::Off, UpdateChoice::Ask, UpdateChoice::Auto]
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        let (name, help) = match self {
            UpdateChoice::Off => ("off", t!("cli-update-choice-off")),
            UpdateChoice::Ask => ("ask", t!("cli-update-choice-ask")),
            UpdateChoice::Auto => ("auto", t!("cli-update-choice-auto")),
        };
        Some(clap::builder::PossibleValue::new(name).help(help))
    }
}

impl UpdateChoice {
    pub fn mode(self) -> config::UpdateMode {
        match self {
            UpdateChoice::Off => config::UpdateMode::Off,
            UpdateChoice::Ask => config::UpdateMode::Ask,
            UpdateChoice::Auto => config::UpdateMode::Auto,
        }
    }
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellKind {
    /// Bash
    Bash,
    /// Zsh
    Zsh,
    /// Fish
    Fish,
    /// PowerShell (Windows)
    Powershell,
}

/// Définition de la ligne de commande dans la langue courante : aide, analyse et
/// autocomplétion partent de celle-ci. (Quelques textes propres à clap, comme « Usage: »
/// et ses messages d'erreur, restent en anglais : clap ne permet pas de les traduire.)
pub fn command() -> clap::Command {
    use clap::{Arg, ArgAction, CommandFactory};
    let sub = |cmd: clap::Command, name: &'static str, about: &'static str| cmd.mut_subcommand(name, |c| c.about(about));
    let mut cmd = Cli::command()
        .about(t!("cli-about"))
        .long_about(t!("cli-long-about"))
        .after_help(examples())
        .subcommand_help_heading(t!("cli-heading-commands"))
        .disable_help_flag(true)
        .disable_version_flag(true)
        .arg(Arg::new("help").short('h').long("help").action(ArgAction::Help).help(t!("cli-flag-help")).global(true))
        .arg(Arg::new("version").short('V').long("version").action(ArgAction::Version).help(t!("cli-flag-version")));
    for (name, key) in [
        ("ui", t!("cli-cmd-ui")),
        ("status", t!("cli-cmd-status")),
        ("start", t!("cli-cmd-start")),
        ("stop", t!("cli-cmd-stop")),
        ("restart", t!("cli-cmd-restart")),
        ("check", t!("cli-cmd-check")),
        ("action", t!("cli-cmd-action")),
        ("logs", t!("cli-cmd-logs")),
        ("update", t!("cli-cmd-update")),
        ("config", t!("cli-cmd-config")),
        ("report", t!("cli-cmd-report")),
        ("completions", t!("cli-cmd-completions")),
    ] {
        cmd = sub(cmd, name, key);
    }
    cmd.mut_subcommand("action", |c| {
        c.after_help(action_help())
            .mut_arg("action", |a| a.help(t!("cli-arg-action")))
            .mut_arg("value", |a| a.help(t!("cli-arg-action-value")))
    })
    .mut_subcommand("logs", |c| {
        c.mut_arg("follow", |a| a.help(t!("cli-arg-logs-follow"))).mut_arg("lines", |a| a.help(t!("cli-arg-logs-lines")))
    })
    .mut_subcommand("update", |c| {
        c.after_help(update_help())
            .mut_arg("check", |a| a.help(t!("cli-arg-update-check")))
            .mut_arg("yes", |a| a.help(t!("cli-arg-update-yes")))
            .mut_arg("dev", |a| a.help(t!("cli-arg-update-dev")))
    })
    .mut_subcommand("report", |c| c.mut_arg("output", |a| a.help(t!("cli-arg-report-output"))))
    .mut_subcommand("completions", |c| c.mut_arg("shell", |a| a.help(t!("cli-arg-completions-shell"))))
    .mut_subcommand("config", |c| {
        // « cds help config » existe déjà : pas de « cds config help » (anglais, en double).
        c.disable_help_subcommand(true)
            .subcommand_help_heading(t!("cli-heading-commands"))
            .mut_subcommand("path", |c| c.about(t!("cli-config-path")))
            .mut_subcommand("show", |c| c.about(t!("cli-config-show")))
            .mut_subcommand("reset", |c| c.about(t!("cli-config-reset")).mut_arg("yes", |a| a.help(t!("cli-arg-config-reset-yes"))))
            .mut_subcommand("updates", |c| c.about(t!("cli-config-updates")).mut_arg("mode", |a| a.help(t!("cli-arg-config-updates-mode"))))
            .mut_subcommand("channel", |c| c.about(t!("cli-config-channel")).mut_arg("channel", |a| a.help(t!("cli-arg-config-channel"))))
    })
}

/// Analyse les arguments avec la définition traduite (l'aide et les erreurs quittent ici).
pub fn parse() -> Cli {
    use clap::FromArgMatches;
    Cli::from_arg_matches(&command().get_matches()).unwrap_or_else(|e| e.exit())
}

/// Langue de la ligne de commande : réglage du fichier s'il est lisible, sinon le système.
pub fn set_language() {
    let system = crate::i18n::system();
    let setting = config::platform_path().and_then(|p| config::load(&p).ok()).map(|l| l.config.language).unwrap_or_default();
    crate::i18n::set(crate::i18n::resolve(setting, system));
}

/// Actions de `cds action`, selon le système : (nom, explication).
pub fn actions() -> Vec<(&'static str, &'static str)> {
    let apps =
        [("focus_app", t!("cli-action-focus-app")), ("back_to_game", t!("action-back-to-game")), ("open_cds", t!("action-open-cds"))];
    if cfg!(windows) {
        apps.to_vec()
    } else {
        [
            ("next_workspace", t!("action-next-workspace")),
            ("previous_workspace", t!("action-previous-workspace")),
            ("last_workspace", t!("cli-action-last-workspace")),
            ("workspace", t!("cli-action-workspace")),
        ]
        .into_iter()
        .chain(apps)
        .collect()
    }
}

fn action_help() -> String {
    let mut s = format!("\x1b[1;33m{}\x1b[0m\n", t!("cli-actions-heading"));
    for (name, what) in actions() {
        let arg = match name {
            "focus_app" => " APP",
            "workspace" => " N",
            _ => "",
        };
        let pad = " ".repeat(24usize.saturating_sub(name.len() + arg.len()));
        s.push_str(&format!("  \x1b[1;36m{name}\x1b[0m{arg}{pad}{what}\n"));
    }
    s.push('\n');
    s.push_str(t!("cli-actions-apps-note"));
    s
}

fn update_help() -> &'static str {
    if cfg!(windows) {
        t!("cli-update-help-windows")
    } else {
        t!("cli-update-help-linux")
    }
}

// ---- front de la ligne de commande -----------------------------------------
// Les commandes elles-mêmes sont dans `commands.rs` (partagées avec la console intégrée) :
// ici seulement ce qui est propre au terminal (questions, installation, ouverture de cds).

/// Question oui / non ; `default` si l'utilisateur appuie seulement sur Entrée.
fn ask(question: &str, default: bool) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    print!("{question} {} ", if default { t!("cli-prompt-default-yes") } else { t!("cli-prompt-default-no") });
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        return false;
    }
    match line.trim().to_ascii_lowercase().as_str() {
        "" => default,
        // « o » / « oui » aussi : la question peut être en français.
        a => matches!(a, "y" | "yes" | "o" | "oui"),
    }
}

/// `cds update` : cherche (commande partagée), puis installe dans ce terminal.
/// Vrai si une nouvelle version a été installée.
fn update(yes: bool, dev: bool, ctx: &Ctx, out: &mut TermOut) -> Result<bool, String> {
    let Some(found) = commands::update_check(dev, ctx, out)? else { return Ok(false) };
    if !yes && !ask(t!("cli-install-now"), true) {
        out.line(Line::plain(t!("cli-not-installed")));
        return Ok(false);
    }
    out.line(Line::plain(t!("cli-updating-from", dir = found.dir.display().to_string())));
    platform::update::run_install_script(&found.dir, found.channel).map_err(|e| e.to_string())?;
    out.line(Line::ok(t!("cli-updated")));
    Ok(true)
}

/// Commande de la console qui a besoin du vrai terminal (cds est mis en pause pendant ce
/// temps). Après l'installation d'une mise à jour, la nouvelle version de cds est ouverte.
pub fn run_in_terminal(cmd: Cmd) {
    let mut out = TermOut::stdout();
    let installed = match cmd {
        Cmd::Update { check: false, yes, dev } => match Ctx::real().and_then(|ctx| update(yes, dev, &ctx, &mut out)) {
            Ok(installed) => installed,
            Err(e) => {
                out.line(Line::bad(e));
                false
            }
        },
        other => {
            if let Err(e) = run(other) {
                out.line(Line::bad(e));
            }
            false
        }
    };
    if installed {
        out.line(Line::ok(t!("cli-updated-reopening")));
        reopen();
    }
    print!("{} ", t!("console-press-enter"));
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
}

/// Exécute une commande dans le terminal ; renvoie le code de sortie du programme.
pub fn run(cmd: Cmd) -> Result<i32, String> {
    let mut out = TermOut::stdout();
    match cmd {
        Cmd::Ui => Ok(0), // ouverte par main avant d'arriver ici
        Cmd::Completions { shell } => {
            print!("{}", crate::complete::script(shell));
            Ok(0)
        }
        Cmd::Update { check: false, yes, dev } => update(yes, dev, &Ctx::real()?, &mut out).map(|_| 0),
        cmd if commands::needs_confirmation(&cmd) && !ask(t!("cli-reset-question"), false) => {
            out.line(Line::plain(t!("notice-nothing-changed")));
            Ok(0)
        }
        cmd => commands::run(&cmd, &Ctx::real()?, &mut out),
    }
}

/// Avant d'ouvrir l'interface, selon le choix des mises à jour : « ask » propose la nouvelle
/// version ; « auto » sous Linux l'installe sans question (sous Windows, « auto » se fait à
/// l'ouverture de session, par le lanceur du service). Puis ouvre la nouvelle version de `cds`.
pub fn auto_update_before_ui(cfg: &Config) {
    use config::UpdateMode;
    use platform::update::{self, Check};
    let silent = match cfg.updates {
        UpdateMode::Ask => false,
        UpdateMode::Auto if !cfg!(windows) => true,
        _ => return,
    };
    if !std::io::stdin().is_terminal() {
        return;
    }
    let mut out = TermOut::stdout();
    out.line(Line::plain(t!("cli-looking-before-open")));
    let channel = commands::channel_of(cfg.update_channel);
    let Ok((Check::Available { current, latest }, dir)) = update::check(false, channel) else { return };
    out.line(Line::warn(t!("cli-update-available")).push(Tone::Plain, format!(" {current} → ")).push(Tone::Heading, latest));
    if !silent {
        let question = if cfg!(windows) { t!("cli-install-now") } else { t!("cli-install-now-password") };
        if !ask(question, true) {
            return;
        }
    }
    match update::run_install_script(&dir, channel) {
        Ok(()) => {
            out.line(Line::ok(t!("cli-updated-reopening")));
            reopen();
        }
        Err(e) => {
            out.line(Line::bad(t!("cli-update-failed")).push(Tone::Plain, format!(" {e}")));
            let _ = ask(t!("cli-open-anyway"), true);
        }
    }
}

/// Remplace ce processus par le nouveau `cds` (Linux) ou le lance puis se termine (Windows).
fn reopen() {
    let me = std::env::current_exe().unwrap_or_default();
    let new = platform::sibling_exe(&me, "cds");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = Command::new(&new).exec();
        eprintln!("{}", t!("cli-cannot-reopen", error = err.to_string()));
    }
    #[cfg(windows)]
    {
        let code = Command::new(&new).status().map(|s| s.code().unwrap_or(0)).unwrap_or(1);
        std::process::exit(code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn definitions_are_consistent() {
        Cli::command().debug_assert();
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            command().debug_assert();
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    fn parses_commands() {
        let c = Cli::try_parse_from(["cds", "action", "focus_app", "Discord"]).unwrap();
        assert_eq!(c.command, Some(Cmd::Action { action: "focus_app".into(), value: Some("Discord".into()) }));
        let c = Cli::try_parse_from(["cds", "config", "updates", "auto"]).unwrap();
        assert_eq!(c.command, Some(Cmd::Config { command: ConfigCmd::Updates { mode: Some(UpdateChoice::Auto) } }));
        assert_eq!(Cli::try_parse_from(["cds"]).unwrap().command, None, "no command: the window");
        let e = Cli::try_parse_from(["cds", "stauts"]).unwrap_err().to_string();
        assert!(e.contains("status"), "suggests the right command: {e}");
    }

    #[test]
    fn help_lists_every_command_and_examples() {
        let help = command().render_long_help().to_string();
        for name in ["status", "start", "stop", "restart", "check", "action", "logs", "update", "config", "report", "completions"] {
            assert!(help.contains(name), "{name} missing from help");
        }
        assert!(help.contains("Examples"));
        crate::i18n::set(crate::i18n::Lang::Fr);
        let aide = command().render_long_help().to_string();
        assert!(aide.contains("Exemples") && aide.contains("Commandes") && aide.contains("Ouvrir la fenêtre des réglages"), "{aide}");
        crate::i18n::set(crate::i18n::Lang::En);
    }
}
