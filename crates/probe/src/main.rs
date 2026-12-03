//! cds-probe : diagnostic matériel des manettes.
//!
//! N'exécute aucune action système, ne capture jamais la manette et n'écrit
//! jamais vers elle. Tout ce qu'il fait est lire et afficher.

#[cfg(target_os = "linux")]
mod linux_main;

#[cfg(target_os = "linux")]
fn main() {
    std::process::exit(linux_main::run(std::env::args().skip(1).collect()));
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("cds-probe : la version Windows est prévue après la version Linux (étape Windows).");
    std::process::exit(1);
}
