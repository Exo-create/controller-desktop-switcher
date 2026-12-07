//! Garde-fou : le code de production ne doit contenir aucune opération qui
//! pourrait capturer, modifier ou imiter une manette.
//!
//! Ce test lit les sources de tous les crates (`crates/*/src`) et échoue si un
//! motif interdit apparaît en dehors d'un bloc de test.

use std::fs;
use std::path::{Path, PathBuf};

const FORBIDDEN: &[(&str, &str)] = &[
    ("EVIOCGRAB", "capture exclusive d'un périphérique evdev"),
    ("EVIOCS", "ioctl evdev d'écriture"),
    ("O_RDWR", "ouverture en lecture-écriture"),
    ("O_WRONLY", "ouverture en écriture"),
    (".write(true)", "ouverture en écriture"),
    (".append(true)", "ouverture en écriture"),
    ("uinput", "création de périphérique virtuel"),
    ("libc::write", "écriture brute sur un descripteur"),
    ("SendInput", "injection d'entrées Windows"),
    ("keybd_event", "injection clavier Windows"),
    ("RIDEV_NOLEGACY", "blocage des entrées Windows"),
    ("XInputSetState", "écriture vers une manette XInput (vibration)"),
    ("XInputEnable", "coupure des manettes XInput pour les autres programmes"),
    ("SetWindowsHookEx", "crochet global Windows"),
    ("BlockInput", "blocage des entrées Windows"),
    ("mouse_event", "injection souris Windows"),
    ("SPI_SETFOREGROUNDLOCKTIMEOUT", "modification d'un réglage système de Windows"),
    ("LockSetForegroundWindow", "verrouillage du premier plan pour les autres programmes"),
];

/// Exception explicite, sur la ligne même : écriture dans un fichier qui n'est pas un
/// périphérique (journal du service). Chaque usage reste visible à la relecture.
const ALLOWED_MARK: &str = "no_grab: allowed";

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Retire les modules `#[cfg(test)]` (jusqu'à la fin du fichier, par convention du projet),
/// les fichiers entiers de tests (`#![cfg(test)]` en tête) et les commentaires de
/// documentation, qui peuvent citer les motifs interdits.
fn production_code(src: &str) -> String {
    let body = match src.find("#[cfg(test)]").or_else(|| src.find("#![cfg(test)]")) {
        Some(i) => &src[..i],
        None => src,
    };
    body.lines()
        .filter(|l| {
            let t = l.trim_start();
            !(t.starts_with("//") || t.starts_with("///") || t.starts_with("//!") || l.contains(ALLOWED_MARK))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn no_forbidden_operation_in_production_code() {
    let crates_dir = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for krate in fs::read_dir(crates_dir).unwrap().flatten() {
        rust_files(&krate.path().join("src"), &mut files);
    }
    assert!(files.len() >= 5, "sources introuvables : {files:?}");

    let mut violations = Vec::new();
    for file in &files {
        let code = production_code(&fs::read_to_string(file).unwrap());
        for (pattern, why) in FORBIDDEN {
            if code.contains(pattern) {
                violations.push(format!("{} : « {} » ({})", file.display(), pattern, why));
            }
        }
    }
    assert!(violations.is_empty(), "opérations interdites trouvées :\n{}", violations.join("\n"));
}

#[test]
fn the_guard_itself_detects_violations() {
    let bad = "fn f() { ioctl(fd, EVIOCGRAB, 1); }\n#[cfg(test)]\nmod t {}";
    assert!(production_code(bad).contains("EVIOCGRAB"));
    let ok = "/// EVIOCGRAB est interdit\nfn f() {}\n#[cfg(test)]\nmod t { const X: &str = \"O_RDWR\"; }";
    assert!(!production_code(ok).contains("EVIOCGRAB"));
    assert!(!production_code(ok).contains("O_RDWR"));
    let marked = "let f = o.append(true).open(p); // no_grab: allowed (log file, not a device)\nfn g() { x.append(true); }";
    assert_eq!(production_code(marked).matches(".append(true)").count(), 1, "only the marked line is exempt");
}
