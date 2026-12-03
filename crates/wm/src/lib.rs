//! Pilotage des bureaux virtuels.
//!
//! Étape 3 : Hyprland, par son socket de commandes officiel. Chaque requête
//! ouvre une connexion, écrit, lit la réponse avec un délai maximal, puis
//! ferme : Hyprland traite ce socket de façon synchrone, une connexion
//! laissée ouverte pourrait le figer.

mod env;
mod hyprland;

pub use env::{candidate_sockets, detect, Environment, SessionEnv};
pub use hyprland::{dispatch_command, parse_version, HyprlandClient, Syntax, Workspace};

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
}

impl fmt::Display for WmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WmError::NotFound(why) => write!(f, "Hyprland introuvable : {why}"),
            WmError::Timeout => write!(f, "Hyprland n'a pas répondu dans le délai (500 ms) ; commande abandonnée"),
            WmError::Io(e) => write!(f, "communication avec Hyprland impossible : {e}"),
            WmError::Refused { request, response } => {
                write!(f, "Hyprland a refusé « {request} » : {}", response.trim())
            }
            WmError::Parse(e) => write!(f, "réponse de Hyprland illisible : {e}"),
        }
    }
}

impl std::error::Error for WmError {}
