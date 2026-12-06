//! Chaîne commune à Linux et Windows : traiter ce que produit le moteur de gestes
//! (action à exécuter, refus, urgence). Le moteur se prépare avec `Config::engine_for`.

use config::Config;
use gestures::Output;

use crate::queue::{ActionQueue, LogFn, Request};

/// Journalise les raccourcis et la combinaison d'urgence au démarrage du service.
/// `workspaces` : faux sous Windows (pas de bureaux virtuels), ce qui est signalé.
pub fn log_shortcuts(cfg: &Config, log: &LogFn, workspaces: bool) {
    for (i, s) in cfg.shortcuts.iter().enumerate() {
        let note = if !cfg.is_active(s) {
            "  (disabled)"
        } else if !workspaces && s.action.is_workspace() {
            "  (not available on Windows: no virtual desktops)"
        } else {
            ""
        };
        log(&format!("shortcut #{}: {} → {}{note}", i + 1, s.gesture.describe(), cfg.describe_action(&s.action)));
    }
    if cfg.emergency_enabled {
        log(&format!(
            "emergency: hold {} + {} for {} s to turn shortcuts off / on",
            cfg.emergency.0.name(),
            cfg.emergency.1.name(),
            cfg.engine.emergency_hold_ms as f64 / 1000.0
        ));
    } else {
        log("emergency: off (Settings → Emergency switch)");
    }
}

/// Traite une sortie du moteur : action envoyée à la file, refus ou urgence journalisés.
pub fn render(out: Output, cfg: &Config, device: &str, queue: &ActionQueue, log: &LogFn) {
    match out {
        Output::Gesture { binding, .. } => {
            let s = cfg.shortcuts[binding.0 as usize];
            // cds fait choisir un bouton (tout en pause), ou on le pilote à la manette
            // (ses boutons de navigation, ou tout, selon le réglage).
            let buttons: Vec<u16> = s
                .gesture
                .targets()
                .iter()
                .filter_map(|t| match t {
                    config::Target::Key(code) => Some(*code),
                    config::Target::Axis(_) => None,
                })
                .collect();
            match platform::capture::current() {
                Some(platform::capture::Pause::All) => {
                    log(&format!(
                        "[IGNORED] {} ({device}): paused by cds (choosing a button, or controller navigation)",
                        s.gesture.describe()
                    ));
                    return;
                }
                Some(p) if p.covers(&buttons) => {
                    log(&format!("[IGNORED] {} ({device}): this button is navigating cds", s.gesture.describe()));
                    return;
                }
                _ => {}
            }
            queue.submit(Request {
                action: s.action,
                label: cfg.describe_action(&s.action),
                origin: format!("{} ({device})", s.gesture.describe()),
            });
        }
        Output::Suppressed { binding, reason, .. } => {
            let s = cfg.shortcuts[binding.0 as usize];
            log(&format!("[IGNORED] {} ({device}): {}", s.gesture.describe(), reason.describe()));
        }
        Output::EmergencyToggled { enabled, .. } => {
            log(&format!(
                "[EMERGENCY] shortcuts {} ({device})",
                if enabled { "back ON" } else { "OFF — hold the combo again to turn them back on" }
            ));
            if cfg.emergency_notify {
                let (title, body) = crate::notice::emergency(cfg, enabled, crate::notice::lang(cfg));
                if let Err(e) = platform::notify::show(&title, &body) {
                    log(&format!("[EMERGENCY] no notification: {e}"));
                }
            }
        }
    }
}
