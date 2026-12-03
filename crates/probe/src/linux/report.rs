//! `cds-probe report` : rapport texte complet, à transmettre pour diagnostic.
//! Ne contient ni nom d'utilisateur ni numéro de série.

use std::env;
use std::fs;

use input::linux::enumerate;

use super::describe::info_text;
use super::procfs::process_running;

fn os_name() -> String {
    fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                .map(|v| v.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| "inconnu".into())
}

fn var(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| "(absent)".into())
}

pub fn build() -> String {
    let mut s = String::new();
    s.push_str("=== cds-probe report ===\n");
    s.push_str(&format!("Version cds-probe : {}\n", env!("CARGO_PKG_VERSION")));
    s.push_str(&format!("Système           : {}\n", os_name()));
    s.push_str(&format!(
        "Noyau             : {}\n",
        fs::read_to_string("/proc/sys/kernel/osrelease").map(|v| v.trim().to_string()).unwrap_or_default()
    ));
    s.push_str(&format!("Session           : {}\n", var("XDG_SESSION_TYPE")));
    s.push_str(&format!("Bureau            : {}\n", var("XDG_CURRENT_DESKTOP")));
    s.push_str(&format!(
        "Hyprland          : {}\n",
        if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() { "détecté" } else { "non détecté" }
    ));
    s.push_str(&format!("Steam lancé       : {}\n", if process_running("steam") { "oui" } else { "non" }));

    let devices = enumerate();
    s.push_str(&format!("\nPériphériques d'entrée : {} (manettes : {})\n", devices.len(), devices.iter().filter(|d| d.is_gamepad).count()));
    for d in &devices {
        s.push_str(&format!(
            "  {:<9} {:04x}:{:04x} {:<6} {}\n",
            d.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            d.sysfs.vendor,
            d.sysfs.product,
            if d.is_gamepad { "manette" } else { "" },
            d.display_name()
        ));
    }
    for d in devices.iter().filter(|d| d.is_gamepad) {
        s.push_str("\n------------------------------------------------------------\n");
        s.push_str(&info_text(d));
    }
    s
}

pub fn run(output: Option<&str>) -> Result<(), String> {
    let text = build();
    match output {
        Some(path) => {
            fs::write(path, &text).map_err(|e| format!("écriture de {path} impossible : {e}"))?;
            println!("Rapport enregistré dans {path}. Tu peux me le transmettre tel quel.");
        }
        None => print!("{text}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_builds_without_devices() {
        let r = build();
        assert!(r.contains("=== cds-probe report ==="));
        assert!(r.contains("Noyau"));
    }
}
