//! `cds-daemon check` : vérifie la configuration, l'environnement et les manettes, sans rien exécuter.

use config::Config;
use input::linux::enumerate;
use wm::{parse_version, HyprlandClient, SessionEnv};

use crate::devices::{exclusion, short_name};

pub fn report(cfg: &Config, source: &str) -> String {
    let mut s = String::new();
    let mut line = |l: String| {
        s.push_str(&l);
        s.push('\n');
    };

    line(format!("Configuration : {source} (valid)"));
    line(format!(
        "Gestures      : double click {} ms, max press {} ms, cooldown {} ms, at most {} actions/min",
        cfg.engine.double_click_window_ms, cfg.engine.max_press_ms, cfg.engine.cooldown_ms, cfg.engine.max_actions_per_minute
    ));
    line(format!("Workspaces    : next / previous on {}", cfg.cycle.describe()));
    if cfg.emergency_enabled {
        line(format!(
            "Emergency     : hold {} + {} for {} s{}",
            cfg.emergency.0.name(),
            cfg.emergency.1.name(),
            cfg.engine.emergency_hold_ms as f64 / 1000.0,
            if cfg.emergency_notify { ", with a notification" } else { "" }
        ));
    } else {
        line("Emergency     : off".into());
    }

    line(String::new());
    line("Shortcuts:".into());
    if cfg.shortcuts.is_empty() {
        line("  (none)".into());
    }
    for (i, sc) in cfg.shortcuts.iter().enumerate() {
        let off = if cfg.is_active(sc) { "" } else { "  (disabled)" };
        line(format!("  {}. {} → {}{off}", i + 1, sc.gesture.describe(), cfg.describe_action(&sc.action)));
        for t in sc.gesture.targets() {
            line(format!("       {}: {}", t.name(), t.game_exposure()));
        }
    }
    for issue in gestures::find_issues(&cfg.bindings(), cfg.emergency_combo()) {
        line(format!("  [!] {}", issue.message()));
    }

    line(String::new());
    let env = SessionEnv::from_process();
    line(format!("Environment   : {}", env.summary()));
    match HyprlandClient::discover(&env) {
        Err(e) => line(format!("Hyprland      : {e}")),
        Ok(client) => {
            line(format!("Hyprland      : socket {}", client.socket().display()));
            match client.version() {
                Ok(v) => {
                    let syntax = match parse_version(&v) {
                        Some((0, m, _)) if m < 55 => "classic",
                        Some(_) => "Lua (0.55+), then classic if refused",
                        None => "classic, then Lua if refused",
                    };
                    line(format!("Version       : {v} — syntax tried first: {syntax}"));
                }
                Err(e) => line(format!("Version       : {e}")),
            }
            match (client.active_workspace(), client.workspaces()) {
                (Ok(active), Ok(list)) => {
                    let names: Vec<String> = list
                        .iter()
                        .filter(|w| w.id > 0)
                        .map(|w| {
                            format!(
                                "{}{} ({} window{})",
                                if w.id == active.id { "*" } else { "" },
                                w.id,
                                w.windows,
                                if w.windows == 1 { "" } else { "s" }
                            )
                        })
                        .collect();
                    line(format!("Workspaces    : {}   (* = active)", names.join(", ")));
                }
                (Err(e), _) | (_, Err(e)) => line(format!("Workspaces    : {e}")),
            }
            if !cfg.apps.is_empty() {
                line("Apps:".into());
                let clients = client.clients();
                for app in &cfg.apps {
                    let state = match &clients {
                        Ok(list) => match list.iter().filter(|c| c.is_app(app)).count() {
                            0 => match &app.launch {
                                Some(cmd) => format!("not open (will start \"{cmd}\")"),
                                None => "not open (no launch command)".into(),
                            },
                            1 => "1 window open".into(),
                            n => format!("{n} windows open"),
                        },
                        Err(e) => e.to_string(),
                    };
                    line(format!("  {} (class \"{}\"): {state}", app.name, app.class));
                }
            }
        }
    }

    line(String::new());
    line("Controllers:".into());
    let devices = enumerate();
    let pads: Vec<_> = devices.iter().filter(|d| d.is_gamepad).collect();
    if pads.is_empty() {
        line("  no controller plugged in".into());
    }
    for d in pads {
        match exclusion(d, cfg) {
            None => {
                line(format!("  [used]    {}", short_name(d)));
                for sc in cfg.unavailable_on(&d.sysfs.keys, &d.sysfs.abs) {
                    line(format!("            not available here: {}", sc.gesture.describe()));
                }
            }
            Some(why) => line(format!("  [ignored] {} — {why}", short_name(d))),
        }
    }
    s
}
