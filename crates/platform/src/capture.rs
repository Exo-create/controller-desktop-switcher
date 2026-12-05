//! « cds attend un bouton » : pendant que l'interface fait choisir un bouton de manette
//! pour un nouveau raccourci, le service ne doit pas exécuter les raccourcis existants
//! (sinon, appuyer sur R3 pour le choisir changerait aussi de bureau au même moment).
//!
//! Signal le plus simple possible : un fichier dans le dossier privé de l'utilisateur,
//! récrit chaque seconde par l'interface. S'il n'a pas été récrit depuis `FRESH`
//! (interface fermée brutalement), il est ignoré : le service n'est jamais bloqué.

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

/// Le service doit-il ignorer les raccourcis maintenant ?
pub fn active() -> bool {
    path().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok()).is_some_and(|m| fresh(m, SystemTime::now()))
}

/// Interface : allume (et rafraîchit) ou éteint le signal. Une erreur veut dire que les
/// raccourcis existants restent actifs pendant le choix : l'interface doit le dire.
pub fn set(on: bool) -> Result<(), String> {
    let file = path().ok_or("no folder for the signal (XDG_RUNTIME_DIR, HOME or LOCALAPPDATA is not set)")?;
    set_at(&file, on)
}

fn set_at(file: &Path, on: bool) -> Result<(), String> {
    if on {
        if let Some(dir) = file.parent() {
            create_private_dir(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        std::fs::write(file, b"cds is waiting for a controller button\n").map_err(|e| format!("cannot write {}: {e}", file.display()))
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
