//! cds-probe : diagnostic matériel des manettes.
//!
//! N'exécute aucune action système, ne capture jamais la manette et n'écrit
//! jamais vers elle. Tout ce qu'il fait est lire et afficher.

#[cfg(target_os = "linux")]
mod linux_main;
mod winreport;

#[cfg(target_os = "linux")]
fn main() {
    std::process::exit(linux_main::run(std::env::args().skip(1).collect()));
}

#[cfg(windows)]
mod windows_main;

#[cfg(windows)]
fn main() {
    std::process::exit(windows_main::run(std::env::args().skip(1).collect()));
}

#[cfg(not(any(target_os = "linux", windows)))]
fn main() {
    eprintln!("cds-probe: this system is not supported (Linux or Windows).");
    std::process::exit(1);
}
