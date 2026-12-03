//! `cds-daemon check` : vérifie la configuration, l'environnement et les manettes, sans rien exécuter.

use config::{Config, Mode};
use input::linux::enumerate;
use wm::{parse_version, HyprlandClient, SessionEnv};

use crate::devices::{exclusion, short_name};

pub fn report(cfg: &Config, cfg_path: &std::path::Path) -> String {
    let mut s = String::new();
    let mut line = |l: String| {
        s.push_str(&l);
        s.push('\n');
    };

    line(format!("Configuration : {} (valide)", cfg_path.display()));
    line(format!(
        "Mode          : {}",
        match cfg.mode {
            Mode::Test => "test — rien n'est exécuté",
            Mode::Actif => "ACTIF — les actions sont exécutées",
        }
    ));
    line(format!(
        "Gestes        : double clic {} ms, appui max {} ms, repos {} ms, {} actions/min max",
        cfg.engine.double_click_window_ms, cfg.engine.max_press_ms, cfg.engine.cooldown_ms, cfg.engine.max_actions_per_minute
    ));
    line(format!("Parcours      : bureau suivant / précédent sur {}", cfg.cycle.describe()));
    line(format!(
        "Urgence       : {} + {} maintenus {} s",
        cfg.emergency.0.name(),
        cfg.emergency.1.name(),
        cfg.engine.emergency_hold_ms as f64 / 1000.0
    ));

    line(String::new());
    line("Raccourcis :".into());
    if cfg.shortcuts.is_empty() {
        line("  (aucun)".into());
    }
    for (i, sc) in cfg.shortcuts.iter().enumerate() {
        line(format!("  {}. {} → {}", i + 1, sc.gesture.describe(), sc.action.describe()));
        for t in sc.gesture.targets() {
            line(format!("       {} : {}", t.name(), t.game_exposure()));
        }
    }
    let issues = gestures::find_issues(&cfg.bindings(), Some(cfg.emergency_ids()));
    for issue in &issues {
        let text = match *issue {
            gestures::Issue::Duplicate { first, second } => {
                format!("raccourcis {} et {} identiques : seul le {} sera utilisé", first.0 + 1, second.0 + 1, first.0 + 1)
            }
            gestures::Issue::OverlapsEmergency { binding } => {
                format!("le raccourci {} utilise la combinaison d'urgence : choisis d'autres boutons", binding.0 + 1)
            }
            gestures::Issue::SingleDelayedByDouble { single, .. } => {
                format!("le raccourci {} (simple clic) attendra la fin du délai de double clic", single.0 + 1)
            }
        };
        line(format!("  [!] {text}"));
    }

    line(String::new());
    let env = SessionEnv::from_process();
    line(format!("Environnement : {}", env.summary()));
    match HyprlandClient::discover(&env) {
        Err(e) => line(format!("Hyprland      : {e}")),
        Ok(client) => {
            line(format!("Hyprland      : socket {}", client.socket().display()));
            match client.version() {
                Ok(v) => {
                    let syntax = match parse_version(&v) {
                        Some((0, m, _)) if m < 55 => "classique",
                        Some(_) => "Lua (0.55+), puis classique si refusée",
                        None => "classique, puis Lua si refusée",
                    };
                    line(format!("Version       : {v} — syntaxe essayée d'abord : {syntax}"));
                }
                Err(e) => line(format!("Version       : {e}")),
            }
            match (client.active_workspace(), client.workspaces()) {
                (Ok(active), Ok(list)) => {
                    let names: Vec<String> = list
                        .iter()
                        .filter(|w| w.id > 0)
                        .map(|w| format!("{}{} ({} fenêtre{})", if w.id == active.id { "*" } else { "" }, w.id, w.windows, if w.windows > 1 { "s" } else { "" }))
                        .collect();
                    line(format!("Bureaux       : {}   (* = actif)", names.join(", ")));
                }
                (Err(e), _) | (_, Err(e)) => line(format!("Bureaux       : {e}")),
            }
        }
    }

    line(String::new());
    line("Manettes :".into());
    let devices = enumerate();
    let pads: Vec<_> = devices.iter().filter(|d| d.is_gamepad).collect();
    if pads.is_empty() {
        line("  aucune manette branchée".into());
    }
    for d in pads {
        match exclusion(d, cfg) {
            None => {
                line(format!("  [suivie]  {}", short_name(d)));
                for sc in &cfg.shortcuts {
                    if !sc.gesture.targets().iter().all(|t| t.available(&d.sysfs.keys, &d.sysfs.abs)) {
                        line(format!("            indisponible ici : {}", sc.gesture.describe()));
                    }
                }
            }
            Some(why) => line(format!("  [ignorée] {} — {why}", short_name(d))),
        }
    }
    s
}
