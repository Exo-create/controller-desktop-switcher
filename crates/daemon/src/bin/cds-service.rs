//! cds-service : lanceur sans fenêtre de `cds-daemon` (Windows).
//!
//! L'entrée « démarrer avec Windows » pointe vers ce programme : il n'ouvre
//! aucune console, lance `cds-daemon.exe --background` (sans fenêtre lui non
//! plus) puis se termine.
//!
//! Avec `[updates] mode = "auto"` : une fois le service lancé, il demande à git s'il y a
//! un nouveau commit et, s'il y en a un, lance `install.ps1 -Update` en arrière-plan,
//! sans fenêtre et en priorité basse. Le script remplace les programmes et relance le service.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod auto {
    use std::path::PathBuf;
    use std::time::Duration;

    use platform::update::{self, Check, UpdateError};

    /// À l'ouverture de session le réseau peut arriver un peu après : nouvel essai, puis abandon.
    const ATTEMPTS: u32 = 2;
    const RETRY_AFTER: Duration = Duration::from_secs(15);
    /// Sortie du script de mise à jour, à côté du journal du service.
    const UPDATE_LOG: &str = "update.log";

    fn state_dir() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(platform::APP_DIR))
    }

    fn log(line: &str) {
        if let Some(path) = platform::log_path(std::env::var_os("LOCALAPPDATA").map(PathBuf::from).as_deref()) {
            platform::FileLog::open(&path).line(&format!("[updates] {line}"));
        }
    }

    pub fn wanted() -> bool {
        config::platform_path().and_then(|p| config::load(&p).ok()).is_some_and(|l| l.config.updates == config::UpdateMode::Auto)
    }

    pub fn run() {
        for attempt in 1..=ATTEMPTS {
            match update::check(true) {
                Ok((Check::UpToDate { current }, _)) => {
                    log(&format!("up to date ({current})"));
                    return;
                }
                Ok((Check::Available { current, latest }, dir)) => {
                    let Some(output) = state_dir().map(|d| d.join(UPDATE_LOG)) else { return };
                    match update::spawn_background_update(&dir, &output) {
                        Ok(()) => log(&format!(
                            "installing {latest} (was {current}) in the background, low priority; details in {}",
                            output.display()
                        )),
                        Err(e) => log(&format!("automatic update failed: {e}")),
                    }
                    return;
                }
                Err(e @ (UpdateError::Timeout | UpdateError::Failed(_))) if attempt < ATTEMPTS => {
                    log(&format!("{e} — trying again in {} s", RETRY_AFTER.as_secs()));
                    std::thread::sleep(RETRY_AFTER);
                }
                Err(e) => {
                    log(&format!("automatic update skipped: {e}"));
                    return;
                }
            }
        }
    }
}

#[cfg(windows)]
fn main() {
    let Ok(me) = std::env::current_exe() else { return };
    if !platform::is_running() {
        let _ = platform::spawn_background(&platform::sibling_exe(&me, "cds-daemon"));
    }
    // Le service tourne déjà : la vérification (et un éventuel nouvel essai) ne le retarde pas.
    if auto::wanted() {
        auto::run();
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("cds-service is only used on Windows (start with Windows). On Linux, systemd starts cds-daemon.");
    std::process::exit(1);
}
