//! « cds attend un bouton » : pendant que l'interface fait choisir un bouton de manette
//! pour un nouveau raccourci, le service ne doit pas exécuter les raccourcis existants
//! (sinon, appuyer sur R3 pour le choisir changerait aussi de bureau au même moment).
//!
//! Sert aussi à la navigation à la manette dans cds : tant que sa fenêtre a le focus, les
//! boutons qui pilotent cds (ou tous, selon le réglage) ne déclenchent pas de raccourci.
//!
//! Signal le plus simple possible : un fichier dans le dossier privé de l'utilisateur,
//! récrit chaque seconde par l'interface. S'il n'a pas été récrit depuis `FRESH`
//! (interface fermée brutalement), il est ignoré : le service n'est jamais bloqué.
//! Contenu : `all` (tout en pause), ou `buttons` suivi des codes des boutons en pause.
//! Tout autre contenu (versions précédentes) vaut `all`.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Fichier du signal.
pub const FILE: &str = "capture";
/// Âge au-delà duquel le signal ne compte plus.
pub const FRESH: Duration = Duration::from_secs(3);

/// Emplacement : Linux `$XDG_RUNTIME_DIR` (sinon `~/.cache`), Windows `%LOCALAPPDATA%`.
pub fn path() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?
    } else {
        std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?
    };
    Some(base.join(crate::APP_DIR).join(FILE))
}

/// Le signal est-il frais à `now` ?
pub fn fresh(modified: SystemTime, now: SystemTime) -> bool {
    now.duration_since(modified).map(|age| age < FRESH).unwrap_or(true)
}

/// Ce qui est en pause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pause {
    /// Tous les raccourcis (choix d'un bouton, ou navigation « tout en pause »).
    All,
    /// Seulement les gestes qui utilisent ces boutons (codes evdev / XInput traduits).
    Buttons(Vec<u16>),
}

impl Pause {
    fn to_text(&self) -> String {
        match self {
            Pause::All => "all\n".to_string(),
            Pause::Buttons(codes) => format!("buttons {}\n", codes.iter().map(u16::to_string).collect::<Vec<_>>().join(" ")),
        }
    }

    fn parse(text: &str) -> Pause {
        let mut words = text.split_whitespace();
        if words.next() == Some("buttons") {
            let codes: Option<Vec<u16>> = words.map(|w| w.parse().ok()).collect();
            if let Some(codes) = codes {
                return Pause::Buttons(codes);
            }
        }
        Pause::All
    }

    /// Un geste qui utilise ces boutons est-il en pause ?
    pub fn covers(&self, buttons: &[u16]) -> bool {
        match self {
            Pause::All => true,
            Pause::Buttons(codes) => buttons.iter().any(|b| codes.contains(b)),
        }
    }
}

/// Pause en cours (signal frais), s'il y en a une.
pub fn current() -> Option<Pause> {
    let file = path()?;
    let modified = std::fs::metadata(&file).ok()?.modified().ok()?;
    if !fresh(modified, SystemTime::now()) {
        return None;
    }
    Some(Pause::parse(&std::fs::read_to_string(&file).unwrap_or_default()))
}

/// Le service doit-il ignorer tous les raccourcis maintenant ?
pub fn active() -> bool {
    current() == Some(Pause::All)
}

/// Interface : allume (et rafraîchit) ou éteint le signal « tout en pause ». Une erreur veut
/// dire que les raccourcis existants restent actifs pendant le choix : l'interface doit le dire.
pub fn set(on: bool) -> Result<(), String> {
    pause(on.then_some(Pause::All))
}

/// Interface : met en pause (et rafraîchit) ou rend les raccourcis (`None`).
pub fn pause(what: Option<Pause>) -> Result<(), String> {
    let file = path().ok_or("no folder for the signal (XDG_RUNTIME_DIR, HOME or LOCALAPPDATA is not set)")?;
    pause_at(&file, what)
}

#[cfg(test)]
fn set_at(file: &Path, on: bool) -> Result<(), String> {
    pause_at(file, on.then_some(Pause::All))
}

fn pause_at(file: &Path, what: Option<Pause>) -> Result<(), String> {
    if let Some(what) = what {
        if let Some(dir) = file.parent() {
            create_private_dir(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        std::fs::write(file, what.to_text()).map_err(|e| format!("cannot write {}: {e}", file.display()))
    } else {
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("cannot remove {}: {e}", file.display())),
            _ => Ok(()),
        }
    }
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_paused_is_written_and_read_back() {
        for p in [Pause::All, Pause::Buttons(vec![0x130, 0x220]), Pause::Buttons(Vec::new())] {
            assert_eq!(Pause::parse(&p.to_text()), p);
        }
        assert_eq!(Pause::parse("cds is waiting for a controller button\n"), Pause::All, "older versions pause everything");
        assert_eq!(Pause::parse("buttons 304 x"), Pause::All, "unreadable list: everything, never nothing");
        let nav = Pause::Buttons(vec![0x130, 0x131]);
        assert!(nav.covers(&[0x13e, 0x130]) && !nav.covers(&[0x13e]) && Pause::All.covers(&[0x13e]));
    }

    #[test]
    fn a_signal_that_cannot_be_written_is_reported() {
        let base = std::env::temp_dir().join(format!("cds-capture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        // Un fichier à la place du dossier : impossible d'écrire dedans.
        let blocker = base.join("blocker");
        std::fs::write(&blocker, b"").unwrap();
        let err = set_at(&blocker.join("controller-desktop-switcher").join(FILE), true).unwrap_err();
        assert!(err.contains("cannot create"), "{err}");
        // Normal case, then removing twice is not an error.
        let good = base.join("ok").join(FILE);
        set_at(&good, true).unwrap();
        assert!(good.exists());
        set_at(&good, false).unwrap();
        set_at(&good, false).unwrap();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_stale_signal_never_blocks_the_service() {
        let now = SystemTime::now();
        assert!(fresh(now - Duration::from_secs(1), now));
        assert!(!fresh(now - Duration::from_secs(10), now), "cds closed abruptly: ignored");
        assert!(fresh(now + Duration::from_secs(1), now), "clock slightly ahead: still fresh");
    }
}
