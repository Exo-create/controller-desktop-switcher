//! Pilotage des fenêtres et des bureaux : Hyprland (Linux), Windows (focus seulement).
//!
//! Étape 3 : Hyprland, par son socket de commandes officiel. Chaque requête
//! ouvre une connexion, écrit, lit la réponse avec un délai maximal, puis
//! ferme : Hyprland traite ce socket de façon synchrone, une connexion
//! laissée ouverte pourrait le figer.

pub mod cds_window;
#[cfg(unix)]
mod env;
mod focus;
#[cfg(unix)]
mod hyprland;
pub mod windows;

#[cfg(unix)]
pub use env::{candidate_sockets, detect, Environment, SessionEnv};
pub use focus::{plan_back, plan_focus, BackPlan, Client, Desktop, FocusPlan, Focuser, WorkspaceRef};
#[cfg(unix)]
pub use hyprland::{dispatch_command, lua_string, parse_version, Command, HyprlandClient, Syntax, Workspace};
#[cfg(windows)]
pub use windows::WinDesktop;

use std::fmt;

/// Erreur de pilotage, avec un message en français.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WmError {
    /// Hyprland introuvable (pas de session Hyprland, socket absent).
    NotFound(String),
    /// Pas de réponse dans le délai.
    Timeout,
    /// Erreur de connexion ou de lecture.
    Io(String),
    /// Hyprland a refusé la commande.
    Refused { request: String, response: String },
    /// Réponse illisible.
    Parse(String),
    /// Impossible sur ce système (par exemple les bureaux virtuels sous Windows).
    Unsupported(String),
    /// Le système a refusé (par exemple Windows qui bloque le passage au premier plan).
    Denied(String),
}

impl fmt::Display for WmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WmError::NotFound(why) => write!(f, "Hyprland not found: {why}"),
            WmError::Timeout => write!(f, "Hyprland did not answer in time (500 ms); command dropped"),
            WmError::Io(e) => write!(f, "cannot talk to Hyprland: {e}"),
            WmError::Refused { request, response } => {
                write!(f, "Hyprland refused \"{request}\": {}", response.trim())
            }
            WmError::Parse(e) => write!(f, "unreadable answer from Hyprland: {e}"),
            WmError::Unsupported(e) => write!(f, "not available here: {e}"),
            WmError::Denied(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for WmError {}
