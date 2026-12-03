//! cds-service : lanceur sans fenêtre de `cds-daemon` (Windows).
//!
//! L'entrée « démarrer avec Windows » pointe vers ce programme : il n'ouvre
//! aucune console, lance `cds-daemon.exe --background` (sans fenêtre lui non
//! plus) puis se termine.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    let Ok(me) = std::env::current_exe() else { return };
    let daemon = platform::sibling_exe(&me, "cds-daemon");
    if !platform::is_running() {
        let _ = platform::spawn_background(&daemon);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("cds-service is only used on Windows (start with Windows). On Linux, systemd starts cds-daemon.");
    std::process::exit(1);
}
