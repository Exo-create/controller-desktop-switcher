//! Moteur de reconnaissance des gestes.
//!
//! Ce crate ne dépend d'aucun système : il reçoit des fronts de boutons
//! horodatés (en millisecondes, horloge monotone fournie par l'appelant) et
//! renvoie les gestes reconnus. Il n'exécute jamais d'action lui-même.

mod config;
mod conflicts;
mod engine;
pub mod evdev;
mod trigger;

pub use config::{ConfigError, EngineConfig};
pub use conflicts::{find_issues, Issue};
pub use engine::Engine;
pub use trigger::{normalize, TriggerThreshold};

/// Identifiant opaque d'un bouton physique.
///
/// Sous Linux, c'est le code evdev (`BTN_THUMBR`, `KEY_RECORD`…) ou, pour une
/// gâchette analogique, un identifiant synthétique fourni par l'appelant.
/// Deux manettes différentes peuvent utiliser des identifiants différents pour
/// le même bouton physique : la correspondance vient de la calibration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ButtonId(pub u32);

/// Front d'un bouton.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Press,
    Release,
}

/// Événement d'entrée du moteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Button {
        t_ms: u64,
        button: ButtonId,
        edge: Edge,
    },
    /// La manette a disparu : tous les boutons sont considérés relâchés.
    Disconnect {
        t_ms: u64,
    },
}

/// Geste configurable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gesture {
    SingleClick(ButtonId),
    DoubleClick(ButtonId),
    /// `modifier` maintenu, puis `button` enfoncé.
    HoldCombo {
        modifier: ButtonId,
        button: ButtonId,
    },
}

impl Gesture {
    /// Boutons physiques utilisés par le geste. Tous sont aussi reçus par le jeu.
    pub fn buttons(&self) -> Vec<ButtonId> {
        match *self {
            Gesture::SingleClick(b) | Gesture::DoubleClick(b) => vec![b],
            Gesture::HoldCombo { modifier, button } => vec![modifier, button],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BindingId(pub u32);

/// Association d'un geste à un identifiant d'action (l'action elle-même est
/// définie ailleurs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub id: BindingId,
    pub gesture: Gesture,
}

/// Pourquoi un geste reconnu n'a pas été transmis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuppressReason {
    /// Temps de repos après l'action précédente.
    Cooldown,
    /// Trop d'actions dans la dernière minute (protection contre les boucles).
    RateLimit,
    /// Raccourcis désactivés par la combinaison d'urgence.
    Disabled,
}

impl SuppressReason {
    /// Explication pour les journaux.
    pub fn describe(self) -> &'static str {
        match self {
            SuppressReason::Cooldown => "too soon after the previous action",
            SuppressReason::RateLimit => "too many actions in one minute (loop protection)",
            SuppressReason::Disabled => "shortcuts turned off with the emergency combo",
        }
    }
}

/// Sortie du moteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Gesture { binding: BindingId, t_ms: u64 },
    Suppressed { binding: BindingId, t_ms: u64, reason: SuppressReason },
    EmergencyToggled { enabled: bool, t_ms: u64 },
}
