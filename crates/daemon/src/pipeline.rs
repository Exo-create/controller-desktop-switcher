//! Chaîne commune à Linux et Windows : préparer le moteur de gestes d'une manette,
//! puis traiter ce qu'il produit (action à exécuter, refus, urgence).

use config::Config;
use gestures::evdev::EvdevAdapter;
use gestures::{Engine, Output, SuppressReason};

use crate::queue::{ActionQueue, LogFn, Request};

/// Moteur et convertisseur pour une manette qui annonce `keys` / `abs`.
/// `range` donne la plage d'une gâchette (0 à 255 si inconnue). Renvoie aussi les remarques à journaliser.
pub fn prepare(cfg: &Config, keys: &[u16], abs: &[u16], range: impl Fn(u16) -> Option<(i32, i32)>) -> (EvdevAdapter, Engine, Vec<String>) {
    let mut notes: Vec<String> = cfg
        .unavailable_on(keys, abs)
        .iter()
        .map(|s| format!("shortcut not available on this controller: {} (button not reported)", s.gesture.describe()))
        .collect();
    let emergency = if cfg.emergency_available(keys, abs) {
        Some(cfg.emergency_ids())
    } else {
        notes.push(format!("emergency combo not available on this controller ({} + {})", cfg.emergency.0.name(), cfg.emergency.1.name()));
        None
    };
    let axes: Vec<(u16, Option<(i32, i32)>)> = cfg.trigger_axes().into_iter().map(|c| (c, range(c))).collect();
    (EvdevAdapter::new(&axes), Engine::new(cfg.engine.clone(), &cfg.bindings(), emergency), notes)
}

/// Journalise les raccourcis et la combinaison d'urgence au démarrage du service.
/// `workspaces` : faux sous Windows (pas de bureaux virtuels), ce qui est signalé.
pub fn log_shortcuts(cfg: &Config, log: &LogFn, workspaces: bool) {
    for (i, s) in cfg.shortcuts.iter().enumerate() {
        let note = if !cfg.is_active(s) {
            "  (disabled)"
        } else if !workspaces && !matches!(s.action, config::Action::FocusApp(_) | config::Action::BackToGame) {
            "  (not available on Windows: no virtual desktops)"
        } else {
            ""
        };
        log(&format!("shortcut #{}: {} → {}{note}", i + 1, s.gesture.describe(), cfg.describe_action(&s.action)));
    }
    log(&format!(
        "emergency: hold {} + {} for {} s to turn shortcuts off / on",
        cfg.emergency.0.name(),
        cfg.emergency.1.name(),
        cfg.engine.emergency_hold_ms / 1000
    ));
}

/// Traite une sortie du moteur : action envoyée à la file, refus ou urgence journalisés.
pub fn render(out: Output, cfg: &Config, device: &str, queue: &ActionQueue, log: &LogFn) {
    match out {
        Output::Gesture { binding, .. } => {
            let s = cfg.shortcuts[binding.0 as usize];
            queue.submit(Request {
                action: s.action,
                label: cfg.describe_action(&s.action),
                origin: format!("{} ({device})", s.gesture.describe()),
            });
        }
        Output::Suppressed { binding, reason, .. } => {
            let s = cfg.shortcuts[binding.0 as usize];
            let why = match reason {
                SuppressReason::Cooldown => "cooldown",
                SuppressReason::RateLimit => "too many actions in one minute (loop protection)",
                SuppressReason::Disabled => "shortcuts turned off with the emergency combo",
            };
            log(&format!("[IGNORED] {} ({device}): {why}", s.gesture.describe()));
        }
        Output::EmergencyToggled { enabled, .. } => log(&format!(
            "[EMERGENCY] shortcuts {} ({device})",
            if enabled { "back ON" } else { "OFF — hold the combo again to turn them back on" }
        )),
    }
}
