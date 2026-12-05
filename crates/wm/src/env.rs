//! Détection de l'environnement graphique.

use std::fs;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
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
            "{} session · desktop {} · Hyprland {}",
            self.session_type.as_deref().unwrap_or("unknown"),
            self.current_desktop.as_deref().unwrap_or("unknown"),
            if self.hyprland_signature.is_some() { "announced by the environment" } else { "not announced by the environment" }
        )
    }
}

fn newest_first(mut dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    dirs.sort_by_key(|d| std::cmp::Reverse(fs::metadata(d).and_then(|m| m.modified()).ok()));
    dirs
}

fn instance_dirs(base: &Path) -> Vec<PathBuf> {
    fs::read_dir(base).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
}

/// Sockets de commandes possibles, du plus probable au moins probable.
///
/// 1. `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/.socket.sock` (emplacement officiel) ;
/// 2. sans la variable (service lancé hors de la session, ou Hyprland redémarré), les
///    instances trouvées dans `$XDG_RUNTIME_DIR/hypr/`, la plus récente d'abord.
///
/// L'ancien emplacement `/tmp/hypr/` (Hyprland < 0.40) n'est volontairement plus
/// utilisé : `/tmp` est partagé entre utilisateurs, un autre compte pourrait y
/// déposer un faux socket.
pub fn candidate_sockets(env: &SessionEnv) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let runtime_hypr = env.xdg_runtime_dir.as_ref().map(|d| d.join("hypr"));
    if let (Some(his), Some(base)) = (&env.hyprland_signature, &runtime_hypr) {
        // La signature vient de l'environnement : un « .. » ou un « / » sortirait du dossier.
        if !his.is_empty() && !his.contains(['/', '\\']) && his != ".." && his != "." {
            out.push(base.join(his).join(".socket.sock"));
        }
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

/// Vrai socket Unix (pas un lien symbolique) appartenant à l'utilisateur courant.
pub fn is_trusted_socket(path: &Path) -> bool {
    // SAFETY: geteuid ne peut pas échouer et n'a pas d'effet de bord.
    let me = unsafe { libc::geteuid() };
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket() && m.uid() == me)
}

/// Cherche un socket Hyprland fiable. Ne se connecte pas : la vérification
/// réelle se fait à la première requête.
pub fn detect(env: &SessionEnv) -> Environment {
    if let Some(socket) = candidate_sockets(env).into_iter().find(|p| is_trusted_socket(p)) {
        return Environment::Hyprland { socket };
    }
    let desktop = env.current_desktop.clone().unwrap_or_else(|| "unknown".into());
    let reason = match env.session_type.as_deref() {
        Some("x11") => format!("X11 session ({desktop}): not supported yet (planned later)."),
        Some("wayland") => format!(
            "Wayland session without Hyprland ({desktop}): on Wayland only the compositor can switch workspaces, \
             and this one is not supported yet."
        ),
        _ => "no graphical session found (start the service from your Hyprland session).".into(),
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
        let env =
            SessionEnv { xdg_runtime_dir: Some("/run/user/1000".into()), hyprland_signature: Some("abc".into()), ..Default::default() };
        let c = candidate_sockets(&env);
        assert_eq!(c[0], PathBuf::from("/run/user/1000/hypr/abc/.socket.sock"));
        assert!(c.iter().all(|p| !p.starts_with("/tmp")), "no shared /tmp location: {c:?}");
    }

    #[test]
    fn signature_cannot_escape_the_runtime_dir() {
        // Dossier de session vide et propre au test : sur une vraie machine, /run/user/1000/hypr
        // contient l'instance Hyprland en cours, que la recherche de secours trouverait.
        let rt = tmpdir("escape");
        for bad in ["../../etc", "a/b", ".."] {
            let env = SessionEnv { xdg_runtime_dir: Some(rt.clone()), hyprland_signature: Some(bad.into()), ..Default::default() };
            assert!(candidate_sockets(&env).is_empty(), "{bad}");
        }
        // Avec une vraie instance présente, elle est proposée, jamais un chemin tiré de la signature.
        fs::create_dir_all(rt.join("hypr/real")).unwrap();
        let env = SessionEnv { xdg_runtime_dir: Some(rt.clone()), hyprland_signature: Some("../../etc".into()), ..Default::default() };
        assert_eq!(candidate_sockets(&env), vec![rt.join("hypr/real/.socket.sock")]);
    }

    #[test]
    fn only_real_sockets_of_this_user_are_trusted() {
        let rt = tmpdir("trust");
        let file = rt.join("plain");
        fs::write(&file, b"").unwrap();
        assert!(!is_trusted_socket(&file), "a regular file is not a socket");
        let sock = rt.join("real.sock");
        let _listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        assert!(is_trusted_socket(&sock));
        let link = rt.join("link.sock");
        std::os::unix::fs::symlink(&sock, &link).unwrap();
        assert!(!is_trusted_socket(&link), "symlinks are refused");
        let _ = fs::remove_dir_all(&rt);
    }

    #[test]
    fn instances_found_without_signature() {
        let rt = tmpdir("scan");
        fs::create_dir_all(rt.join("hypr/inst1")).unwrap();
        let _listener = std::os::unix::net::UnixListener::bind(rt.join("hypr/inst1/.socket.sock")).unwrap();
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
        assert!(matches!(detect(&env), Environment::Unsupported { reason } if reason.contains("compositor")));
        assert!(matches!(detect(&SessionEnv::default()), Environment::Unsupported { .. }));
    }
}
