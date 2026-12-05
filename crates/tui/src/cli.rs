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

#[cfg(windows)]
const EXAMPLES: &str = "\x1b[1;33mExamples:\x1b[0m
  cds                          open the settings window
  cds status                   is the service running? which controllers?
  cds action focus_app Discord bring Discord to the front now
  cds update                   install the latest version
  cds config updates auto      update automatically at every sign-in (silent)
  cds report -o report.txt     diagnostic report to share

Tab completion (PowerShell):  cds completions powershell | Out-String | Invoke-Expression
More help: cds help <command>  ·  docs\\USER_GUIDE.md";

#[cfg(not(windows))]
const EXAMPLES: &str = "\x1b[1;33mExamples:\x1b[0m
  cds                          open the settings window
  cds status                   is the service running? which controllers?
  cds action next_workspace    test a workspace switch without the controller
  cds action focus_app Discord bring Discord to the front now
  cds logs -f                  follow what the service does
  cds update                   install the latest version (asks your password once)
  cds config updates ask       be asked about new versions when cds opens

Tab completion is installed for bash, zsh and fish by the package.
More help: cds help <command>  ·  /usr/share/doc/controller-desktop-switcher/USER_GUIDE.md";

#[derive(Parser, Debug)]
#[command(
    name = "cds",
    version,
    about = "Controller Desktop Switcher: show your apps, go back to the game (and switch Hyprland workspaces) with your controller.",
    long_about = "Controller Desktop Switcher: show your apps, go back to the game (and switch Hyprland workspaces) with your game controller.\n\nRun cds without a command to open the settings window. The background service listens to your controllers without ever intercepting them: the game keeps every press.",
    after_help = EXAMPLES,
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
    #[command(after_help = action_help())]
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
    #[command(after_help = update_help())]
    Update {
        /// Only tell whether a new version exists
        #[arg(long)]
        check: bool,
        /// Do not ask before installing
        #[arg(short, long)]
        yes: bool,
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
}

/// Choix des mises à jour (les explications servent à l'aide et à l'autocomplétion).
#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateChoice {
    /// Never look for updates
    Off,
    /// Every time cds opens, look and ask before installing
    Ask,
    /// Windows: at sign-in, in the background, silently. Linux: when cds opens, without asking
    Auto,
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

/// Actions de `cds action`, selon le système : (nom, explication).
pub fn actions() -> &'static [(&'static str, &'static str)] {
    if cfg!(windows) {
        &[("focus_app", "bring an app to the front (or start it)"), ("back_to_game", "go back to the game")]
    } else {
        &[
            ("next_workspace", "next workspace"),
            ("previous_workspace", "previous workspace"),
            ("last_workspace", "the workspace you were on before"),
            ("workspace", "workspace number N"),
            ("focus_app", "bring an app to the front (or start it)"),
            ("back_to_game", "go back to the game"),
        ]
    }
}

fn action_help() -> String {
    let mut s = String::from("\x1b[1;33mActions:\x1b[0m\n");
    for (name, what) in actions() {
        let arg = match *name {
            "focus_app" => " APP",
            "workspace" => " N",
            _ => "",
        };
        let pad = " ".repeat(24usize.saturating_sub(name.len() + arg.len()));
        s.push_str(&format!("  \x1b[1;36m{name}\x1b[0m{arg}{pad}{what}\n"));
    }
    s.push_str("\nApps are the names from the Apps tab of cds (Tab completes them).");
    s
}

fn update_help() -> &'static str {
    if cfg!(windows) {
        "Asks git for the latest commit of main (in your clone, with your usual git access), then runs\ninstall.ps1 from your clone: git pull, build, install for your user (no administrator rights)."
    } else {
        "Asks git for the latest commit of main (in your clone, with your usual git access), then runs\n./install.sh from your clone: git pull, build, install the package (password asked once)."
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
    print!("{question} {} ", if default { "[Y/n]" } else { "[y/N]" });
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        return false;
    }
    match line.trim().to_ascii_lowercase().as_str() {
        "" => default,
        a => a == "y" || a == "yes",
    }
}

// ---- commandes ------------------------------------------------------------

pub fn config_path() -> Result<PathBuf, String> {
    config::platform_path().ok_or_else(|| "cannot find the configuration folder (HOME or APPDATA is not set).".into())
}

fn load_config() -> Result<(Config, PathBuf), String> {
    let path = config_path()?;
    let loaded = config::load(&path).map_err(|e| format!("{e}\nFix the file, or start over with: cds config reset"))?;
    Ok((loaded.config, path))
}

/// Lance un programme voisin (`cds-daemon`, `cds-probe`) et renvoie son code de sortie.
fn sibling(name: &str, args: &[String]) -> Result<i32, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = platform::sibling_exe(&me, name);
    let status = Command::new(&exe).args(args).status().map_err(|e| format!("cannot run {}: {e}", exe.display()))?;
    Ok(status.code().unwrap_or(1))
}

fn state_text(state: &ServiceState) -> String {
    match state {
        ServiceState::Running => ok("● running"),
        ServiceState::Starting => warn("◐ starting"),
        ServiceState::Stopped => warn("○ stopped") + &dim("  (cds start)"),
        ServiceState::Failed => bad("✗ failed") + &dim("  (cds logs)"),
        ServiceState::NotInstalled => bad("✗ not installed") + &dim("  (see INSTALL.md)"),
        ServiceState::Unknown(s) => warn(&format!("? {s}")),
    }
}

fn status() -> Result<i32, String> {
    let service = system::PlatformService::default();
    let path = config_path()?;
    println!("{} {}", bold("Controller Desktop Switcher"), dim(VERSION));
    row("Service", &state_text(&service.state()));
    row(if cfg!(windows) { "System" } else { "Desktop" }, &system::summary());
    let (cfg, note) = match config::load(&path) {
        Ok(l) => (Some(l.config), l.note),
        Err(e) => (None, Some(e)),
    };
    if let Some(cfg) = &cfg {
        let pads = system::controller_rows(cfg);
        if pads.is_empty() {
            row("Controllers", &warn("none connected"));
        }
        for (i, p) in pads.iter().enumerate() {
            let used = if p.used { ok("used") } else { warn(&format!("ignored: {}", p.note)) };
            row(if i == 0 { "Controllers" } else { "" }, &format!("{} {}", p.name, dim(&format!("({used})"))));
        }
        let active = cfg.shortcuts.iter().filter(|s| cfg.is_active(s)).count();
        let off = cfg.shortcuts.len() - active;
        row("Shortcuts", &format!("{active} active{}", if off > 0 { format!(", {off} disabled") } else { String::new() }));
        let apps: Vec<&str> = cfg.apps.iter().map(|a| a.name.as_str()).collect();
        row("Apps", &if apps.is_empty() { dim("none (Apps tab in cds)") } else { apps.join(", ") });
        row(
            "Updates",
            &match cfg.updates {
                config::UpdateMode::Off => format!("off {}", dim("(cds config updates ask | auto)")),
                m => ok(m.describe()),
            },
        );
    }
    row("Config", &format!("{}{}", path.display(), if path.exists() { "" } else { " (not written yet: defaults)" }));
    if let Some(n) = note {
        row("Note", &warn(&n));
    }
    Ok(0)
}

fn service_cmd(what: &str) -> Result<i32, String> {
    let service = system::PlatformService::default();
    if service.state() == ServiceState::NotInstalled {
        return Err("the service is not installed (see INSTALL.md).".into());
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
    println!("Service: {}", state_text(&service.state()));
    Ok(0)
}

fn logs(follow: bool, lines: usize) -> Result<i32, String> {
    #[cfg(target_os = "linux")]
    {
        let mut args = vec!["--user".to_string(), "-u".into(), "cds-daemon".into(), "-n".into(), lines.to_string(), "--no-pager".into()];
        if follow {
            args.push("-f".into());
        }
        let status = Command::new("journalctl").args(&args).status().map_err(|e| format!("cannot run journalctl: {e}"))?;
        Ok(status.code().unwrap_or(1))
    }
    #[cfg(windows)]
    {
        let path = platform::log_path(std::env::var_os("LOCALAPPDATA").map(PathBuf::from).as_deref()).ok_or("LOCALAPPDATA is not set")?;
        print_tail(&path, lines, follow)
    }
}

/// Dernières lignes d'un fichier journal, puis les nouvelles si `follow`.
#[cfg(windows)]
fn print_tail(path: &std::path::Path, lines: usize, follow: bool) -> Result<i32, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).map_err(|e| format!("no log yet ({}): {e}", path.display()))?;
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

fn update(check_only: bool, yes: bool) -> Result<i32, String> {
    use platform::update::{self, Check};
    println!("Looking for a new version…");
    let (check, dir) = update::check(false).map_err(|e| e.to_string())?;
    let (current, latest) = match check {
        Check::UpToDate { current } => {
            println!("{} ({current}).", ok("Up to date"));
            return Ok(0);
        }
        Check::Available { current, latest } => (current, latest),
    };
    println!("{} {current} → {}", warn("New version available:"), bold(&latest));
    if check_only {
        println!("Install it with: cds update");
        return Ok(0);
    }
    if !yes && !ask("Install it now?", true) {
        println!("Not installed.");
        return Ok(0);
    }
    println!("Updating from {}", dir.display());
    update::run_install_script(&dir).map_err(|e| e.to_string())?;
    println!("{}", ok("Updated."));
    Ok(0)
}

fn config_cmd(cmd: &ConfigCmd) -> Result<i32, String> {
    let path = config_path()?;
    match cmd {
        ConfigCmd::Path => println!("{}", path.display()),
        ConfigCmd::Show => match std::fs::read_to_string(&path) {
            Ok(text) => print!("{text}"),
            Err(_) => {
                println!("{}", dim(&format!("# {} does not exist yet: these defaults are used.", path.display())));
                print!("{}", Config::platform_defaults().to_toml());
            }
        },
        ConfigCmd::Reset { yes } => {
            if !yes && !ask("Reset ALL settings, apps and shortcuts to the defaults?", false) {
                println!("Nothing changed.");
                return Ok(0);
            }
            config::save(&Config::platform_defaults(), &path)?;
            println!("{} {}", ok("Defaults written to"), path.display());
            if path.with_extension("toml.bak").exists() {
                println!("Your previous file is kept as {}", path.with_extension("toml.bak").display());
            }
            restart_if_running()?;
        }
        ConfigCmd::Updates { mode } => {
            let (mut cfg, path) = load_config()?;
            if let Some(choice) = mode {
                cfg.updates = choice.mode();
                config::save(&cfg, &path)?;
            }
            let text = cfg.updates.describe();
            match cfg.updates {
                config::UpdateMode::Off => println!("Updates: {} (cds config updates ask | auto).", warn(text)),
                _ => println!("Updates: {}.", ok(text)),
            }
        }
    }
    Ok(0)
}

fn restart_if_running() -> Result<(), String> {
    let service = system::PlatformService::default();
    if service.state() == ServiceState::Running {
        service.restart()?;
        println!("Service restarted with the new configuration.");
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
        Cmd::Update { check, yes } => update(check, yes),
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
    println!("Looking for a new version before opening cds…");
    let Ok((Check::Available { current, latest }, dir)) = update::check(false) else { return };
    println!("{} {current} → {}", warn("New version available:"), bold(&latest));
    if !silent {
        let question = if cfg!(windows) { "Install it now?" } else { "Install it now? (your password is asked once)" };
        if !ask(question, true) {
            return;
        }
    }
    match update::run_install_script(&dir) {
        Ok(()) => {
            println!("{}", ok("Updated. Opening the new version…"));
            reopen();
        }
        Err(e) => {
            eprintln!("{} {e}", bad("Update failed:"));
            let _ = ask("Press Enter to open cds anyway.", true);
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
        eprintln!("cannot open the new cds: {err}");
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
        let help = Cli::command().render_long_help().to_string();
        for name in ["status", "start", "stop", "restart", "check", "action", "logs", "update", "config", "report", "completions"] {
            assert!(help.contains(name), "{name} missing from help");
        }
        assert!(help.contains("Examples"));
    }
}
