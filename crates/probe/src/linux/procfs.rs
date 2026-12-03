//! Qui d'autre lit la manette ? (lecture de /proc, sans rien modifier)

use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    pub pid: u32,
    pub command: String,
}

/// Processus de l'utilisateur qui ont ouvert ce périphérique. Les processus
/// d'autres utilisateurs (ou root) ne sont pas visibles sans droits : la liste
/// peut donc être incomplète.
pub fn holders(device: &Path) -> Vec<Holder> {
    let me = std::process::id();
    let mut out = Vec::new();
    let Ok(procs) = fs::read_dir("/proc") else { return out };
    for entry in procs.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        if pid == me {
            continue;
        }
        let Ok(fds) = fs::read_dir(entry.path().join("fd")) else { continue };
        let uses = fds.flatten().any(|fd| fs::read_link(fd.path()).is_ok_and(|t| t == device));
        if uses {
            out.push(Holder { pid, command: command_name(pid) });
        }
    }
    out.sort_by_key(|h| h.pid);
    out
}

pub fn command_name(pid: u32) -> String {
    fs::read_to_string(format!("/proc/{pid}/comm")).map(|s| s.trim().to_string()).unwrap_or_else(|_| "?".into())
}

/// Vrai si un processus nommé `name` tourne (pour signaler Steam).
pub fn process_running(name: &str) -> bool {
    let Ok(procs) = fs::read_dir("/proc") else { return false };
    procs.flatten().any(|e| {
        e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()).is_some_and(|pid| command_name(pid) == name)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unopened_file_has_no_holder() {
        let path = std::env::temp_dir().join("cds-probe-holders-test");
        std::fs::write(&path, b"x").unwrap();
        assert!(holders(&path).is_empty());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn command_of_self() {
        assert!(!command_name(std::process::id()).is_empty());
        assert_eq!(command_name(u32::MAX), "?");
    }
}
