//! Lecture passive des manettes.
//!
//! Règles de ce crate, vérifiées par le test `tests/no_grab.rs` :
//! - ouverture des périphériques en lecture seule uniquement ;
//! - aucune capture exclusive (`EVIOCGRAB`) ;
//! - aucune écriture vers un périphérique, aucune manette virtuelle.

pub mod codes;
pub mod rawinput;
pub mod source;
pub mod xinput;

#[cfg(target_os = "linux")]
pub mod linux;
