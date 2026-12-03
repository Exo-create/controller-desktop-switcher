//! Détection de l'environnement graphique.

use std::fs;
use std::path::{Path, PathBuf};

/// Variables d'environnement utiles, lues une fois (testable sans toucher au vrai environnement).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionEnv {
    pub xdg_runtime_dir: Option<PathBuf>,
    pub hyprland_signature: Option<String>,
    pub session_type: Option<String>,
    pub current_desktop: Option<String>,
    pub wayland_display: Option<String>,
    pub display: Option<String>,
}

impl SessionEnv {
    pub fn from_process() -> Self {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        Self {
            xdg_runtime_dir: var("XDG_RUNTIME_DIR").map(PathBuf::from),
            hyprland_signature: var("HYPRLAND_INSTANCE_SIGNATURE"),
            session_type: var("XDG_SESSION_TYPE"),
            current_desktop: var("XDG_CURRENT_DESKTOP"),
            wayland_display: var("WAYLAND_DISPLAY"),
            display: var("DISPLAY"),
        }
    }

    /// Résumé lisible pour le diagnostic.
    pub fn summary(&self) -> String {
        format!(
            "session {} · bureau {} · Hyprland {}",
            self.session_type.as_deref().unwrap_or("inconnue"),
            self.current_desktop.as_deref().unwrap_or("inconnu"),
            if self.hyprland_signature.is_some() { "signalé par la variable d'environnement" } else { "non signalé" }
        )
    }
}

fn newest_first(mut dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    dirs.sort_by_key(|d| std::cmp::Reverse(fs::metadata(d).and_then(|m| m.modified()).ok()));
    dirs
}

fn instance_dirs(base: &Path) -> Vec<PathBuf> {
    fs::read_dir(base)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default()
}

/// Sockets de commandes possibles, du plus probable au moins probable.
///
/// 1. `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/.socket.sock` (emplacement officiel) ;
/// 2. `/tmp/hypr/$HYPRLAND_INSTANCE_SIGNATURE/.socket.sock` (anciennes versions) ;
/// 3. sans la variable (service lancé hors de la session), les instances trouvées
///    dans `$XDG_RUNTIME_DIR/hypr/`, la plus récente d'abord.
pub fn candidate_sockets(env: &SessionEnv) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let runtime_hypr = env.xdg_runtime_dir.as_ref().map(|d| d.join("hypr"));
    if let Some(his) = &env.hyprland_signature {
        if let Some(base) = &runtime_hypr {
            out.push(base.join(his).join(".socket.sock"));
        }
        out.push(Path::new("/tmp/hypr").join(his).join(".socket.sock"));
    }
    if let Some(base) = &runtime_hypr {
        for dir in newest_first(instance_dirs(base)) {
            let sock = dir.join(".socket.sock");
            if !out.contains(&sock) {
                out.push(sock);
            }
        }
    }
    out
}

/// Environnement détecté.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Environment {
    /// Hyprland joignable par ce socket.
    Hyprland { socket: PathBuf },
    /// Autre environnement : les actions de bureau sont désactivées, avec la raison.
    Unsupported { reason: String },
}

/// Cherche un socket Hyprland existant. Ne se connecte pas : la vérification
/// réelle se fait à la première requête.
pub fn detect(env: &SessionEnv) -> Environment {
    if let Some(socket) = candidate_sockets(env).into_iter().find(|p| p.exists()) {
        return Environment::Hyprland { socket };
    }
    let desktop = env.current_desktop.clone().unwrap_or_else(|| "inconnu".into());
    let reason = match env.session_type.as_deref() {
        Some("x11") => format!("session X11 ({desktop}) : pas encore prise en charge (prévu plus tard)."),
        Some("wayland") => format!(
            "session Wayland sans Hyprland ({desktop}) : sous Wayland, seul le compositeur peut changer de bureau, \
             et celui-ci n'est pas encore pris en charge."
        ),
        _ => "aucune session graphique détectée (lance le service depuis ta session Hyprland).".into(),
    };
    Environment::Unsupported { reason }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cds-wm-env-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn official_path_comes_first() {
        let env = SessionEnv {
            xdg_runtime_dir: Some("/run/user/1000".into()),
            hyprland_signature: Some("abc".into()),
            ..Default::default()
        };
        let c = candidate_sockets(&env);
        assert_eq!(c[0], PathBuf::from("/run/user/1000/hypr/abc/.socket.sock"));
        assert_eq!(c[1], PathBuf::from("/tmp/hypr/abc/.socket.sock"));
    }

    #[test]
    fn instances_found_without_signature() {
        let rt = tmpdir("scan");
        fs::create_dir_all(rt.join("hypr/inst1")).unwrap();
        fs::write(rt.join("hypr/inst1/.socket.sock"), b"").unwrap();
        let env = SessionEnv { xdg_runtime_dir: Some(rt.clone()), ..Default::default() };
        assert_eq!(candidate_sockets(&env), vec![rt.join("hypr/inst1/.socket.sock")]);
        assert_eq!(detect(&env), Environment::Hyprland { socket: rt.join("hypr/inst1/.socket.sock") });
        let _ = fs::remove_dir_all(&rt);
    }

    #[test]
    fn unsupported_environments_explain_why() {
        let env = SessionEnv { session_type: Some("x11".into()), current_desktop: Some("XFCE".into()), ..Default::default() };
        match detect(&env) {
            Environment::Unsupported { reason } => assert!(reason.contains("X11") && reason.contains("XFCE"), "{reason}"),
            other => panic!("{other:?}"),
        }
        let env = SessionEnv { session_type: Some("wayland".into()), current_desktop: Some("GNOME".into()), ..Default::default() };
        assert!(matches!(detect(&env), Environment::Unsupported { reason } if reason.contains("compositeur")));
        assert!(matches!(detect(&SessionEnv::default()), Environment::Unsupported { .. }));
    }
}
