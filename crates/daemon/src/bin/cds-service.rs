//! cds-service : lanceur sans fenêtre de `cds-daemon` (Windows).
//!
//! L'entrée « démarrer avec Windows » pointe vers ce programme : il n'ouvre
//! aucune console, lance `cds-daemon.exe --background` (sans fenêtre lui non
//! plus) puis se termine.
//!
//! Si `[updates] auto = true` : avant de lancer le service, il cherche une nouvelle
//! release. S'il y en a une, il lance son installateur sans fenêtre et se termine :
//! l'installateur remplace les fichiers puis démarre le service lui-même.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod auto {
    use std::path::PathBuf;
    use std::time::Duration;

    use platform::update::{self, Check, UpdateError};

    /// À l'ouverture de session le réseau peut arriver un peu après : nouvel essai, puis abandon.
    const ATTEMPTS: u32 = 2;
    const RETRY_AFTER: Duration = Duration::from_secs(15);

    fn log(line: &str) {
        if let Some(path) = platform::log_path(std::env::var_os("LOCALAPPDATA").map(PathBuf::from).as_deref()) {
            platform::FileLog::open(&path).line(&format!("[cds-service] {line}"));
        }
    }

    pub fn enabled() -> bool {
        config::platform_path().and_then(|p| config::load(&p).ok()).is_some_and(|l| l.config.auto_update)
    }

    /// Vrai si un installateur a été lancé (il démarrera le service).
    pub fn try_update() -> bool {
        let current = env!("CARGO_PKG_VERSION");
        for attempt in 1..=ATTEMPTS {
            match update::check_release(current) {
                Ok((Check::UpToDate { .. }, _)) => {
                    log(&format!("automatic update: {current} is the latest version"));
                    return false;
                }
                Ok((Check::Available { latest, .. }, release)) => {
                    log(&format!("automatic update: installing {latest} (was {current})"));
                    let launched = update::download_installer(&release, &update::download_dir())
                        .and_then(|installer| update::launch_installer(&installer, true, true));
                    return match launched {
                        Ok(()) => true,
                        Err(e) => {
                            log(&format!("automatic update failed: {e}"));
                            false
                        }
                    };
                }
                Err(e @ (UpdateError::Timeout | UpdateError::Failed(_))) if attempt < ATTEMPTS => {
                    log(&format!("automatic update: {e} — trying again in {} s", RETRY_AFTER.as_secs()));
                    std::thread::sleep(RETRY_AFTER);
                }
                Err(e) => {
                    log(&format!("automatic update skipped: {e}"));
                    return false;
                }
            }
        }
        false
    }
}

#[cfg(windows)]
fn main() {
    let Ok(me) = std::env::current_exe() else { return };
    if platform::is_running() {
        return;
    }
    if auto::enabled() && auto::try_update() {
        return;
    }
    let _ = platform::spawn_background(&platform::sibling_exe(&me, "cds-daemon"));
}

#[cfg(not(windows))]
fn main() {
    eprintln!("cds-service is only used on Windows (start with Windows). On Linux, systemd starts cds-daemon.");
    std::process::exit(1);
}
