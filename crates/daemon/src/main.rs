//! cds-daemon : service Controller Desktop Switcher.

#[cfg(target_os = "linux")]
mod check;
#[cfg(target_os = "linux")]
mod devices;
mod pipeline;
mod queue;
#[cfg(target_os = "linux")]
mod service;
#[cfg(windows)]
mod win;
mod xslots;

use std::path::{Path, PathBuf};

pub use config::Loaded;
use config::{load, Action, Config, Mode, DEFAULT_TOML};

#[cfg(windows)]
const USAGE: &str = "\
cds-daemon — show your apps and go back to the game with your controller (Windows)

USAGE
  cds-daemon start                   Start the service in the background (and with Windows from now on)
  cds-daemon stop                    Stop the service (and no longer start it with Windows)
  cds-daemon status                  Is it running? Does it start with Windows? Where is the log?
  cds-daemon check                   Check configuration, controllers and apps (executes nothing)
  cds-daemon action <action>         Run ONE action now: focus_app NAME, back_to_game
  cds-daemon                         Run in this console (Ctrl+C to stop), for testing
  cds-daemon --dry-run               Same, but gestures are only logged, nothing is executed
  cds-daemon init-config [--force]   Write the default configuration file (optional, for customising)

OPTION
  --config FILE                      Use another configuration file

Most people only need the cds window: it starts and stops the service for you.
";

#[cfg(not(windows))]
const USAGE: &str = "\
cds-daemon — switch workspaces with your controller (Hyprland)

USAGE
  cds-daemon                         Run the service (normally started by systemd)
  cds-daemon --dry-run               Run without executing anything: gestures are only logged
  cds-daemon check                   Check configuration, Hyprland and controllers (executes nothing)
  cds-daemon action <action> [N]     Run ONE action now, to test Hyprland
                                     actions: next_workspace, previous_workspace, last_workspace, workspace N,
                                              focus_app NAME (an app from the Apps tab), back_to_game
  cds-daemon init-config [--force]   Write the default configuration file (optional, for customising)

OPTION
  --config FILE                      Use another configuration file
";

fn config_path(args: &[String]) -> Result<PathBuf, String> {
    if let Some(i) = args.iter().position(|a| a == "--config") {
        return args.get(i + 1).map(PathBuf::from).ok_or_else(|| "missing path after --config".into());
    }
    config::platform_path().ok_or_else(|| "cannot find the configuration folder (HOME or APPDATA is not set).".into())
}

fn write_default(path: &Path, force: bool) -> Result<(), String> {
    if path.exists() {
        if !force {
            return Err(format!("{} already exists. Use --force to replace it (a .bak copy is kept).", path.display()));
        }
        let backup = path.with_extension("toml.bak");
        std::fs::copy(path, &backup).map_err(|e| format!("cannot make a backup copy: {e}"))?;
        println!("Previous configuration saved as {}", backup.display());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let text = if cfg!(windows) { Config::platform_defaults().to_toml() } else { DEFAULT_TOML.to_string() };
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

pub fn parse_action(args: &[String], cfg: &Config) -> Result<Action, String> {
    match args {
        [focus, name] if focus == "focus_app" => match cfg.apps.iter().position(|a| a.name.eq_ignore_ascii_case(name)) {
            Some(i) => Ok(Action::FocusApp(i)),
            None if cfg.apps.is_empty() => Err("no app is configured yet: add one in cds (Apps tab).".into()),
            None => Err(format!(
                "unknown app \"{name}\" (configured: {})",
                cfg.apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
            )),
        },
        [name] => Action::parse(name, None),
        [name, n] => match n.parse::<u32>() {
            Ok(n) => Action::parse(name, Some(n)),
            Err(_) => Err(format!("invalid workspace number \"{n}\" (1 to 99)")),
        },
        _ => Err(
            "expected an action: next_workspace, previous_workspace, last_workspace, \"workspace N\", \"focus_app NAME\" or back_to_game."
                .into(),
        ),
    }
}

#[cfg(target_os = "linux")]
fn run_action(action: Action, cfg: &Config) -> Result<(), String> {
    let env = wm::SessionEnv::from_process();
    let client = wm::HyprlandClient::discover(&env).map_err(|e| e.to_string())?.with_cycle(cfg.cycle);
    if matches!(action, Action::FocusApp(_) | Action::BackToGame) {
        // Une seule commande : pas de fenêtre mémorisée, « back_to_game » cherche un jeu Steam ou plein écran.
        let report = wm::Focuser::new(client, cfg.apps.clone()).run(&action).map_err(|e| e.to_string())?;
        println!("Action \"{}\": {report}", cfg.describe_action(&action));
        return Ok(());
    }
    let before = client.active_workspace().map_err(|e| e.to_string())?;
    println!("Active workspace before: {}", before.id);
    let syntax = client.execute(&action).map_err(|e| e.to_string())?;
    let after = client.active_workspace().map_err(|e| e.to_string())?;
    println!("Action \"{}\": OK ({} syntax)", action.describe(), syntax.name());
    println!("Active workspace after:  {}", after.id);
    if before.id == after.id {
        println!("Note: the workspace did not change (for example \"next workspace\" with a single open workspace on this screen).");
    }
    Ok(())
}

#[cfg(windows)]
fn run_action(action: Action, cfg: &Config) -> Result<(), String> {
    if !matches!(action, Action::FocusApp(_) | Action::BackToGame) {
        return Err("virtual desktops are not supported on Windows: use focus_app NAME or back_to_game.".into());
    }
    let report = wm::Focuser::new(wm::WinDesktop { focus_assist: cfg.windows_focus_assist }, cfg.apps.clone())
        .run(&action)
        .map_err(|e| e.to_string())?;
    println!("Action \"{}\": {report}", cfg.describe_action(&action));
    Ok(())
}

fn real_main(args: Vec<String>) -> Result<(), String> {
    let positional: Vec<String> = {
        let mut out = Vec::new();
        let mut skip = false;
        for a in &args {
            if skip {
                skip = false;
            } else if a == "--config" {
                skip = true;
            } else if !a.starts_with("--") {
                out.push(a.clone());
            }
        }
        out
    };
    let path = config_path(&args)?;
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return Ok(());
    }
    match positional.first().map(String::as_str) {
        Some("help") => {
            print!("{USAGE}");
            Ok(())
        }
        Some("init-config") => {
            write_default(&path, args.iter().any(|a| a == "--force"))?;
            println!("Configuration written: {}", path.display());
            Ok(())
        }
        #[cfg(target_os = "linux")]
        Some("check") => {
            let loaded = load(&path)?;
            if let Some(note) = &loaded.note {
                println!("Note: {note}");
            }
            print!("{}", check::report(&loaded.config, &loaded.source));
            Ok(())
        }
        #[cfg(target_os = "linux")]
        Some("action") => {
            let cfg = load(&path)?.config;
            let action = parse_action(&positional[1..], &cfg)?;
            run_action(action, &cfg)
        }
        #[cfg(target_os = "linux")]
        None => {
            let mut loaded = load(&path)?;
            if args.iter().any(|a| a == "--dry-run") {
                loaded.config.mode = Mode::DryRun;
            }
            service::run(loaded)
        }
        #[cfg(windows)]
        Some("check") => {
            let loaded = load(&path)?;
            if let Some(note) = &loaded.note {
                println!("Note: {note}");
            }
            print!("{}", win::check_report(&loaded.config, &loaded.source));
            Ok(())
        }
        #[cfg(windows)]
        Some("action") => {
            let cfg = load(&path)?.config;
            let action = parse_action(&positional[1..], &cfg)?;
            run_action(action, &cfg)
        }
        #[cfg(windows)]
        Some("start") => win::start(),
        #[cfg(windows)]
        Some("stop") => win::stop(),
        #[cfg(windows)]
        Some("status") => {
            win::status();
            Ok(())
        }
        #[cfg(windows)]
        None => {
            let mut loaded = load(&path)?;
            if args.iter().any(|a| a == "--dry-run") {
                loaded.config.mode = Mode::DryRun;
            }
            win::run(loaded, args.iter().any(|a| a == "--background"))
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        Some("check" | "action") | None => Err("this system is not supported (Linux with Hyprland, or Windows).".into()),
        Some(other) => Err(format!("unknown command \"{other}\".\n\n{USAGE}")),
    }
}

fn main() {
    if let Err(e) = real_main(std::env::args().skip(1).collect()) {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cds-daemon-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn actions_from_cli() {
        let mut cfg = Config::defaults();
        assert_eq!(parse_action(&s(&["next_workspace"]), &cfg), Ok(Action::NextWorkspace));
        assert_eq!(parse_action(&s(&["workspace", "4"]), &cfg), Ok(Action::Workspace(4)));
        assert_eq!(parse_action(&s(&["back_to_game"]), &cfg), Ok(Action::BackToGame));
        assert!(parse_action(&s(&["workspace", "0"]), &cfg).is_err());
        assert!(parse_action(&s(&["workspace", "x"]), &cfg).is_err());
        assert!(parse_action(&s(&["workspace"]), &cfg).is_err());
        assert!(parse_action(&s(&["fly"]), &cfg).is_err());
        assert!(parse_action(&s(&["focus_app", "Discord"]), &cfg).unwrap_err().contains("no app is configured"));
        cfg.apps.push(config::AppSpec {
            name: "Discord".into(),
            class: "discord".into(),
            launch: None,
            if_focused: Default::default(),
            enabled: true,
        });
        assert_eq!(parse_action(&s(&["focus_app", "discord"]), &cfg), Ok(Action::FocusApp(0)));
        assert!(parse_action(&s(&["focus_app", "Steam"]), &cfg).unwrap_err().contains("configured: Discord"));
    }

    #[test]
    fn init_config_writes_once_and_backs_up_on_force() {
        let dir = tmp("init");
        let path = dir.join("sub/config.toml");
        write_default(&path, false).unwrap();
        assert!(write_default(&path, false).unwrap_err().contains("already exists"));
        std::fs::write(&path, "[workspaces]\ncycle = \"all\"").unwrap();
        write_default(&path, true).unwrap();
        assert_eq!(std::fs::read_to_string(path.with_extension("toml.bak")).unwrap(), "[workspaces]\ncycle = \"all\"");
        let expected = if cfg!(windows) { Config::platform_defaults().to_toml() } else { DEFAULT_TOML.to_string() };
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_option_overrides_path() {
        assert_eq!(config_path(&s(&["check", "--config", "/tmp/x.toml"])).unwrap(), PathBuf::from("/tmp/x.toml"));
        assert!(config_path(&s(&["--config"])).is_err());
    }
}
