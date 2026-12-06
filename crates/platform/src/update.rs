//! Mises à jour par git, sur Linux comme sur Windows, quel que soit l'hébergeur du dépôt
//! (GitHub, GitLab…) : le programme se construit depuis la copie du dépôt (`git clone`)
//! d'où le script d'installation a été lancé.
//!
//! Deux canaux :
//! - **stable** (par défaut) : `git ls-remote --tags origin` dans cette copie (avec l'accès git
//!   de l'utilisateur : clé SSH ou identifiants HTTPS) donne la dernière release (tag `vX.Y.Z`,
//!   préversions ignorées) ; elle n'est proposée que si elle est plus récente que la version
//!   qui tourne (jamais de retour en arrière depuis une version de développement) ;
//! - **dev** : `git ls-remote origin main` donne le dernier commit, comparé au commit installé
//!   (Linux : version du paquet pacman ; Windows : fichier `installed-commit` écrit par `install.ps1`).
//!
//! S'il y a mieux, le script d'installation récupère la release (ou `main`), construit et installe
//!    (Linux : `install.sh`, `pacman` demande le mot de passe ; Windows : `install.ps1`,
//!    pour l'utilisateur seul, sans droits administrateur).
//!
//! Mode « auto » de Windows : à l'ouverture de session, le lanceur du service vérifie puis lance
//! `install.ps1 -Update` sans fenêtre et en priorité basse (ralentit le moins possible un jeu).
//! En arrière-plan, git ne demande jamais rien (ni identifiant, ni phrase de passe SSH) : il échoue.
//!
//! Aucun client HTTP, aucun jeton : rien d'autre que git. Les fonctions pures sont testées partout.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Branche suivie (comme les scripts d'installation).
pub const BRANCH: &str = "main";
/// Nom du paquet pacman (Linux).
pub const PACKAGE: &str = "controller-desktop-switcher";
/// Fichier, à côté des programmes (Windows), qui indique le commit installé.
pub const INSTALLED_COMMIT_FILE: &str = "installed-commit";
/// Fichier où le script d'installation note l'emplacement de la copie du dépôt.
pub const SOURCE_RECORD_FILE: &str = "source-dir";
/// Script d'installation, à la racine du dépôt.
pub const INSTALL_SCRIPT: &str = if cfg!(windows) { "install.ps1" } else { "install.sh" };
/// Attente maximale de la réponse du dépôt distant.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// Pause entre deux regards sur un programme lancé.
const WAIT_STEP: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// git n'est pas installé.
    NoGit,
    /// Le dépôt distant n'a pas répondu à temps.
    Timeout,
    /// Installation qui ne se met pas à jour par git (explication fournie).
    NotFromGit(String),
    Failed(String),
}

impl std::fmt::Display for UpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpdateError::NoGit => {
                let how = if cfg!(windows) { "winget install --id Git.Git" } else { "sudo pacman -S git" };
                write!(f, "git is needed for updates: install it with `{how}`.")
            }
            UpdateError::Timeout => write!(f, "the repository did not answer in time (no network?)."),
            UpdateError::NotFromGit(why) | UpdateError::Failed(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for UpdateError {}

/// Ce que suivent les mises à jour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// Les releases publiées (tags `vX.Y.Z`).
    Stable,
    /// Chaque nouveau commit de `main`.
    Dev,
}

impl Channel {
    /// Argument du script d'installation pour ce canal.
    fn script_arg(self) -> Option<&'static str> {
        match self {
            Channel::Stable => None,
            Channel::Dev => Some(if cfg!(windows) { "-Dev" } else { "--dev" }),
        }
    }
}

/// Résultat d'une vérification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    UpToDate {
        current: String,
    },
    Available {
        current: String,
        latest: String,
    },
    /// Canal stable, mais aucune release n'est encore publiée.
    NoRelease {
        current: String,
    },
}

/// Version « X.Y.Z » (avec ou sans « v ») → nombres comparables ; `None` pour une préversion
/// (« 1.0.0-rc1 ») ou tout autre texte.
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let mut next = || parts.next()?.parse::<u64>().ok();
    let version = (next()?, next()?, next()?);
    parts.next().is_none().then_some(version)
}

/// `git ls-remote --tags --refs origin` : dernière release (tag `vX.Y.Z`, préversions ignorées).
pub fn parse_release_tags(text: &str) -> Option<String> {
    text.lines()
        .filter_map(|l| l.split_once('\t')?.1.trim().strip_prefix("refs/tags/").map(str::to_string))
        .filter_map(|tag| parse_version(&tag).filter(|_| tag.starts_with('v')).map(|v| (v, tag)))
        .max_by_key(|(v, _)| *v)
        .map(|(_, tag)| tag)
}

/// Release publiée exactement sur ce commit (la plus haute s'il y en a plusieurs), d'après
/// `git ls-remote --tags` : un tag annoté apparaît deux fois, la ligne `^{}` donnant son commit.
pub fn release_at(text: &str, commit: &str) -> Option<String> {
    text.lines()
        .filter_map(|l| {
            let (sha, name) = l.split_once('\t')?;
            let tag = name.trim().strip_prefix("refs/tags/")?;
            let tag = tag.strip_suffix("^{}").unwrap_or(tag);
            (same_commit(sha.trim(), commit) && tag.starts_with('v')).then(|| tag.to_string())
        })
        .filter_map(|tag| parse_version(&tag).map(|v| (v, tag)))
        .max_by_key(|(v, _)| *v)
        .map(|(_, tag)| tag)
}

/// Version du paquet en clair : `0.12.0.r64.g5fb5ed0-1` → « 0.12.0 + 64 commits (5fb5ed0) »,
/// `0.13.0.r0.ge41c029-1` → « 0.13.0 (e41c029) ». Autre forme : inchangée.
pub fn pkgver_text(pkgver: &str) -> String {
    let parse = || {
        let (version, rest) = pkgver.split_once(".r")?;
        let (count, rest) = rest.split_once(".g")?;
        let count: u64 = count.parse().ok()?;
        let hash: String = rest.chars().take_while(char::is_ascii_hexdigit).take(7).collect();
        (hash.len() == 7).then_some(())?;
        Some(match count {
            0 => format!("{version} ({hash})"),
            1 => format!("{version} + 1 commit ({hash})"),
            n => format!("{version} + {n} commits ({hash})"),
        })
    };
    parse().unwrap_or_else(|| pkgver.to_string())
}

/// Une release est-elle plus récente que la version qui tourne ?
pub fn release_is_newer(release: &str, running: &str) -> bool {
    match (parse_version(release), parse_version(running)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

// ---- parties pures --------------------------------------------------------

/// Version du paquet pacman installé : `0.10.0.r37.g16a6fb5-1` → commit `16a6fb5`.
pub fn commit_of_pkgver(pkgver: &str) -> Option<String> {
    let start = pkgver.rfind(".g")? + 2;
    let hash: String = pkgver[start..].chars().take_while(char::is_ascii_hexdigit).collect();
    (hash.len() >= 7).then_some(hash)
}

/// Contenu du fichier `installed-commit` : un identifiant de commit.
pub fn parse_commit(text: &str) -> Option<String> {
    let t = text.trim();
    (t.len() >= 7 && t.chars().all(|c| c.is_ascii_hexdigit())).then(|| t.to_ascii_lowercase())
}

/// Le commit distant est-il celui qui est installé ?
pub fn same_commit(installed: &str, remote: &str) -> bool {
    let (a, b) = (installed.to_ascii_lowercase(), remote.to_ascii_lowercase());
    !a.is_empty() && !b.is_empty() && (a.starts_with(&b) || b.starts_with(&a))
}

/// Première ligne non vide d'un message d'erreur.
fn first_line(stderr: &str) -> &str {
    stderr.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("unknown error")
}

/// `git ls-remote` : identifiant du commit au bout de la branche demandée.
pub fn parse_ls_remote(text: &str, branch: &str) -> Option<String> {
    let wanted = format!("refs/heads/{branch}");
    text.lines().find_map(|l| {
        let (sha, name) = l.split_once('\t')?;
        (name.trim() == wanted && parse_commit(sha).is_some()).then(|| sha.to_string())
    })
}

/// Comment `git` a échoué, avec ce qu'il faut vérifier.
pub fn classify_git_error(stderr: &str, dir: &Path) -> UpdateError {
    let low = stderr.to_ascii_lowercase();
    let access = [
        "permission denied",
        "authentication failed",
        "could not read username",
        "could not read from remote",
        "terminal prompts disabled",
    ];
    if access.iter().any(|a| low.contains(a)) {
        UpdateError::Failed(format!(
            "git cannot reach the repository with your credentials ({}). Check with: git -C \"{}\" fetch",
            first_line(stderr),
            dir.display()
        ))
    } else {
        UpdateError::Failed(format!("git: {}", first_line(stderr)))
    }
}

/// Fichier qui note la copie du dépôt, sous `base` : Linux `$XDG_STATE_HOME`
/// (ou `~/.local/state`), Windows `%LOCALAPPDATA%`.
pub fn source_record(base: &Path) -> PathBuf {
    base.join(crate::APP_DIR).join(SOURCE_RECORD_FILE)
}

/// Dossier de base du fichier précédent, selon le système.
pub fn state_base() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
    }
}

/// Une copie du dépôt utilisable pour la mise à jour ?
pub fn is_source_dir(dir: &Path) -> bool {
    dir.join(INSTALL_SCRIPT).is_file() && dir.join(".git").exists()
}

// ---- appels système ---------------------------------------------------------

/// Sans personne devant l'écran : git échoue au lieu de demander un identifiant HTTPS
/// ou la phrase de passe d'une clé SSH (un agent SSH déjà chargé reste utilisé).
fn no_questions(cmd: &mut Command, background: bool) {
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    if background && std::env::var_os("GIT_SSH_COMMAND").is_none() {
        cmd.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }
}

/// Lance git sans console et attend au plus `timeout` ; `Err` interne = message d'erreur de git.
fn git(args: &[&str], timeout: Duration, background: bool) -> Result<Result<String, String>, UpdateError> {
    let mut cmd = Command::new("git");
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Jamais de question cachée (identifiant HTTPS) : échouer plutôt que d'attendre.
    no_questions(&mut cmd, background);
    no_console(&mut cmd);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(UpdateError::NoGit),
        Err(e) => return Err(UpdateError::Failed(format!("cannot run git: {e}"))),
    };
    // Lecture dans des fils : un tube plein ne doit jamais bloquer git.
    let mut out = child.stdout.take().map(reader);
    let mut err = child.stderr.take().map(reader);
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(UpdateError::Timeout);
            }
            Ok(None) => std::thread::sleep(WAIT_STEP),
            Err(e) => return Err(UpdateError::Failed(format!("git: {e}"))),
        }
    };
    let stdout = out.take().map(|h| h.join().unwrap_or_default()).unwrap_or_default();
    let stderr = err.take().map(|h| h.join().unwrap_or_default()).unwrap_or_default();
    Ok(if status.success() { Ok(stdout) } else { Err(stderr) })
}

fn reader(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = pipe.read_to_string(&mut s);
        s
    })
}

#[cfg(windows)]
fn no_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    /// `CREATE_NO_WINDOW` : pas de fenêtre de console qui clignote.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn no_console(_: &mut Command) {}

/// Version installée : (texte à afficher, commit), d'après le paquet pacman.
#[cfg(not(windows))]
pub fn installed() -> Result<(String, String), UpdateError> {
    let out = Command::new("pacman").args(["-Q", PACKAGE]).stderr(Stdio::null()).output().map_err(|_| {
        UpdateError::NotFromGit("pacman is not available: cds update only updates the Arch / Omarchy package built by install.sh.".into())
    })?;
    if !out.status.success() {
        return Err(UpdateError::NotFromGit(
            "the controller-desktop-switcher package is not installed: run ./install.sh from your clone first.".into(),
        ));
    }
    let pkgver = String::from_utf8_lossy(&out.stdout).split_whitespace().nth(1).unwrap_or_default().to_string();
    let commit = commit_of_pkgver(&pkgver)
        .ok_or_else(|| UpdateError::NotFromGit(format!("cannot tell which commit package {pkgver} was built from.")))?;
    Ok((pkgver_text(&pkgver), commit))
}

/// Version installée : (texte à afficher, commit), d'après le fichier écrit par `install.ps1`.
#[cfg(windows)]
pub fn installed() -> Result<(String, String), UpdateError> {
    let exe = std::env::current_exe().map_err(|e| UpdateError::Failed(e.to_string()))?;
    let file = exe.parent().map(|d| d.join(INSTALLED_COMMIT_FILE)).unwrap_or_default();
    let commit = std::fs::read_to_string(&file).ok().and_then(|t| parse_commit(&t)).ok_or_else(|| {
        UpdateError::NotFromGit(
            "this copy was not installed from a git clone (installer or zip), so cds update cannot rebuild it. \
             Install it once with install.ps1 from your clone (see INSTALL.md), or run a newer installer."
                .into(),
        )
    })?;
    let short: String = commit.chars().take(7).collect();
    Ok((format!("{} (commit {short})", env!("CARGO_PKG_VERSION")), commit))
}

/// Copie du dépôt d'où le script d'installation a été lancé la dernière fois.
pub fn source_dir() -> Result<PathBuf, UpdateError> {
    let base = state_base().ok_or_else(|| UpdateError::Failed("cannot find the user folders (HOME / LOCALAPPDATA)".into()))?;
    let dir = std::fs::read_to_string(source_record(&base)).map(|t| PathBuf::from(t.trim())).ok();
    match dir {
        Some(dir) if is_source_dir(&dir) => Ok(dir),
        Some(dir) => Err(UpdateError::NotFromGit(format!(
            "your copy of the repository is no longer at {}: clone it again with git, then run {INSTALL_SCRIPT} from it once.",
            dir.display()
        ))),
        None => Err(UpdateError::NotFromGit(format!(
            "cds does not know where your copy of the repository is yet: run {INSTALL_SCRIPT} from it once (it records its location)."
        ))),
    }
}

/// Dernier commit de `main` sur le dépôt d'origine de la copie `dir`
/// (`background` : personne pour répondre à une question de git).
pub fn latest_commit(dir: &Path, background: bool) -> Result<String, UpdateError> {
    let dir_text = dir.to_string_lossy();
    let out = git(&["-C", &dir_text, "ls-remote", "--heads", "origin", BRANCH], CHECK_TIMEOUT, background)?
        .map_err(|stderr| classify_git_error(&stderr, dir))?;
    parse_ls_remote(&out, BRANCH)
        .ok_or_else(|| UpdateError::Failed(format!("branch {BRANCH} not found on the remote of {}", dir.display())))
}

/// Dernière release publiée sur le dépôt d'origine de la copie `dir` (`None` : aucune).
pub fn latest_release(dir: &Path, background: bool) -> Result<Option<String>, UpdateError> {
    let dir_text = dir.to_string_lossy();
    let out = git(&["-C", &dir_text, "ls-remote", "--tags", "--refs", "origin", "v*"], CHECK_TIMEOUT, background)?
        .map_err(|stderr| classify_git_error(&stderr, dir))?;
    Ok(parse_release_tags(&out))
}

/// Compare la version installée à ce que suit le canal ; renvoie aussi la copie du dépôt.
pub fn check(background: bool, channel: Channel) -> Result<(Check, PathBuf), UpdateError> {
    let (current, installed) = installed()?;
    let dir = source_dir()?;
    let check = match channel {
        Channel::Stable => match latest_release(&dir, background)? {
            None => Check::NoRelease { current },
            Some(tag) if release_is_newer(&tag, env!("CARGO_PKG_VERSION")) => Check::Available { current, latest: tag },
            Some(_) => Check::UpToDate { current },
        },
        Channel::Dev => {
            let latest = latest_commit(&dir, background)?;
            let short: String = latest.chars().take(7).collect();
            if same_commit(&installed, &latest) {
                Check::UpToDate { current }
            } else {
                // Si ce commit est une release, le dire (« 0.13.0 (main @ e41c029) ») ; les tags
                // sont une précision : sans réponse, on garde « main @ e41c029 ».
                let dir_text = dir.to_string_lossy();
                let tags =
                    git(&["-C", &dir_text, "ls-remote", "--tags", "origin", "v*"], CHECK_TIMEOUT, background).ok().and_then(Result::ok);
                let latest = match tags.as_deref().and_then(|t| release_at(t, &latest)) {
                    Some(tag) => format!("{} ({BRANCH} @ {short})", tag.trim_start_matches('v')),
                    None => format!("{BRANCH} @ {short}"),
                };
                Check::Available { current, latest }
            }
        }
    };
    Ok((check, dir))
}

/// Windows PowerShell 5.1 (présent sur tout Windows), sans le `PSModulePath` hérité : lancé
/// depuis PowerShell 7, il recevrait les chemins de modules de celui-ci et ne trouverait plus
/// les siens (Get-FileHash introuvable, vu en CI).
fn windows_powershell() -> Command {
    let mut cmd = Command::new("powershell.exe");
    cmd.env_remove("PSModulePath");
    cmd
}

/// Lance le script d'installation de la copie `dir` en mode mise à jour, dans ce terminal.
pub fn run_install_script(dir: &Path, channel: Channel) -> Result<(), UpdateError> {
    let script = dir.join(INSTALL_SCRIPT);
    let status = if cfg!(windows) {
        // Script de la copie du dépôt de l'utilisateur ; « Bypass » ne vaut que pour ce lancement
        // (la stratégie d'exécution par défaut de Windows refuse tout script local).
        windows_powershell()
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .arg("-Update")
            .args(channel.script_arg())
            .current_dir(dir)
            .status()
    } else {
        Command::new(&script).arg("--update").args(channel.script_arg()).current_dir(dir).status()
    }
    .map_err(|e| UpdateError::Failed(format!("cannot run {}: {e}", script.display())))?;
    if status.success() {
        Ok(())
    } else {
        Err(UpdateError::Failed(format!("{INSTALL_SCRIPT} failed ({status}); the installed version is unchanged.")))
    }
}

/// Mode « auto » (Windows) : lance `install.ps1 -Update` sans fenêtre, en priorité basse
/// (les compilateurs lancés par le script en héritent), et rend la main tout de suite.
/// Sa sortie va dans `output`.
#[cfg(windows)]
pub fn spawn_background_update(dir: &Path, output: &Path, channel: Channel) -> Result<(), UpdateError> {
    use std::os::windows::process::CommandExt;
    /// `IDLE_PRIORITY_CLASS` : ne prend que le processeur que personne d'autre n'utilise.
    const IDLE_PRIORITY_CLASS: u32 = 0x0000_0040;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let fail = |e: std::io::Error| UpdateError::Failed(format!("cannot start the background update: {e}"));
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(fail)?;
    }
    let log = std::fs::File::create(output).map_err(fail)?;
    let mut cmd = windows_powershell();
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(dir.join(INSTALL_SCRIPT))
        .arg("-Update")
        .args(channel.script_arg())
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(fail)?)
        .stderr(log)
        .creation_flags(CREATE_NO_WINDOW | IDLE_PRIORITY_CLASS);
    no_questions(&mut cmd, true);
    cmd.spawn().map(|_| ()).map_err(fail)
}

#[cfg(test)]
mod tests {

    #[test]
    fn releases_are_tags_and_never_go_back() {
        assert_eq!(parse_version("v0.12.0"), Some((0, 12, 0)));
        assert_eq!(parse_version("1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("v1.0.0-rc1"), None, "pre-release");
        assert_eq!(parse_version("v1.0"), None);
        assert_eq!(parse_version("v1.0.0.1"), None);
        let remote = "aaaaaaa\trefs/tags/v0.9.0\nbbbbbbb\trefs/tags/v0.12.0\ncccccc1\trefs/tags/v0.10.3\nddddddd\trefs/tags/v1.0.0-rc1\neeeeeee\trefs/tags/nightly\n";
        assert_eq!(parse_release_tags(remote).as_deref(), Some("v0.12.0"), "highest version, not the last line");
        assert_eq!(parse_release_tags("aaaaaaa\trefs/tags/v0.9.0\nbbbbbbb\trefs/tags/v0.10.0\n").as_deref(), Some("v0.10.0"), "0.10 > 0.9");
        assert_eq!(parse_release_tags(""), None, "no release yet");
        assert!(release_is_newer("v0.12.0", "0.11.0"));
        assert!(!release_is_newer("v0.12.0", "0.12.0"), "same version: up to date (even a development build of it)");
        assert!(!release_is_newer("v0.11.0", "0.12.0"), "never back to an older release");
        assert!(!release_is_newer("garbage", "0.12.0"));
    }

    #[test]
    fn the_channel_reaches_the_install_script() {
        assert_eq!(Channel::Stable.script_arg(), None);
        assert!(Channel::Dev.script_arg().is_some_and(|a| a.ends_with("ev")));
    }

    use super::*;

    #[test]
    fn readable_versions() {
        assert_eq!(pkgver_text("0.12.0.r64.g5fb5ed0-1"), "0.12.0 + 64 commits (5fb5ed0)");
        assert_eq!(pkgver_text("0.13.0.r0.ge41c029-1"), "0.13.0 (e41c029)");
        assert_eq!(pkgver_text("0.13.0.r1.gabcdef0-1"), "0.13.0 + 1 commit (abcdef0)");
        assert_eq!(pkgver_text("0.10.0-1"), "0.10.0-1", "other forms unchanged");
        let tags = "aaaa1111\trefs/tags/v0.12.1\nbbbb2222\trefs/tags/v0.13.0\ncccc3333\trefs/tags/v0.12.0\n\
                    dddd4444\trefs/tags/v0.12.0^{}\n";
        assert_eq!(release_at(tags, "bbbb2222ffff").as_deref(), Some("v0.13.0"));
        assert_eq!(release_at(tags, "dddd4444").as_deref(), Some("v0.12.0"), "annotated tag: its commit is the ^{{}} line");
        assert_eq!(release_at(tags, "eeee5555"), None, "main is not a release");
    }

    #[test]
    fn installed_commits() {
        assert_eq!(commit_of_pkgver("0.10.0.r37.g16a6fb5-1").as_deref(), Some("16a6fb5"));
        assert_eq!(commit_of_pkgver("0.10.0-1"), None);
        assert_eq!(parse_commit("16A6FB5C0FFEE\r\n").as_deref(), Some("16a6fb5c0ffee"), "file written on Windows");
        assert_eq!(parse_commit("not a commit"), None);
        assert_eq!(parse_commit(""), None);
        assert!(same_commit("16a6fb5", "16a6fb5c0ffee"));
        assert!(!same_commit("16a6fb5", "ac28162aa"));
        assert!(!same_commit("", "ac28162"));
    }

    #[test]
    fn git_answers_and_errors() {
        let out = "16a6fb5c0ffee16a6fb5c0ffee16a6fb5c0ffee1\trefs/heads/main\n";
        assert_eq!(parse_ls_remote(out, "main").as_deref(), Some("16a6fb5c0ffee16a6fb5c0ffee16a6fb5c0ffee1"));
        assert_eq!(parse_ls_remote("abcdef1234\trefs/heads/main-old\n", "main"), None, "exact branch only");
        assert_eq!(parse_ls_remote("", "main"), None);
        let dir = Path::new("/home/a/cds");
        let e = classify_git_error("git@gitlab.com: Permission denied (publickey).\nfatal: Could not read from remote repository.", dir);
        let text = e.to_string();
        assert!(text.contains("credentials") && text.contains("git -C \"/home/a/cds\" fetch"), "{text}");
        assert!(classify_git_error("fatal: unable to access: Could not resolve host", dir).to_string().starts_with("git: fatal"));
        assert!(UpdateError::NoGit.to_string().contains("install it"));
    }

    #[test]
    fn source_record_location() {
        assert_eq!(source_record(Path::new("/x")), Path::new("/x/controller-desktop-switcher/source-dir"));
    }

    #[test]
    fn a_folder_without_the_script_or_git_is_not_a_clone() {
        let dir = std::env::temp_dir().join(format!("cds-update-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        assert!(!is_source_dir(&dir), "no install script");
        std::fs::write(dir.join(INSTALL_SCRIPT), "").unwrap();
        assert!(is_source_dir(&dir));
        std::fs::remove_dir_all(dir.join(".git")).unwrap();
        assert!(!is_source_dir(&dir), "not a git clone");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
