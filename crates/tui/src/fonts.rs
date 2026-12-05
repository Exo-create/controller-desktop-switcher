//! Choix de l'apparence : arrondie (pastilles Nerd Font) ou carrée.
//!
//! Il n'existe pas de moyen standard de demander au terminal quelle police il
//! utilise. On recoupe donc des indices, du plus sûr au moins sûr :
//! 1. `NERD_FONTS=1` / `NERD_FONTS=0` (convention d'autres outils) ;
//! 2. Ghostty dessine lui-même les demi-cercles U+E0B4 / U+E0B6 ;
//! 3. la police écrite dans la configuration du terminal (Alacritty, Kitty,
//!    Ghostty) ou donnée par `omarchy-font-current` ;
//! 4. une police « Symbols Nerd Font » installée (repli de fontconfig) ;
//! 5. console Linux : toujours carré.
//!
//! Le réglage « Look » de l'onglet Settings permet de forcer l'un ou l'autre.

use std::path::{Path, PathBuf};
use std::process::Command;

use config::Look;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Rounded,
    Square,
    /// Lettres et `+-|` seulement : terminal ou police sans caractères de dessin.
    Ascii,
}

/// Indices recueillis une fois au démarrage.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Probe {
    /// Valeur de `NERD_FONTS`.
    pub nerd_env: Option<String>,
    /// Terminal reconnu : « ghostty », « kitty », « alacritty », « linux console »…
    pub terminal: Option<String>,
    /// Police principale configurée, si on l'a trouvée.
    pub font: Option<String>,
    /// Une police de symboles Nerd Font est installée.
    pub symbols_installed: bool,
    /// Une police Nerd Font, quelle qu'elle soit, est installée.
    pub any_nerd_installed: bool,
    /// La langue du système annonce un jeu de caractères qui n'est pas UTF-8 (ou « C » dans
    /// la console Linux) : les caractères de dessin s'afficheraient mal.
    pub not_utf8: bool,
}

/// Jeu de caractères d'après `LC_ALL`, `LC_CTYPE` puis `LANG` (le premier défini compte).
/// Vrai seulement si un jeu autre qu'UTF-8 est annoncé, ou « C » / « POSIX » dans la
/// console Linux : ailleurs, les terminaux sont en UTF-8 même avec `LANG=C`.
pub fn locale_not_utf8(get: &dyn Fn(&str) -> Option<String>, linux_console: bool) -> bool {
    let Some(locale) = ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(|k| get(k)) else { return false };
    let lower = locale.to_ascii_lowercase();
    if lower == "c" || lower == "posix" {
        return linux_console;
    }
    match lower.split_once('.') {
        Some((_, charset)) => {
            let charset = charset.split('@').next().unwrap_or(charset);
            charset != "utf-8" && charset != "utf8"
        }
        None => false,
    }
}

pub fn is_nerd_font(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("nerd font") || n.ends_with(" nf") || n.ends_with(" nfm") || n.ends_with(" nfp") || n.contains(" nf ")
}

/// Décision pure, testée sans système.
pub fn decide(look: Look, p: &Probe) -> (Shape, String) {
    match look {
        Look::Rounded => return (Shape::Rounded, "forced in Settings".into()),
        Look::Square => return (Shape::Square, "forced in Settings".into()),
        Look::Ascii => return (Shape::Ascii, "forced in Settings".into()),
        Look::Auto => {}
    }
    if p.not_utf8 {
        return (Shape::Ascii, "the system language is not UTF-8".into());
    }
    match p.nerd_env.as_deref() {
        Some("1") => return (Shape::Rounded, "NERD_FONTS=1".into()),
        Some("0") => return (Shape::Square, "NERD_FONTS=0".into()),
        _ => {}
    }
    let term = p.terminal.as_deref().unwrap_or("this terminal");
    if term == "linux console" {
        return (Shape::Square, "Linux console".into());
    }
    if term == "ghostty" {
        return (Shape::Rounded, "Ghostty draws the rounded glyphs itself".into());
    }
    match &p.font {
        Some(font) if is_nerd_font(font) => (Shape::Rounded, format!("{font} in {term}")),
        Some(font) if p.symbols_installed => (Shape::Rounded, format!("{font} + Symbols Nerd Font fallback")),
        Some(font) => (Shape::Square, format!("{font} has no rounded glyphs")),
        None if p.any_nerd_installed => (Shape::Rounded, "a Nerd Font is installed (font of the terminal unknown)".into()),
        None => (Shape::Square, "no Nerd Font found".into()),
    }
}

/// Valeur d'une ligne `clé = valeur` / `clé valeur`, guillemets retirés.
fn value_of(line: &str, key: &str) -> Option<String> {
    let rest = line.trim().strip_prefix(key)?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('=').unwrap_or(rest).trim();
    let v = rest.trim_matches('"').trim_matches('\'').trim();
    (!v.is_empty() && !rest.starts_with('#')).then(|| v.to_string())
}

/// Police de Windows Terminal : première valeur `"face": "…"` de settings.json.
pub fn json_face(text: &str) -> Option<String> {
    let i = text.find("\"face\"")?;
    let rest = text[i + 6..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string()).filter(|f| !f.is_empty())
}

/// Première police trouvée dans un fichier de configuration de terminal.
pub fn font_in_config(text: &str, key: &str) -> Option<String> {
    text.lines().filter(|l| !l.trim_start().starts_with('#')).find_map(|l| value_of(l, key))
}

fn terminal_from_env(get: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let term = get("TERM").unwrap_or_default();
    if term == "linux" {
        Some("linux console".into())
    } else if get("WT_SESSION").is_some() {
        Some("windows terminal".into())
    } else if term.contains("ghostty") || get("GHOSTTY_RESOURCES_DIR").is_some() {
        Some("ghostty".into())
    } else if term.contains("kitty") || get("KITTY_WINDOW_ID").is_some() {
        Some("kitty".into())
    } else if term.contains("alacritty") || get("ALACRITTY_WINDOW_ID").is_some() {
        Some("alacritty".into())
    } else {
        get("TERM_PROGRAM").map(|t| t.to_lowercase())
    }
}

fn config_font(terminal: &str, home: &Path) -> Option<String> {
    let cfg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    let (files, key): (Vec<PathBuf>, &str) = match terminal {
        "alacritty" => (vec![cfg.join("alacritty/alacritty.toml"), cfg.join("alacritty/alacritty.yml")], "family"),
        "kitty" => (vec![cfg.join("kitty/kitty.conf")], "font_family"),
        "ghostty" => (vec![cfg.join("ghostty/config")], "font-family"),
        _ => return None,
    };
    files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).find_map(|t| font_in_config(&t, key))
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Recueille les indices (lit quelques fichiers, lance `fc-list` une fois).
pub fn probe() -> Probe {
    let get = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let terminal = terminal_from_env(&get);
    let home = get("HOME").map(PathBuf::from).unwrap_or_default();
    let windows_terminal = || {
        let local = get("LOCALAPPDATA")?;
        let settings = PathBuf::from(local).join("Packages/Microsoft.WindowsTerminal_8wekyb3d8bbwe/LocalState/settings.json");
        // Sans police réglée, Windows Terminal utilise Cascadia Mono (sans demi-cercles Nerd Font).
        Some(std::fs::read_to_string(settings).ok().and_then(|t| json_face(&t)).unwrap_or_else(|| "Cascadia Mono".into()))
    };
    let font = terminal
        .as_deref()
        .and_then(|t| if t == "windows terminal" { windows_terminal() } else { config_font(t, &home) })
        .or_else(|| run("omarchy-font-current", &[]).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
    let families = run("fc-list", &[":", "family"]).unwrap_or_default();
    Probe {
        nerd_env: get("NERD_FONTS"),
        font,
        symbols_installed: families.lines().any(|l| l.contains("Symbols Nerd Font")),
        any_nerd_installed: families.lines().any(is_nerd_font),
        not_utf8: cfg!(unix) && locale_not_utf8(&get, terminal.as_deref() == Some("linux console")),
        terminal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(terminal: Option<&str>, font: Option<&str>) -> Probe {
        Probe { terminal: terminal.map(Into::into), font: font.map(Into::into), ..Probe::default() }
    }

    #[test]
    fn nerd_font_names() {
        assert!(is_nerd_font("JetBrainsMono Nerd Font"));
        assert!(is_nerd_font("CaskaydiaMono Nerd Font Mono"));
        assert!(is_nerd_font("JetBrainsMono NF"));
        assert!(!is_nerd_font("JetBrains Mono"));
        assert!(!is_nerd_font("DejaVu Sans Mono"));
    }

    #[test]
    fn decisions() {
        assert_eq!(decide(Look::Auto, &probe(Some("alacritty"), Some("JetBrainsMono Nerd Font"))).0, Shape::Rounded);
        assert_eq!(decide(Look::Auto, &probe(Some("alacritty"), Some("Iosevka"))).0, Shape::Square);
        let mut p = probe(Some("kitty"), Some("Iosevka"));
        p.symbols_installed = true;
        assert_eq!(decide(Look::Auto, &p).0, Shape::Rounded, "fontconfig fallback");
        assert_eq!(decide(Look::Auto, &probe(Some("ghostty"), None)).0, Shape::Rounded);
        assert_eq!(decide(Look::Auto, &probe(Some("linux console"), Some("JetBrainsMono Nerd Font"))).0, Shape::Square);
        assert_eq!(decide(Look::Auto, &probe(None, None)).0, Shape::Square);
        let mut p = probe(None, None);
        p.any_nerd_installed = true;
        assert_eq!(decide(Look::Auto, &p).0, Shape::Rounded);
        let mut p = probe(Some("alacritty"), Some("JetBrainsMono Nerd Font"));
        p.nerd_env = Some("0".into());
        assert_eq!(decide(Look::Auto, &p).0, Shape::Square, "NERD_FONTS=0 wins");
        assert_eq!(decide(Look::Square, &probe(Some("ghostty"), None)).0, Shape::Square, "Settings win");
        assert_eq!(decide(Look::Rounded, &probe(Some("linux console"), None)).0, Shape::Rounded);
        let (_, why) = decide(Look::Auto, &probe(Some("alacritty"), Some("JetBrainsMono Nerd Font")));
        assert_eq!(why, "JetBrainsMono Nerd Font in alacritty");
    }

    #[test]
    fn ascii_when_the_locale_is_not_utf8() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(key, _)| *key == k).map(|(_, v)| v.to_string())
        };
        assert!(!locale_not_utf8(&env(&[("LANG", "fr_CH.UTF-8")]), false));
        assert!(!locale_not_utf8(&env(&[("LANG", "en_US.utf8")]), true));
        assert!(locale_not_utf8(&env(&[("LANG", "fr_FR.ISO-8859-1")]), false));
        assert!(locale_not_utf8(&env(&[("LC_ALL", "de_DE@euro.ISO-8859-15"), ("LANG", "de_DE.UTF-8")]), false), "LC_ALL wins");
        assert!(!locale_not_utf8(&env(&[("LANG", "C")]), false), "C in a modern terminal is still UTF-8");
        assert!(locale_not_utf8(&env(&[("LANG", "C")]), true), "but not in the Linux console");
        assert!(!locale_not_utf8(&env(&[]), true), "nothing said: keep Unicode");
        let mut p = probe(Some("alacritty"), Some("JetBrainsMono Nerd Font"));
        p.not_utf8 = true;
        assert_eq!(decide(Look::Auto, &p).0, Shape::Ascii);
        assert_eq!(decide(Look::Rounded, &p).0, Shape::Rounded, "Settings win");
        assert_eq!(decide(Look::Ascii, &probe(None, None)).0, Shape::Ascii);
    }

    #[test]
    fn terminal_config_files() {
        let alacritty = "[font]\nsize = 9\n\n[font.normal]\nfamily = \"JetBrainsMono Nerd Font\"\nstyle = \"Regular\"\n";
        assert_eq!(font_in_config(alacritty, "family").as_deref(), Some("JetBrainsMono Nerd Font"));
        let kitty = "# font_family Fira\nfont_family      CaskaydiaMono Nerd Font\nbold_font auto\n";
        assert_eq!(font_in_config(kitty, "font_family").as_deref(), Some("CaskaydiaMono Nerd Font"));
        let ghostty = "theme = x\nfont-family = \"JetBrainsMono Nerd Font\"\nfont-size = 9\n";
        assert_eq!(font_in_config(ghostty, "font-family").as_deref(), Some("JetBrainsMono Nerd Font"));
        assert_eq!(font_in_config("font-size = 9\n", "font-family"), None);
        let wt = r#"{ "profiles": { "defaults": { "font": { "face": "CaskaydiaCove Nerd Font", "size": 11 } } } }"#;
        assert_eq!(json_face(wt).as_deref(), Some("CaskaydiaCove Nerd Font"));
        assert_eq!(json_face("{}"), None);
    }

    #[test]
    fn terminals_from_environment() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(key, _)| *key == k).map(|(_, v)| v.to_string())
        };
        assert_eq!(terminal_from_env(&env(&[("TERM", "xterm-ghostty")])).as_deref(), Some("ghostty"));
        assert_eq!(terminal_from_env(&env(&[("TERM", "xterm-kitty")])).as_deref(), Some("kitty"));
        assert_eq!(terminal_from_env(&env(&[("TERM", "alacritty")])).as_deref(), Some("alacritty"));
        assert_eq!(terminal_from_env(&env(&[("TERM", "xterm-256color"), ("ALACRITTY_WINDOW_ID", "1")])).as_deref(), Some("alacritty"));
        assert_eq!(terminal_from_env(&env(&[("TERM", "linux")])).as_deref(), Some("linux console"));
        assert_eq!(terminal_from_env(&env(&[("WT_SESSION", "abc")])).as_deref(), Some("windows terminal"));
    }
}
