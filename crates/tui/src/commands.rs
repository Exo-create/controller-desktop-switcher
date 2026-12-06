//! Exécution des commandes de cds : une seule implémentation pour la ligne de commande
//! (`cds status`), la console intégrée (`status`) et les boutons de l'interface.
//!
//! Règles :
//! - une commande n'écrit que des [`Line`] vers un [`Out`] : jamais `println!` ;
//! - une commande ne pose jamais de question : la confirmation (voir [`class`]) est faite
//!   avant par l'interface qui la lance (question dans le terminal, ou fenêtre de cds) ;
//! - les programmes lancés (`cds-daemon`, `cds-probe`, `journalctl`) sont toujours les
//!   mêmes, avec des arguments séparés : aucun shell, aucune commande du système au choix
//!   de l'utilisateur ;
//! - une commande longue regarde [`Ctx::cancel`] et s'arrête proprement quand on le demande.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use config::Config;
use platform::update::{self, Channel, Check};

use crate::app::{Service, ServiceState};
use crate::cli::{ChannelChoice, Cmd, ConfigCmd, VERSION};
use crate::output::{strip_ansi, Line, Out, Tone};
use crate::system;

/// Ce dont une commande a besoin pour s'exécuter (remplacé par des faux dans les tests).
pub struct Ctx {
    pub config_path: PathBuf,
    pub service: Box<dyn Service>,
    /// Demande d'arrêt (Échap dans la console) : vérifiée par les commandes longues.
    pub cancel: Arc<AtomicBool>,
}

impl Ctx {
    /// Le vrai fichier de réglages et le vrai service.
    pub fn real() -> Result<Ctx, String> {
        Ok(Ctx { config_path: config_path()?, service: Box::new(system::PlatformService::default()), cancel: Arc::default() })
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Nature d'une commande : décide de la confirmation et d'où elle peut s'exécuter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Consultation : ne change rien.
    Read,
    /// Change un réglage.
    Config,
    /// Agit sur le service ou sur le bureau (démarrer, lancer une action).
    Act,
    /// Difficile à annuler : demande confirmation (sauf `--yes`).
    Destructive,
    /// A besoin du vrai terminal (mot de passe, programme interactif) ou n'a de sens que là.
    Terminal,
}

/// Seul endroit qui dit ce qu'est chaque commande.
pub fn class(cmd: &Cmd) -> Class {
    match cmd {
        Cmd::Ui | Cmd::Completions { .. } => Class::Terminal,
        Cmd::Update { check: true, .. } => Class::Read,
        Cmd::Update { .. } => Class::Terminal,
        Cmd::Status | Cmd::Check | Cmd::Logs { .. } | Cmd::Report { .. } => Class::Read,
        Cmd::Start | Cmd::Stop | Cmd::Restart | Cmd::Action { .. } => Class::Act,
        Cmd::Config { command } => match command {
            ConfigCmd::Path | ConfigCmd::Show => Class::Read,
            ConfigCmd::Updates { mode: None } | ConfigCmd::Channel { channel: None } => Class::Read,
            ConfigCmd::Updates { .. } | ConfigCmd::Channel { .. } => Class::Config,
            ConfigCmd::Reset { .. } => Class::Destructive,
        },
    }
}

/// Faut-il demander confirmation avant d'exécuter ?
pub fn needs_confirmation(cmd: &Cmd) -> bool {
    class(cmd) == Class::Destructive && !matches!(cmd, Cmd::Config { command: ConfigCmd::Reset { yes: true } })
}

/// Commandes absentes de la console intégrée : elles n'ont de sens que dans un terminal.
pub fn console_hidden(name: &str) -> bool {
    matches!(name, "ui" | "completions")
}

/// Une commande en cours peut-elle être arrêtée sans risque (Échap) ? Oui si elle ne fait
/// que lire : arrêter un démarrage ou une écriture à moitié n'est jamais proposé.
pub fn cancellable(cmd: &Cmd) -> bool {
    class(cmd) == Class::Read
}

// ---- textes partagés ------------------------------------------------------

/// Canal du réglage → canal de la mise à jour.
pub fn channel_of(c: config::UpdateChannel) -> Channel {
    match c {
        config::UpdateChannel::Stable => Channel::Stable,
        config::UpdateChannel::Dev => Channel::Dev,
    }
}

/// Canal des mises à jour en clair.
pub fn channel_text(c: config::UpdateChannel) -> &'static str {
    match c {
        config::UpdateChannel::Stable => t!("cli-channel-stable"),
        config::UpdateChannel::Dev => t!("cli-channel-dev"),
    }
}

/// Choix des mises à jour en clair (le texte de la crate config reste pour les journaux).
pub fn update_mode_text(mode: config::UpdateMode) -> &'static str {
    match mode {
        config::UpdateMode::Off => t!("cli-updates-off"),
        config::UpdateMode::Ask => t!("cli-updates-ask"),
        config::UpdateMode::Auto if cfg!(windows) => t!("cli-updates-auto-windows"),
        config::UpdateMode::Auto => t!("cli-updates-auto-linux"),
    }
}

pub fn config_path() -> Result<PathBuf, String> {
    config::platform_path().ok_or_else(|| t!("error-no-config-folder").into())
}

fn load_config(ctx: &Ctx) -> Result<Config, String> {
    config::load(&ctx.config_path).map(|l| l.config).map_err(|e| t!("cli-config-error", error = e))
}

/// État du service : morceaux de ligne (symbole, texte, conseil).
fn state_spans(line: Line, state: &ServiceState) -> Line {
    match state {
        ServiceState::Running => line.push(Tone::Ok, format!("● {}", t!("service-running"))),
        ServiceState::Starting => line.push(Tone::Warn, format!("◐ {}", t!("service-starting"))),
        ServiceState::Stopped => line.push(Tone::Warn, format!("○ {}", t!("service-stopped"))).push(Tone::Dim, "  (cds start)"),
        ServiceState::Failed => line.push(Tone::Bad, format!("✗ {}", t!("cli-service-failed"))).push(Tone::Dim, "  (cds logs)"),
        ServiceState::NotInstalled => {
            line.push(Tone::Bad, format!("✗ {}", t!("cli-service-not-installed"))).push(Tone::Dim, format!("  ({})", t!("cli-see-install")))
        }
        ServiceState::Unknown(s) => line.push(Tone::Warn, format!("? {s}")),
    }
}

// ---- programmes lancés ----------------------------------------------------

/// Programme voisin de cds (`cds-daemon`, `cds-probe`).
fn sibling(name: &str) -> Result<PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(platform::sibling_exe(&me, name))
}

/// Code de sortie d'une commande arrêtée à la demande de l'utilisateur.
pub const STOPPED: i32 = 130;

/// Lance un programme, envoie ses lignes (sortie et erreurs) vers `out` au fur et à mesure,
/// et le termine si l'arrêt est demandé. Renvoie son code de sortie.
fn stream(mut command: Command, label: &str, ctx: &Ctx, out: &mut dyn Out) -> Result<i32, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| t!("cli-cannot-run", program = label, error = e.to_string()))?;
    let (tx, rx) = mpsc::channel::<(bool, String)>();
    // Deux lecteurs (sortie, erreurs) : la lecture bloque, l'attente ici reste interruptible.
    if let Some(stdout) = child.stdout.take() {
        let tx = tx.clone();
        std::thread::spawn(move || BufReader::new(stdout).lines().map_while(Result::ok).for_each(|l| drop(tx.send((false, l)))));
    }
    if let Some(stderr) = child.stderr.take() {
        let tx = tx.clone();
        std::thread::spawn(move || BufReader::new(stderr).lines().map_while(Result::ok).for_each(|l| drop(tx.send((true, l)))));
    }
    drop(tx);
    loop {
        if ctx.cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            out.line(Line::dim(t!("console-stopped")));
            return Ok(STOPPED);
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok((is_err, text)) => {
                let text = strip_ansi(&text);
                out.line(if is_err { Line::warn(text) } else { Line::plain(text) });
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    Ok(status.code().unwrap_or(1))
}

fn run_sibling(name: &str, args: &[String], ctx: &Ctx, out: &mut dyn Out) -> Result<i32, String> {
    let exe = sibling(name)?;
    let mut command = Command::new(&exe);
    command.args(args);
    stream(command, &exe.display().to_string(), ctx, out)
}

// ---- commandes ------------------------------------------------------------

/// Exécute une commande (sauf celles de [`Class::Terminal`]) ; renvoie son code de sortie.
/// Une commande à confirmer est considérée comme confirmée ici.
pub fn run(cmd: &Cmd, ctx: &Ctx, out: &mut dyn Out) -> Result<i32, String> {
    match cmd {
        Cmd::Ui | Cmd::Completions { .. } | Cmd::Update { check: false, .. } => Err(t!("console-terminal-only").into()),
        Cmd::Status => status(ctx, out),
        Cmd::Start => service_cmd("start", ctx, out),
        Cmd::Stop => service_cmd("stop", ctx, out),
        Cmd::Restart => service_cmd("restart", ctx, out),
        Cmd::Check => run_sibling("cds-daemon", &["check".into()], ctx, out),
        Cmd::Action { action, value } => {
            let mut args = vec!["action".to_string(), action.clone()];
            args.extend(value.clone());
            run_sibling("cds-daemon", &args, ctx, out)
        }
        Cmd::Logs { follow, lines } => logs(*follow, *lines, ctx, out),
        Cmd::Update { check: true, dev, .. } => {
            if update_check(*dev, ctx, out)?.is_some() {
                out.line(Line::plain(t!("cli-install-with")));
            }
            Ok(0)
        }
        Cmd::Config { command } => config_cmd(command, ctx, out),
        Cmd::Report { output } => {
            let mut args = vec!["report".to_string()];
            if let Some(o) = output {
                args.extend(["--output".to_string(), o.display().to_string()]);
            }
            run_sibling("cds-probe", &args, ctx, out)
        }
    }
}

fn status(ctx: &Ctx, out: &mut dyn Out) -> Result<i32, String> {
    out.line(Line::heading("Controller Desktop Switcher").push(Tone::Plain, " ").push(Tone::Dim, VERSION));
    out.line(state_spans(Line::row(t!("status-service")), &ctx.service.state()));
    out.line(Line::row(if cfg!(windows) { t!("status-system") } else { t!("cli-row-desktop") }).push(Tone::Plain, system::summary()));
    let (cfg, note) = match config::load(&ctx.config_path) {
        Ok(l) => (Some(l.config), l.note),
        Err(e) => (None, Some(e)),
    };
    if let Some(cfg) = &cfg {
        let pads = system::controller_rows(cfg);
        if pads.is_empty() {
            out.line(Line::row(t!("panel-controllers")).push(Tone::Warn, t!("cli-none-connected")));
        }
        for (i, p) in pads.iter().enumerate() {
            let label = if i == 0 { t!("panel-controllers") } else { "" };
            let tone = if p.used { Tone::Ok } else { Tone::Warn };
            out.line(
                Line::row(label).push(Tone::Plain, format!("{} ", p.name)).push(Tone::Dim, "(").push(tone, &p.note).push(Tone::Dim, ")"),
            );
        }
        let active = cfg.shortcuts.iter().filter(|s| cfg.is_active(s)).count();
        let off = cfg.shortcuts.len() - active;
        out.line(Line::row(t!("tab-shortcuts")).push(Tone::Plain, t!("cli-shortcuts-count", active = active, off = off)));
        let apps: Vec<&str> = cfg.apps.iter().map(|a| a.name.as_str()).collect();
        out.line(if apps.is_empty() {
            Line::row(t!("tab-apps")).push(Tone::Dim, t!("cli-no-apps"))
        } else {
            Line::row(t!("tab-apps")).push(Tone::Plain, apps.join(", "))
        });
        out.line(match cfg.updates {
            config::UpdateMode::Off => Line::row(t!("about-updates"))
                .push(Tone::Plain, update_mode_text(cfg.updates))
                .push(Tone::Dim, " (cds config updates ask | auto)"),
            m => Line::row(t!("about-updates")).push(Tone::Ok, update_mode_text(m)),
        });
        out.line(Line::row(t!("setting-update-channel")).push(Tone::Plain, channel_text(cfg.update_channel)));
    }
    let written = if ctx.config_path.exists() { String::new() } else { format!(" ({})", t!("cli-config-not-written")) };
    out.line(Line::row(t!("cli-row-config")).push(Tone::Plain, format!("{}{written}", ctx.config_path.display())));
    if let Some(n) = note {
        out.line(Line::row(t!("cli-row-note")).push(Tone::Warn, n));
    }
    Ok(0)
}

fn service_cmd(what: &str, ctx: &Ctx, out: &mut dyn Out) -> Result<i32, String> {
    let service = &ctx.service;
    if service.state() == ServiceState::NotInstalled {
        return Err(t!("cli-error-not-installed").into());
    }
    match what {
        "start" => service.start()?,
        "stop" => service.stop()?,
        _ => service.restart()?,
    }
    // Laisse au service le temps de changer d'état avant de l'afficher.
    let want_running = what != "stop";
    for _ in 0..20 {
        if (service.state() == ServiceState::Running) == want_running {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    out.line(state_spans(Line::plain(format!("{} : ", t!("status-service"))), &service.state()));
    Ok(0)
}

fn logs(follow: bool, lines: usize, ctx: &Ctx, out: &mut dyn Out) -> Result<i32, String> {
    #[cfg(target_os = "linux")]
    {
        let mut command = Command::new("journalctl");
        command.args(["--user", "-u", "cds-daemon", "-n", &lines.to_string(), "--no-pager", "--output=short"]);
        if follow {
            command.arg("-f");
        }
        stream(command, "journalctl", ctx, out)
    }
    #[cfg(windows)]
    {
        let path = platform::log_path(std::env::var_os("LOCALAPPDATA").map(PathBuf::from).as_deref())
            .ok_or_else(|| t!("error-no-config-folder").to_string())?;
        tail(&path, lines, follow, ctx, out)
    }
}

/// Dernières lignes d'un fichier journal, puis les nouvelles si `follow` (jusqu'à l'arrêt).
#[cfg(any(windows, test))]
fn tail(path: &std::path::Path, lines: usize, follow: bool, ctx: &Ctx, out: &mut dyn Out) -> Result<i32, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).map_err(|e| t!("cli-no-log-yet", path = path.display().to_string(), error = e.to_string()))?;
    let mut text = String::new();
    file.read_to_string(&mut text).map_err(|e| e.to_string())?;
    let all: Vec<&str> = text.lines().collect();
    for l in &all[all.len().saturating_sub(lines)..] {
        out.line(Line::plain(*l));
    }
    if !follow {
        return Ok(0);
    }
    let mut pos = file.stream_position().map_err(|e| e.to_string())?;
    let mut partial = String::new();
    loop {
        for _ in 0..5 {
            if ctx.cancelled() {
                out.line(Line::dim(t!("console-stopped")));
                return Ok(STOPPED);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if len < pos {
            pos = 0; // journal mis de côté : nouveau fichier
            file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        }
        file.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        let mut new = String::new();
        file.read_to_string(&mut new).map_err(|e| e.to_string())?;
        pos += new.len() as u64;
        partial.push_str(&new);
        // Seulement les lignes complètes ; la fin reste pour le tour suivant.
        while let Some(i) = partial.find('\n') {
            let line: String = partial.drain(..=i).collect();
            out.line(Line::plain(line.trim_end()));
        }
    }
}

/// Nouvelle version à installer : où, et par quel canal.
pub struct Available {
    pub dir: PathBuf,
    pub channel: Channel,
}

/// Cherche une nouvelle version (canal du réglage, ou développement si `dev`) et l'annonce.
/// Partagée par `update --check`, `update` et la question posée à l'ouverture de cds.
pub fn update_check(dev: bool, ctx: &Ctx, out: &mut dyn Out) -> Result<Option<Available>, String> {
    let channel = if dev { Channel::Dev } else { load_config(ctx).map(|c| channel_of(c.update_channel)).unwrap_or(Channel::Stable) };
    out.line(Line::plain(if channel == Channel::Dev { t!("cli-looking-for-dev") } else { t!("cli-looking-for-update") }));
    let (check, dir) = update::check(false, channel).map_err(|e| e.to_string())?;
    match check {
        Check::UpToDate { current } => {
            out.line(Line::ok(t!("cli-up-to-date")).push(Tone::Plain, format!(" ({current}).")));
            Ok(None)
        }
        Check::NoRelease { current } => {
            out.line(Line::plain(t!("cli-no-release", current = current)));
            Ok(None)
        }
        Check::Available { current, latest } => {
            out.line(Line::warn(t!("cli-update-available")).push(Tone::Plain, format!(" {current} → ")).push(Tone::Heading, latest));
            Ok(Some(Available { dir, channel }))
        }
    }
}

fn config_cmd(cmd: &ConfigCmd, ctx: &Ctx, out: &mut dyn Out) -> Result<i32, String> {
    let path = &ctx.config_path;
    match cmd {
        ConfigCmd::Path => out.line(Line::plain(path.display().to_string())),
        ConfigCmd::Show => {
            let text = match std::fs::read_to_string(path) {
                Ok(text) => text,
                Err(_) => {
                    out.line(Line::dim(format!("# {}", t!("cli-config-defaults-used", path = path.display().to_string()))));
                    Config::platform_defaults().to_toml()
                }
            };
            for l in text.lines() {
                // Commentaires atténués : la configuration se lit mieux.
                out.line(if l.trim_start().starts_with('#') { Line::dim(l) } else { Line::plain(l) });
            }
        }
        ConfigCmd::Reset { .. } => {
            config::save(&Config::platform_defaults(), path)?;
            out.line(Line::ok(t!("cli-defaults-written")).push(Tone::Plain, format!(" {}", path.display())));
            if path.with_extension("toml.bak").exists() {
                out.line(Line::plain(t!("cli-previous-kept", path = path.with_extension("toml.bak").display().to_string())));
            }
            restart_if_running(ctx, out)?;
        }
        ConfigCmd::Updates { mode } => {
            let mut cfg = load_config(ctx)?;
            if let Some(choice) = mode {
                cfg.updates = choice.mode();
                config::save(&cfg, path)?;
            }
            let text = update_mode_text(cfg.updates);
            out.line(match cfg.updates {
                config::UpdateMode::Off => Line::plain(format!("{} : ", t!("about-updates")))
                    .push(Tone::Warn, text)
                    .push(Tone::Plain, " (cds config updates ask | auto)."),
                _ => Line::plain(format!("{} : ", t!("about-updates"))).push(Tone::Ok, text).push(Tone::Plain, "."),
            });
        }
        ConfigCmd::Channel { channel } => {
            let mut cfg = load_config(ctx)?;
            if let Some(choice) = channel {
                cfg.update_channel = match choice {
                    ChannelChoice::Stable => config::UpdateChannel::Stable,
                    ChannelChoice::Dev => config::UpdateChannel::Dev,
                };
                config::save(&cfg, path)?;
            }
            out.line(
                Line::plain(format!("{} : ", t!("setting-update-channel")))
                    .push(Tone::Ok, channel_text(cfg.update_channel))
                    .push(Tone::Plain, "."),
            );
        }
    }
    Ok(0)
}

fn restart_if_running(ctx: &Ctx, out: &mut dyn Out) -> Result<(), String> {
    if ctx.service.state() == ServiceState::Running {
        ctx.service.restart()?;
        out.line(Line::plain(t!("cli-restarted-new-config")));
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::cli::UpdateChoice;
    use crate::output::BufOut;
    use std::cell::RefCell;

    /// Service factice : retient les appels.
    #[derive(Default)]
    pub struct FakeService {
        pub running: RefCell<bool>,
        pub calls: RefCell<Vec<&'static str>>,
    }

    impl Service for FakeService {
        fn state(&self) -> ServiceState {
            if *self.running.borrow() {
                ServiceState::Running
            } else {
                ServiceState::Stopped
            }
        }
        fn start(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("start");
            *self.running.borrow_mut() = true;
            Ok(())
        }
        fn stop(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("stop");
            *self.running.borrow_mut() = false;
            Ok(())
        }
        fn restart(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("restart");
            *self.running.borrow_mut() = true;
            Ok(())
        }
    }

    /// Contexte de test : un dossier temporaire à part, service factice arrêté.
    pub fn ctx(name: &str) -> Ctx {
        let dir = std::env::temp_dir().join(format!("cds-commands-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Ctx { config_path: dir.join("config.toml"), service: Box::<FakeService>::default(), cancel: Arc::default() }
    }

    fn run_text(cmd: Cmd, ctx: &Ctx) -> String {
        let mut out = BufOut::default();
        run(&cmd, ctx, &mut out).unwrap();
        out.text()
    }

    #[test]
    fn config_commands_read_and_write_the_file() {
        crate::i18n::set(crate::i18n::Lang::En);
        let c = ctx("config");
        assert_eq!(run_text(Cmd::Config { command: ConfigCmd::Path }, &c).trim(), c.config_path.display().to_string());
        let shown = run_text(Cmd::Config { command: ConfigCmd::Show }, &c);
        assert!(shown.contains("defaults") && shown.contains("[gestures]"), "defaults shown when no file\n{shown}");
        let t = run_text(Cmd::Config { command: ConfigCmd::Updates { mode: Some(UpdateChoice::Auto) } }, &c);
        assert!(t.starts_with("Updates : automatic"), "{t}");
        run_text(Cmd::Config { command: ConfigCmd::Channel { channel: Some(ChannelChoice::Dev) } }, &c);
        let cfg = config::load(&c.config_path).unwrap().config;
        assert_eq!((cfg.updates, cfg.update_channel), (config::UpdateMode::Auto, config::UpdateChannel::Dev));
        let reset = run_text(Cmd::Config { command: ConfigCmd::Reset { yes: true } }, &c);
        assert!(reset.contains("Defaults written") && reset.contains(".bak"), "{reset}");
        assert_eq!(config::load(&c.config_path).unwrap().config, Config::platform_defaults());
    }

    #[test]
    fn reset_restarts_a_running_service() {
        let c = ctx("reset");
        let fake = FakeService::default();
        *fake.running.borrow_mut() = true;
        let c = Ctx { service: Box::new(fake), ..c };
        let t = run_text(Cmd::Config { command: ConfigCmd::Reset { yes: true } }, &c);
        assert!(t.contains("restarted"), "{t}");
    }

    #[test]
    fn classes_decide_confirmation_and_place() {
        let reset = |yes| Cmd::Config { command: ConfigCmd::Reset { yes } };
        assert_eq!(class(&reset(false)), Class::Destructive);
        assert!(needs_confirmation(&reset(false)) && !needs_confirmation(&reset(true)), "--yes answers in advance");
        assert_eq!(class(&Cmd::Update { check: true, yes: false, dev: false }), Class::Read);
        assert_eq!(class(&Cmd::Update { check: false, yes: false, dev: false }), Class::Terminal, "the install asks a password");
        assert_eq!(class(&Cmd::Config { command: ConfigCmd::Updates { mode: None } }), Class::Read);
        assert_eq!(class(&Cmd::Config { command: ConfigCmd::Updates { mode: Some(UpdateChoice::Off) } }), Class::Config);
        assert_eq!(class(&Cmd::Restart), Class::Act);
        assert!(cancellable(&Cmd::Logs { follow: true, lines: 10 }) && !cancellable(&Cmd::Start));
        assert!(console_hidden("completions") && console_hidden("ui") && !console_hidden("status"));
        let c = ctx("terminal");
        assert!(run(&Cmd::Update { check: false, yes: true, dev: false }, &c, &mut BufOut::default()).is_err());
    }

    #[test]
    fn status_and_service_commands() {
        crate::i18n::set(crate::i18n::Lang::En);
        let c = ctx("status");
        let t = run_text(Cmd::Status, &c);
        assert!(t.contains("Controller Desktop Switcher") && t.contains("Service") && t.contains("stopped"), "{t}");
        assert!(t.contains("not written yet"), "{t}");
        let t = run_text(Cmd::Start, &c);
        assert!(t.contains("running"), "{t}");
    }

    #[test]
    fn tail_follows_and_stops_on_request() {
        let c = ctx("tail");
        let log = c.config_path.with_file_name("cds-daemon.log");
        std::fs::write(&log, "one\ntwo\nthree\n").unwrap();
        let mut out = BufOut::default();
        assert_eq!(tail(&log, 2, false, &c, &mut out).unwrap(), 0);
        assert_eq!(out.text(), "two\nthree\n");
        // Suivi : une ligne ajoutée apparaît, puis l'arrêt demandé termine la commande.
        let cancel = c.cancel.clone();
        let path = log.clone();
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            std::fs::write(&path, "one\ntwo\nthree\nfour\n").unwrap();
            std::thread::sleep(Duration::from_millis(900));
            cancel.store(true, Ordering::Relaxed);
        });
        let mut out = BufOut::default();
        assert_eq!(tail(&log, 0, true, &c, &mut out).unwrap(), STOPPED);
        writer.join().unwrap();
        assert!(out.text().starts_with("four\n"), "{}", out.text());
    }

    #[test]
    #[cfg(unix)]
    fn child_output_streams_and_stops() {
        let c = ctx("stream");
        let mut out = BufOut::default();
        let mut sh = Command::new("sh");
        sh.args(["-c", "echo out; echo err >&2; exit 3"]);
        assert_eq!(stream(sh, "sh", &c, &mut out).unwrap(), 3);
        let text = out.text();
        assert!(text.contains("out\n") && text.contains("err\n"), "{text}");
        assert!(out.0.iter().any(|l| l.spans[0].0 == Tone::Warn), "errors are warnings");
        // Programme sans fin : l'arrêt demandé le termine.
        c.cancel.store(true, Ordering::Relaxed);
        let mut sleep = Command::new("sleep");
        sleep.arg("30");
        let started = std::time::Instant::now();
        assert_eq!(stream(sleep, "sleep", &c, &mut BufOut::default()).unwrap(), STOPPED);
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
