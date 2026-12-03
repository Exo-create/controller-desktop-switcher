//! Ce que produit le moteur de gestes : action à exécuter, refus, urgence.
//! Commun à Linux et Windows.

use config::Config;
use gestures::{Output, SuppressReason};

use crate::queue::{ActionQueue, LogFn, Request};

/// Traite une sortie du moteur : action envoyée à la file, refus ou urgence journalisés.
pub fn render(out: Output, cfg: &Config, device: &str, queue: &ActionQueue, log: &LogFn) {
    match out {
        Output::Gesture { binding, .. } => {
            let s = cfg.shortcuts[binding.0 as usize];
            queue.submit(Request { action: s.action, label: cfg.describe_action(&s.action), origin: format!("{} ({device})", s.gesture.describe()) });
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

