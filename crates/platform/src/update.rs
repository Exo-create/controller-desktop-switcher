//! Mises à jour. Aucun client HTTP n'est embarqué : on passe par les outils qui portent
//! déjà l'accès de l'utilisateur au dépôt privé.
//!
//! - Linux : `git`, dans la copie du dépôt d'où `install.sh` a été lancé (ses identifiants,
//!   SSH ou HTTPS, sont ceux de l'utilisateur). Dernier commit de `main`, reconstruit en
//!   paquet pacman par `install.sh` (c'est `pacman` qui demande le mot de passe).
//! - Windows : la CLI GitHub (`gh`), car télécharger le fichier d'une *release* d'un dépôt
//!   privé demande une connexion à GitHub, ce que `git` ne fait pas.
//!
//! Les fonctions pures (versions, réponses de git et de gh) sont testées partout.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Dépôt GitHub du projet.
pub const REPO: &str = "Exo-create/controller-desktop-switcher";
/// Branche suivie par les mises à jour Linux (comme `install.sh`).
pub const BRANCH: &str = "main";
/// Nom du paquet pacman.
pub const PACKAGE: &str = "controller-desktop-switcher";
/// Fin du nom de l'installateur Windows dans une release.
pub const INSTALLER_SUFFIX: &str = "-windows-setup.exe";
/// Attente maximale d'une question à GitHub (vérification).
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
/// Attente maximale du téléchargement de l'installateur.
pub const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
/// Pause entre deux regards sur un programme lancé.
const WAIT_STEP: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// Programme nécessaire absent (`git` ou `gh`).
    Missing(&'static str),
    /// `gh` n'est pas connecté à GitHub.
    NotSignedIn,
    /// Aucune release publiée (Windows).
    NoRelease,
    /// GitHub n'a pas répondu à temps.
    Timeout,
    /// Installation non faite par le paquet / l'installateur (mise à jour impossible ici).
    NotPackaged(String),
    Failed(String),
}

impl std::fmt::Display for UpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpdateError::Missing("gh") => write!(
                f,
                "the GitHub CLI (gh) is needed to download releases of the private repository: install it with `winget install --id GitHub.cli`, then run `gh auth login`."
            ),
            UpdateError::Missing(program) => write!(f, "{program} is needed for updates: install it with `sudo pacman -S {program}`."),
            UpdateError::NotSignedIn => write!(f, "the GitHub CLI is not signed in: run `gh auth login` (the repository is private)."),
            UpdateError::NoRelease => write!(f, "no release has been published yet on GitHub."),
            UpdateError::Timeout => write!(f, "GitHub did not answer in time (no network?)."),
            UpdateError::NotPackaged(why) => write!(f, "{why}"),
            UpdateError::Failed(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for UpdateError {}

/// Résultat d'une vérification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    UpToDate { current: String },
    Available { current: String, latest: String },
}

// ---- parties pures --------------------------------------------------------

/// `v0.10.2` ou `0.10.2-1` → (0, 10, 2).
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let v = (parts.next()??, parts.next()??, parts.next()??);
    Some(v)
}

/// `latest` est-elle plus récente que `current` ?
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Release vue par `gh` : étiquette et installateur Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub installer: Option<String>,
}

/// Réponse de `gh release view --json tagName,assets --jq …` : l'étiquette puis un fichier par ligne.
pub fn parse_release(text: &str) -> Option<Release> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let tag = lines.next()?.to_string();
    let installer = lines.find(|l| l.ends_with(INSTALLER_SUFFIX)).map(str::to_string);
    Some(Release { tag, installer })
}

/// Version du paquet pacman installé : `0.10.0.r37.g16a6fb5-1` → commit `16a6fb5`.
pub fn commit_of_pkgver(pkgver: &str) -> Option<String> {
    let start = pkgver.rfind(".g")? + 2;
    let hash: String = pkgver[start..].chars().take_while(char::is_ascii_hexdigit).collect();
    (hash.len() >= 7).then_some(hash)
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
        (name.trim() == wanted && sha.len() >= 7 && sha.chars().all(|c| c.is_ascii_hexdigit())).then(|| sha.to_string())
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
            "git cannot reach the repository with your credentials ({}). Check with: git -C {} fetch",
            first_line(stderr),
            dir.display()
        ))
    } else {
        UpdateError::Failed(format!("git: {}", first_line(stderr)))
    }
}

/// Comment `gh` a échoué, d'après son message.
pub fn classify_gh_error(stderr: &str) -> UpdateError {
    let low = stderr.to_ascii_lowercase();
    if low.contains("gh auth login") || low.contains("not logged") || low.contains("authentication") {
        UpdateError::NotSignedIn
    } else if low.contains("release not found") {
        UpdateError::NoRelease
    } else {
        UpdateError::Failed(format!("gh: {}", first_line(stderr)))
    }
}

/// Arguments de l'installateur Inno Setup : `quiet` = aucune fenêtre (mise à jour automatique).
/// Les tâches choisies à la première installation sont reprises ; `start_service` ajoute
/// celle qui démarre le service (le service tournait, il doit tourner après).
pub fn installer_args(quiet: bool, start_service: bool) -> Vec<&'static str> {
    let mut args = vec![if quiet { "/VERYSILENT" } else { "/SILENT" }, "/SUPPRESSMSGBOXES", "/NORESTART"];
    if start_service {
        args.push("/MERGETASKS=startservice");
    }
    args
}

// ---- lancement de git / gh ----------------------------------------------------

/// Lance `program` sans console, attend au plus `timeout`. Renvoie la sortie si le programme
/// réussit, sinon son message d'erreur (`Err` interne) ; l'`Err` externe = lancement impossible.
fn run(program: &'static str, args: &[&str], timeout: Duration) -> Result<Result<String, String>, UpdateError> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Jamais de question cachée (identifiant HTTPS) : échouer plutôt que d'attendre.
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    no_console(&mut cmd);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(UpdateError::Missing(program)),
        Err(e) => return Err(UpdateError::Failed(format!("cannot run {program}: {e}"))),
    };
    // Lecture dans des fils : un tube plein ne doit jamais bloquer gh.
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
            Err(e) => return Err(UpdateError::Failed(format!("{program}: {e}"))),
        }
    };
    let stdout = out.take().map(|h| h.join().unwrap_or_default()).unwrap_or_default();
    let stderr = err.take().map(|h| h.join().unwrap_or_default()).unwrap_or_default();
    Ok(if status.success() { Ok(stdout) } else { Err(stderr) })
}

/// Lance la CLI GitHub (Windows : releases).
pub fn gh(args: &[&str], timeout: Duration) -> Result<String, UpdateError> {
    run("gh", args, timeout)?.map_err(|stderr| classify_gh_error(&stderr))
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
    /// `CREATE_NO_WINDOW` : pas de fenêtre de console qui clignote (lanceur sans fenêtre).
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn no_console(_: &mut Command) {}

// ---- Windows : releases -----------------------------------------------------

/// Dernière release publiée.
pub fn latest_release() -> Result<Release, UpdateError> {
    let text = gh(&["release", "view", "--repo", REPO, "--json", "tagName,assets", "--jq", ".tagName, .assets[].name"], CHECK_TIMEOUT)?;
    parse_release(&text).ok_or_else(|| UpdateError::Failed("unexpected answer from gh release view".into()))
}

/// Compare la dernière release à la version de ce programme.
pub fn check_release(current: &str) -> Result<(Check, Release), UpdateError> {
    let release = latest_release()?;
    let latest = release.tag.trim_start_matches('v').to_string();
    let check = if is_newer(&latest, current) {
        Check::Available { current: current.to_string(), latest }
    } else {
        Check::UpToDate { current: current.to_string() }
    };
    Ok((check, release))
}

/// Télécharge l'installateur de `release` dans `dir`.
pub fn download_installer(release: &Release, dir: &Path) -> Result<PathBuf, UpdateError> {
    let name =
        release.installer.as_deref().ok_or_else(|| UpdateError::Failed(format!("release {} has no Windows installer", release.tag)))?;
    std::fs::create_dir_all(dir).map_err(|e| UpdateError::Failed(format!("cannot create {}: {e}", dir.display())))?;
    let dir_text = dir.to_string_lossy();
    gh(&["release", "download", &release.tag, "--repo", REPO, "--pattern", name, "--dir", &dir_text, "--clobber"], DOWNLOAD_TIMEOUT)?;
    let path = dir.join(name);
    if path.is_file() {
        Ok(path)
    } else {
        Err(UpdateError::Failed(format!("the download did not produce {}", path.display())))
    }
}

/// Lance l'installateur et rend la main tout de suite : l'appelant doit se terminer,
/// car l'installateur remplace aussi son propre exécutable.
pub fn launch_installer(installer: &Path, quiet: bool, start_service: bool) -> Result<(), UpdateError> {
    let mut cmd = Command::new(installer);
    cmd.args(installer_args(quiet, start_service)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd.spawn().map(|_| ()).map_err(|e| UpdateError::Failed(format!("cannot start the installer: {e}")))
}

/// Dossier de téléchargement : `%TEMP%\controller-desktop-switcher-update`.
pub fn download_dir() -> PathBuf {
    std::env::temp_dir().join("controller-desktop-switcher-update")
}

// ---- Linux : paquet construit depuis main -----------------------------------

/// Version du paquet installé (`pacman -Q`), si le paquet est installé.
pub fn installed_package() -> Result<String, UpdateError> {
    let out = Command::new("pacman")
        .args(["-Q", PACKAGE])
        .stderr(Stdio::null())
        .output()
        .map_err(|_| UpdateError::NotPackaged("pacman is not available: cds update only updates the Arch / Omarchy package.".into()))?;
    if !out.status.success() {
        return Err(UpdateError::NotPackaged(
            "the controller-desktop-switcher package is not installed: install it with ./install.sh first.".into(),
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.split_whitespace().nth(1).unwrap_or_default().to_string())
}

/// Dernier commit de `main` sur le dépôt d'origine de la copie `dir` (identifiants git de l'utilisateur).
pub fn latest_commit(dir: &Path) -> Result<String, UpdateError> {
    let dir_text = dir.to_string_lossy();
    let out = run("git", &["-C", &dir_text, "ls-remote", "--heads", "origin", BRANCH], CHECK_TIMEOUT)?
        .map_err(|stderr| classify_git_error(&stderr, dir))?;
    parse_ls_remote(&out, BRANCH)
        .ok_or_else(|| UpdateError::Failed(format!("branch {BRANCH} not found on the remote of {}", dir.display())))
}

/// Compare le paquet installé au dernier commit de `main` ; renvoie aussi la copie du dépôt à utiliser.
pub fn check_main() -> Result<(Check, PathBuf), UpdateError> {
    let pkgver = installed_package()?;
    let installed = commit_of_pkgver(&pkgver)
        .ok_or_else(|| UpdateError::NotPackaged(format!("cannot tell which commit package {pkgver} was built from.")))?;
    let dir = source_dir()?;
    let latest = latest_commit(&dir)?;
    let short = latest.chars().take(7).collect::<String>();
    let check = if same_commit(&installed, &latest) {
        Check::UpToDate { current: pkgver }
    } else {
        Check::Available { current: pkgver, latest: format!("{BRANCH} @ {short}") }
    };
    Ok((check, dir))
}

/// Fichier où `install.sh` note l'emplacement de sa copie du dépôt.
pub fn source_dir_record(home: &Path, xdg_state: Option<&Path>) -> PathBuf {
    xdg_state.map(Path::to_path_buf).unwrap_or_else(|| home.join(".local/state")).join(crate::APP_DIR).join("source-dir")
}

/// Une copie du dépôt utilisable par la mise à jour ?
pub fn is_source_dir(dir: &Path) -> bool {
    dir.join("install.sh").is_file() && dir.join(".git").exists()
}

/// Copie du dépôt d'où `install.sh` a été lancé la dernière fois (il note son emplacement).
pub fn source_dir() -> Result<PathBuf, UpdateError> {
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| UpdateError::Failed("HOME is not set".into()))?;
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from);
    let record = source_dir_record(&home, state.as_deref());
    let dir = std::fs::read_to_string(&record).map(|t| PathBuf::from(t.trim())).ok();
    match dir {
        Some(dir) if is_source_dir(&dir) => Ok(dir),
        Some(dir) => Err(UpdateError::NotPackaged(format!(
            "your copy of the repository is no longer at {}: clone it again with git, then run ./install.sh from it once.",
            dir.display()
        ))),
        None => Err(UpdateError::NotPackaged(
            "cds does not know where your copy of the repository is yet: run ./install.sh from it once (it records its location).".into(),
        )),
    }
}

/// Lance `install.sh --update` dans le terminal (pacman demande le mot de passe une fois).
pub fn run_install_script(dir: &Path) -> Result<(), UpdateError> {
    let status = Command::new(dir.join("install.sh"))
        .arg("--update")
        .current_dir(dir)
        .status()
        .map_err(|e| UpdateError::Failed(format!("cannot run install.sh: {e}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(UpdateError::Failed(format!("install.sh failed ({status}); the installed version is unchanged.")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v0.10.2"), Some((0, 10, 2)));
        assert_eq!(parse_version("0.11.0-1"), Some((0, 11, 0)));
        assert_eq!(parse_version("main"), None);
        assert!(is_newer("v0.11.0", "0.10.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("v0.10.0", "0.10.0"));
        assert!(!is_newer("v0.9.0", "0.10.0"), "never downgrade");
        assert!(!is_newer("garbage", "0.10.0"));
    }

    #[test]
    fn release_answer() {
        let r = parse_release(
            "v0.11.0\ncontroller-desktop-switcher-0.11.0-windows-portable.zip\ncontroller-desktop-switcher-0.11.0-windows-setup.exe\n",
        )
        .unwrap();
        assert_eq!(r.tag, "v0.11.0");
        assert_eq!(r.installer.as_deref(), Some("controller-desktop-switcher-0.11.0-windows-setup.exe"));
        assert_eq!(parse_release("v0.11.0\n").unwrap().installer, None);
        assert_eq!(parse_release(""), None);
    }

    #[test]
    fn package_commit() {
        assert_eq!(commit_of_pkgver("0.10.0.r37.g16a6fb5-1").as_deref(), Some("16a6fb5"));
        assert_eq!(commit_of_pkgver("0.10.0-1"), None);
        assert!(same_commit("16a6fb5", "16a6fb5c0ffee"));
        assert!(!same_commit("16a6fb5", "ac28162aa"));
        assert!(!same_commit("", "ac28162"));
    }

    #[test]
    fn gh_errors_explain_the_fix() {
        assert_eq!(classify_gh_error("To get started with GitHub CLI, please run:  gh auth login"), UpdateError::NotSignedIn);
        assert_eq!(classify_gh_error("release not found"), UpdateError::NoRelease);
        assert!(classify_gh_error("\nHTTP 502\n").to_string().contains("HTTP 502"));
        assert!(UpdateError::Missing("gh").to_string().contains("gh auth login"));
        assert!(UpdateError::Missing("git").to_string().contains("pacman -S git"));
    }

    #[test]
    fn git_answers_and_errors() {
        let out = "16a6fb5c0ffee16a6fb5c0ffee16a6fb5c0ffee1\trefs/heads/main\n";
        assert_eq!(parse_ls_remote(out, "main").as_deref(), Some("16a6fb5c0ffee16a6fb5c0ffee16a6fb5c0ffee1"));
        assert_eq!(parse_ls_remote("abcdef1234\trefs/heads/main-old\n", "main"), None, "exact branch only");
        assert_eq!(parse_ls_remote("", "main"), None);
        let dir = Path::new("/home/a/cds");
        let e = classify_git_error("git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository.", dir);
        let text = e.to_string();
        assert!(text.contains("credentials") && text.contains("git -C /home/a/cds fetch"), "{text}");
        assert!(classify_git_error("fatal: unable to access: Could not resolve host", dir).to_string().starts_with("git: fatal"));
    }

    #[test]
    fn installer_is_silent_and_keeps_tasks() {
        assert_eq!(installer_args(true, false), ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
        assert_eq!(installer_args(false, false)[0], "/SILENT");
        assert_eq!(installer_args(true, true).last(), Some(&"/MERGETASKS=startservice"));
    }

    #[test]
    fn source_record_location() {
        let p = source_dir_record(Path::new("/home/a"), None);
        assert_eq!(p, Path::new("/home/a/.local/state/controller-desktop-switcher/source-dir"));
        let p = source_dir_record(Path::new("/home/a"), Some(Path::new("/x")));
        assert_eq!(p, Path::new("/x/controller-desktop-switcher/source-dir"));
    }
}
