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

use crate::app::{Service, ServiceState};
use crate::system;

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

#[derive(Subcommand, Debug, PartialEq, Eq)]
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

#[derive(Subcommand, Debug, PartialEq, Eq)]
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

/// Canal du réglage → canal de la mise à jour.
fn channel_of(c: config::UpdateChannel) -> platform::update::Channel {
    match c {
        config::UpdateChannel::Stable => platform::update::Channel::Stable,
        config::UpdateChannel::Dev => platform::update::Channel::Dev,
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
    fn mode(self) -> config::UpdateMode {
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
        c.subcommand_help_heading(t!("cli-heading-commands"))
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

/// Canal des mises à jour en clair.
fn channel_text(c: config::UpdateChannel) -> &'static str {
    match c {
        config::UpdateChannel::Stable => t!("cli-channel-stable"),
        config::UpdateChannel::Dev => t!("cli-channel-dev"),
    }
}

/// Choix des mises à jour en clair (le texte de la crate config reste pour les journaux).
fn update_mode_text(mode: config::UpdateMode) -> &'static str {
    match mode {
        config::UpdateMode::Off => t!("cli-updates-off"),
        config::UpdateMode::Ask => t!("cli-updates-ask"),
        config::UpdateMode::Auto if cfg!(windows) => t!("cli-updates-auto-windows"),
        config::UpdateMode::Auto => t!("cli-updates-auto-linux"),
    }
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

// ---- sortie ---------------------------------------------------------------

/// Couleurs seulement vers un terminal, et jamais avec NO_COLOR.
fn color() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

fn paint(code: &str, text: &str) -> String {
    if color() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

fn ok(text: &str) -> String {
    paint("32", text)
}
fn warn(text: &str) -> String {
    paint("33", text)
}
fn bad(text: &str) -> String {
    paint("31", text)
}
fn bold(text: &str) -> String {
    paint("1", text)
}
fn dim(text: &str) -> String {
    paint("2", text)
}

fn row(label: &str, value: &str) {
    println!("  {} {value}", bold(&format!("{label:<12}")));
}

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

// ---- commandes ------------------------------------------------------------

pub fn config_path() -> Result<PathBuf, String> {
    config::platform_path().ok_or_else(|| t!("error-no-config-folder").into())
}

fn load_config() -> Result<(Config, PathBuf), String> {
    let path = config_path()?;
    let loaded = config::load(&path).map_err(|e| t!("cli-config-error", error = e))?;
    Ok((loaded.config, path))
}

/// Lance un programme voisin (`cds-daemon`, `cds-probe`) et renvoie son code de sortie.
fn sibling(name: &str, args: &[String]) -> Result<i32, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = platform::sibling_exe(&me, name);
    let status = Command::new(&exe)
        .args(args)
        .status()
        .map_err(|e| t!("cli-cannot-run", program = exe.display().to_string(), error = e.to_string()))?;
    Ok(status.code().unwrap_or(1))
}

fn state_text(state: &ServiceState) -> String {
    match state {
        ServiceState::Running => ok(&format!("● {}", t!("service-running"))),
        ServiceState::Starting => warn(&format!("◐ {}", t!("service-starting"))),
        ServiceState::Stopped => warn(&format!("○ {}", t!("service-stopped"))) + &dim("  (cds start)"),
        ServiceState::Failed => bad(&format!("✗ {}", t!("cli-service-failed"))) + &dim("  (cds logs)"),
        ServiceState::NotInstalled => {
            bad(&format!("✗ {}", t!("cli-service-not-installed"))) + &dim(&format!("  ({})", t!("cli-see-install")))
        }
        ServiceState::Unknown(s) => warn(&format!("? {s}")),
    }
}

fn status() -> Result<i32, String> {
    let service = system::PlatformService::default();
    let path = config_path()?;
    println!("{} {}", bold("Controller Desktop Switcher"), dim(VERSION));
    row(t!("status-service"), &state_text(&service.state()));
    row(if cfg!(windows) { t!("status-system") } else { t!("cli-row-desktop") }, &system::summary());
    let (cfg, note) = match config::load(&path) {
        Ok(l) => (Some(l.config), l.note),
        Err(e) => (None, Some(e)),
    };
    if let Some(cfg) = &cfg {
        let pads = system::controller_rows(cfg);
        if pads.is_empty() {
            row(t!("panel-controllers"), &warn(t!("cli-none-connected")));
        }
        for (i, p) in pads.iter().enumerate() {
            let note = if p.used { ok(&p.note) } else { warn(&p.note) };
            row(if i == 0 { t!("panel-controllers") } else { "" }, &format!("{} {}", p.name, dim(&format!("({note})"))));
        }
        let active = cfg.shortcuts.iter().filter(|s| cfg.is_active(s)).count();
        let off = cfg.shortcuts.len() - active;
        row(t!("tab-shortcuts"), &t!("cli-shortcuts-count", active = active, off = off));
        let apps: Vec<&str> = cfg.apps.iter().map(|a| a.name.as_str()).collect();
        row(t!("tab-apps"), &if apps.is_empty() { dim(t!("cli-no-apps")) } else { apps.join(", ") });
        row(
            t!("about-updates"),
            &match cfg.updates {
                config::UpdateMode::Off => format!("{} {}", update_mode_text(cfg.updates), dim("(cds config updates ask | auto)")),
                m => ok(update_mode_text(m)),
            },
        );
        row(t!("setting-update-channel"), channel_text(cfg.update_channel));
    }
    let written = if path.exists() { String::new() } else { format!(" ({})", t!("cli-config-not-written")) };
    row(t!("cli-row-config"), &format!("{}{written}", path.display()));
    if let Some(n) = note {
        row(t!("cli-row-note"), &warn(&n));
    }
    Ok(0)
}

fn service_cmd(what: &str) -> Result<i32, String> {
    let service = system::PlatformService::default();
    if service.state() == ServiceState::NotInstalled {
        return Err(t!("cli-error-not-installed").into());
    }
    match what {
        "start" => service.start()?,
        "stop" => service.stop()?,
        _ => service.restart()?,
    }
    // Laisse au service le temps de changer d'état avant de l'afficher.
    let want_running = what != "stop";
    for _ in 0..20 {
        if (service.state() == ServiceState::Running) == want_running {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    println!("{} : {}", t!("status-service"), state_text(&service.state()));
    Ok(0)
}

fn logs(follow: bool, lines: usize) -> Result<i32, String> {
    #[cfg(target_os = "linux")]
    {
        let mut args = vec!["--user".to_string(), "-u".into(), "cds-daemon".into(), "-n".into(), lines.to_string(), "--no-pager".into()];
        if follow {
            args.push("-f".into());
        }
        let status = Command::new("journalctl")
            .args(&args)
            .status()
            .map_err(|e| t!("cli-cannot-run", program = "journalctl", error = e.to_string()))?;
        Ok(status.code().unwrap_or(1))
    }
    #[cfg(windows)]
    {
        let path = platform::log_path(std::env::var_os("LOCALAPPDATA").map(PathBuf::from).as_deref())
            .ok_or_else(|| t!("error-no-config-folder").to_string())?;
        print_tail(&path, lines, follow)
    }
}

/// Dernières lignes d'un fichier journal, puis les nouvelles si `follow`.
#[cfg(windows)]
fn print_tail(path: &std::path::Path, lines: usize, follow: bool) -> Result<i32, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).map_err(|e| t!("cli-no-log-yet", path = path.display().to_string(), error = e.to_string()))?;
    let mut text = String::new();
    file.read_to_string(&mut text).map_err(|e| e.to_string())?;
    let all: Vec<&str> = text.lines().collect();
    for l in &all[all.len().saturating_sub(lines)..] {
        println!("{l}");
    }
    if !follow {
        return Ok(0);
    }
    let mut pos = file.stream_position().map_err(|e| e.to_string())?;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if len < pos {
            pos = 0; // journal mis de côté : nouveau fichier
            file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        }
        file.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        let mut new = String::new();
        file.read_to_string(&mut new).map_err(|e| e.to_string())?;
        pos += new.len() as u64;
        print!("{new}");
        let _ = std::io::stdout().flush();
    }
}

fn update(check_only: bool, yes: bool, dev: bool) -> Result<i32, String> {
    use platform::update::{self, Channel, Check};
    // --dev pour cette fois ; sinon le canal du réglage (stable si le fichier est illisible).
    let channel = if dev { Channel::Dev } else { load_config().map(|(c, _)| channel_of(c.update_channel)).unwrap_or(Channel::Stable) };
    println!("{}", if channel == Channel::Dev { t!("cli-looking-for-dev") } else { t!("cli-looking-for-update") });
    let (check, dir) = update::check(false, channel).map_err(|e| e.to_string())?;
    let (current, latest) = match check {
        Check::UpToDate { current } => {
            println!("{} ({current}).", ok(t!("cli-up-to-date")));
            return Ok(0);
        }
        Check::NoRelease { current } => {
            println!("{}", t!("cli-no-release", current = current));
            return Ok(0);
        }
        Check::Available { current, latest } => (current, latest),
    };
    println!("{} {current} → {}", warn(t!("cli-update-available")), bold(&latest));
    if check_only {
        println!("{}", t!("cli-install-with"));
        return Ok(0);
    }
    if !yes && !ask(t!("cli-install-now"), true) {
        println!("{}", t!("cli-not-installed"));
        return Ok(0);
    }
    println!("{}", t!("cli-updating-from", dir = dir.display().to_string()));
    update::run_install_script(&dir, channel).map_err(|e| e.to_string())?;
    println!("{}", ok(t!("cli-updated")));
    Ok(0)
}

fn config_cmd(cmd: &ConfigCmd) -> Result<i32, String> {
    let path = config_path()?;
    match cmd {
        ConfigCmd::Path => println!("{}", path.display()),
        ConfigCmd::Show => match std::fs::read_to_string(&path) {
            Ok(text) => print!("{text}"),
            Err(_) => {
                println!("{}", dim(&format!("# {}", t!("cli-config-defaults-used", path = path.display().to_string()))));
                print!("{}", Config::platform_defaults().to_toml());
            }
        },
        ConfigCmd::Reset { yes } => {
            if !yes && !ask(t!("cli-reset-question"), false) {
                println!("{}", t!("notice-nothing-changed"));
                return Ok(0);
            }
            config::save(&Config::platform_defaults(), &path)?;
            println!("{} {}", ok(t!("cli-defaults-written")), path.display());
            if path.with_extension("toml.bak").exists() {
                println!("{}", t!("cli-previous-kept", path = path.with_extension("toml.bak").display().to_string()));
            }
            restart_if_running()?;
        }
        ConfigCmd::Updates { mode } => {
            let (mut cfg, path) = load_config()?;
            if let Some(choice) = mode {
                cfg.updates = choice.mode();
                config::save(&cfg, &path)?;
            }
            let text = update_mode_text(cfg.updates);
            match cfg.updates {
                config::UpdateMode::Off => println!("{} : {} (cds config updates ask | auto).", t!("about-updates"), warn(text)),
                _ => println!("{} : {}.", t!("about-updates"), ok(text)),
            }
        }
        ConfigCmd::Channel { channel } => {
            let (mut cfg, path) = load_config()?;
            if let Some(choice) = channel {
                cfg.update_channel = match choice {
                    ChannelChoice::Stable => config::UpdateChannel::Stable,
                    ChannelChoice::Dev => config::UpdateChannel::Dev,
                };
                config::save(&cfg, &path)?;
            }
            println!("{} : {}.", t!("setting-update-channel"), ok(channel_text(cfg.update_channel)));
        }
    }
    Ok(0)
}

fn restart_if_running() -> Result<(), String> {
    let service = system::PlatformService::default();
    if service.state() == ServiceState::Running {
        service.restart()?;
        println!("{}", t!("cli-restarted-new-config"));
    }
    Ok(())
}

/// Exécute une commande ; renvoie le code de sortie du programme.
pub fn run(cmd: Cmd) -> Result<i32, String> {
    match cmd {
        Cmd::Ui => Ok(0), // ouverte par main avant d'arriver ici
        Cmd::Status => status(),
        Cmd::Start => service_cmd("start"),
        Cmd::Stop => service_cmd("stop"),
        Cmd::Restart => service_cmd("restart"),
        Cmd::Check => sibling("cds-daemon", &["check".into()]),
        Cmd::Action { action, value } => {
            let mut args = vec!["action".to_string(), action];
            args.extend(value);
            sibling("cds-daemon", &args)
        }
        Cmd::Logs { follow, lines } => logs(follow, lines),
        Cmd::Update { check, yes, dev } => update(check, yes, dev),
        Cmd::Config { command } => config_cmd(&command),
        Cmd::Report { output } => {
            let mut args = vec!["report".to_string()];
            if let Some(o) = output {
                args.extend(["--output".to_string(), o.display().to_string()]);
            }
            sibling("cds-probe", &args)
        }
        Cmd::Completions { shell } => {
            print!("{}", crate::complete::script(shell));
            Ok(0)
        }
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
    println!("{}", t!("cli-looking-before-open"));
    let channel = channel_of(cfg.update_channel);
    let Ok((Check::Available { current, latest }, dir)) = update::check(false, channel) else { return };
    println!("{} {current} → {}", warn(t!("cli-update-available")), bold(&latest));
    if !silent {
        let question = if cfg!(windows) { t!("cli-install-now") } else { t!("cli-install-now-password") };
        if !ask(question, true) {
            return;
        }
    }
    match update::run_install_script(&dir, channel) {
        Ok(()) => {
            println!("{}", ok(t!("cli-updated-reopening")));
            reopen();
        }
        Err(e) => {
            eprintln!("{} {e}", bad(t!("cli-update-failed")));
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
