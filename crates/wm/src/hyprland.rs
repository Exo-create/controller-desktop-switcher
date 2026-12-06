//! Client du socket de commandes de Hyprland.

use std::cell::Cell;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use config::{Action, Cycle};
use serde::Deserialize;

use crate::focus::{Client, Desktop};
use crate::{detect, Environment, SessionEnv, WmError};

/// Syntaxe des commandes `dispatch`.
///
/// Depuis Hyprland 0.55, avec une configuration en Lua, `dispatch` attend une
/// expression Lua (`hl.dsp.focus({ workspace = "e+1" })`) et refuse l'ancienne
/// forme (`workspace e+1`). Les versions précédentes, ou une configuration
/// classique, utilisent l'ancienne forme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    Legacy,
    Lua,
}

impl Syntax {
    fn other(self) -> Syntax {
        match self {
            Syntax::Legacy => Syntax::Lua,
            Syntax::Lua => Syntax::Legacy,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Syntax::Legacy => "classic",
            Syntax::Lua => "Lua (0.55+)",
        }
    }
}

fn workspace_selector(action: &Action, cycle: Cycle) -> Option<String> {
    let prefix = match cycle {
        Cycle::Monitor => "m",
        Cycle::All => "e",
    };
    Some(match action {
        Action::NextWorkspace => format!("{prefix}+1"),
        Action::PreviousWorkspace => format!("{prefix}-1"),
        Action::LastWorkspace => "previous".into(),
        Action::Workspace(n) => n.to_string(),
        Action::FocusApp(_) | Action::BackToGame | Action::OpenCds => return None,
    })
}

/// Chaîne Lua entre guillemets, échappée.
pub fn lua_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Requête complète envoyée au socket pour une action de bureau (`None` pour les actions d'application).
pub fn dispatch_command(action: &Action, syntax: Syntax, cycle: Cycle) -> Option<String> {
    let ws = workspace_selector(action, cycle)?;
    Some(match syntax {
        Syntax::Legacy => format!("dispatch workspace {ws}"),
        Syntax::Lua => format!("dispatch hl.dsp.focus({{ workspace = {} }})", lua_string(&ws)),
    })
}

/// Commande à envoyer, dans les deux syntaxes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub legacy: String,
    pub lua: String,
}

impl Command {
    pub fn focus_window(address: &str) -> Command {
        Command {
            legacy: format!("dispatch focuswindow address:{address}"),
            lua: format!("dispatch hl.dsp.focus({{ window = {} }})", lua_string(&format!("address:{address}"))),
        }
    }

    pub fn launch(cmd: &str) -> Command {
        Command { legacy: format!("dispatch exec {cmd}"), lua: format!("dispatch hl.dsp.exec_cmd({})", lua_string(cmd)) }
    }

    pub fn toggle_special(name: &str) -> Command {
        Command {
            legacy: format!("dispatch togglespecialworkspace {name}"),
            lua: format!("dispatch hl.dsp.workspace.toggle_special({})", lua_string(name)),
        }
    }

    fn get(&self, syntax: Syntax) -> &str {
        match syntax {
            Syntax::Legacy => &self.legacy,
            Syntax::Lua => &self.lua,
        }
    }
}

/// `v0.55.2` → (0, 55, 2). Les suffixes (`-dirty`, `-rc1`) sont ignorés.
pub fn parse_version(tag: &str) -> Option<(u32, u32, u32)> {
    let t = tag.trim().trim_start_matches('v');
    let mut parts = t.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty());
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next().and_then(|p| p.parse().ok()).unwrap_or(0)))
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Workspace {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub monitor: String,
    #[serde(default)]
    pub windows: i64,
    #[serde(default, rename = "hasfullscreen")]
    pub has_fullscreen: bool,
}

#[derive(Deserialize)]
struct VersionJson {
    #[serde(default)]
    tag: String,
    #[serde(default)]
    version: String,
}

/// Client Hyprland. Une connexion par requête, jamais conservée.
#[derive(Debug)]
pub struct HyprlandClient {
    socket: PathBuf,
    timeout: Duration,
    cycle: Cycle,
    /// Syntaxe qui a fonctionné en dernier (apprise à l'usage).
    syntax: Cell<Option<Syntax>>,
}

impl HyprlandClient {
    pub const TIMEOUT: Duration = Duration::from_millis(500);

    pub fn new(socket: PathBuf, timeout: Duration) -> Self {
        Self { socket, timeout, cycle: Cycle::default(), syntax: Cell::new(None) }
    }

    /// Parcours des bureaux pour « suivant / précédent ».
    pub fn with_cycle(mut self, cycle: Cycle) -> Self {
        self.cycle = cycle;
        self
    }

    pub fn discover(env: &SessionEnv) -> Result<Self, WmError> {
        match detect(env) {
            Environment::Hyprland { socket } => Ok(Self::new(socket, Self::TIMEOUT)),
            Environment::Unsupported { reason } => Err(WmError::NotFound(reason)),
        }
    }

    pub fn socket(&self) -> &Path {
        &self.socket
    }

    pub fn known_syntax(&self) -> Option<Syntax> {
        self.syntax.get()
    }

    /// Envoie une requête et renvoie la réponse. Délai maximal global : `timeout`.
    pub fn request(&self, req: &str) -> Result<String, WmError> {
        let start = Instant::now();
        let mut stream = UnixStream::connect(&self.socket).map_err(|e| match e.kind() {
            ErrorKind::NotFound => WmError::NotFound(format!("socket {} is missing", self.socket.display())),
            ErrorKind::ConnectionRefused => WmError::NotFound(format!("nothing listens on {} (session closed?)", self.socket.display())),
            _ => WmError::Io(e.to_string()),
        })?;
        let io = |e: std::io::Error| match e.kind() {
            ErrorKind::WouldBlock | ErrorKind::TimedOut => WmError::Timeout,
            _ => WmError::Io(e.to_string()),
        };
        stream.set_write_timeout(Some(self.timeout)).map_err(io)?;
        stream.write_all(req.as_bytes()).map_err(io)?;
        let mut out = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let left = self.timeout.checked_sub(start.elapsed()).filter(|d| !d.is_zero()).ok_or(WmError::Timeout)?;
            stream.set_read_timeout(Some(left)).map_err(io)?;
            match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(io(e)),
            }
        }
        // La connexion est fermée ici (fin de portée), jamais laissée ouverte.
        String::from_utf8(out).map_err(|e| WmError::Parse(e.to_string()))
    }

    pub(crate) fn json<T: for<'de> Deserialize<'de>>(&self, req: &str) -> Result<T, WmError> {
        let text = self.request(req)?;
        serde_json::from_str(&text).map_err(|e| WmError::Parse(format!("{e} (answer: {})", text.chars().take(120).collect::<String>())))
    }

    /// Version de Hyprland, par exemple « v0.55.2 ».
    pub fn version(&self) -> Result<String, WmError> {
        let v: VersionJson = self.json("j/version")?;
        Ok(if v.tag.is_empty() { v.version } else { v.tag })
    }

    pub fn active_workspace(&self) -> Result<Workspace, WmError> {
        self.json("j/activeworkspace")
    }

    pub fn workspaces(&self) -> Result<Vec<Workspace>, WmError> {
        let mut list: Vec<Workspace> = self.json("j/workspaces")?;
        list.sort_by_key(|w| w.id);
        Ok(list)
    }

    /// Fenêtres ouvertes.
    pub fn clients(&self) -> Result<Vec<Client>, WmError> {
        self.json("j/clients")
    }

    /// Fenêtre active, `None` si aucune (Hyprland répond `{}`).
    pub fn active_window(&self) -> Result<Option<Client>, WmError> {
        let c: Client = self.json("j/activewindow")?;
        Ok((!c.address.is_empty()).then_some(c))
    }

    /// Syntaxe à essayer d'abord : celle qui a déjà fonctionné, sinon d'après la version.
    fn preferred_syntax(&self) -> Syntax {
        if let Some(s) = self.syntax.get() {
            return s;
        }
        match self.version().ok().as_deref().and_then(parse_version) {
            Some((0, minor, _)) if minor < 55 => Syntax::Legacy,
            Some(_) => Syntax::Lua,
            None => Syntax::Legacy,
        }
    }

    /// Exécute une action de bureau. Si Hyprland refuse la syntaxe, l'autre est
    /// essayée une seule fois ; celle qui fonctionne est retenue.
    pub fn execute(&self, action: &Action) -> Result<Syntax, WmError> {
        let (Some(legacy), Some(lua)) =
            (dispatch_command(action, Syntax::Legacy, self.cycle), dispatch_command(action, Syntax::Lua, self.cycle))
        else {
            return Err(WmError::Parse("not a workspace action".into()));
        };
        self.send(&Command { legacy, lua })
    }

    /// Envoie une commande, syntaxe retenue d'abord, l'autre une seule fois si refusée.
    pub fn send(&self, command: &Command) -> Result<Syntax, WmError> {
        let first = self.preferred_syntax();
        let mut last_refusal = None;
        for syntax in [first, first.other()] {
            let req = command.get(syntax).to_string();
            let response = self.request(&req)?;
            if response.trim() == "ok" {
                self.syntax.set(Some(syntax));
                return Ok(syntax);
            }
            last_refusal = Some(WmError::Refused { request: req, response });
        }
        Err(last_refusal.unwrap_or_else(|| WmError::Parse("no syntax was tried".into())))
    }
}

impl Desktop for HyprlandClient {
    fn clients(&self) -> Result<Vec<crate::focus::Client>, WmError> {
        HyprlandClient::clients(self)
    }

    fn active_window(&self) -> Result<Option<crate::focus::Client>, WmError> {
        HyprlandClient::active_window(self)
    }

    /// Focus d'une fenêtre ; si elle est dans un espace spécial fermé, on l'ouvre puis on réessaie.
    fn focus(&self, target: &crate::focus::Client) -> Result<String, WmError> {
        self.send(&Command::focus_window(&target.address))?;
        if let Some(special) = target.special_workspace() {
            let now = HyprlandClient::active_window(self)?;
            if now.as_ref().map(|c| c.address.as_str()) != Some(target.address.as_str()) {
                self.send(&Command::toggle_special(special))?;
                self.send(&Command::focus_window(&target.address))?;
            }
        }
        Ok(String::new())
    }

    fn launch(&self, command: &str) -> Result<(), WmError> {
        self.send(&Command::launch(command)).map(|_| ())
    }

    fn workspace(&self, action: &Action) -> Result<String, WmError> {
        let before = self.active_workspace().ok().map(|w| w.id);
        self.execute(action)?;
        let after = self.active_workspace().ok().map(|w| w.id);
        let show = |w: Option<i64>| w.map(|i| i.to_string()).unwrap_or_else(|| "?".into());
        Ok(format!("workspace {} → {}", show(before), show(after)))
    }

    fn no_game_known(&self) -> Result<String, WmError> {
        self.execute(&Action::LastWorkspace)?;
        Ok("no game window known: previous workspace".into())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    /// Faux Hyprland : répond à chaque requête avec `reply(requête)`.
    pub(crate) struct FakeHyprland {
        socket: PathBuf,
        requests: Arc<Mutex<Vec<String>>>,
    }

    impl FakeHyprland {
        pub(crate) fn start(name: &str, reply: impl Fn(&str) -> Option<String> + Send + 'static) -> Self {
            let dir = std::env::temp_dir().join(format!("cds-fake-hypr-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let socket = dir.join(".socket.sock");
            let listener = UnixListener::bind(&socket).unwrap();
            let requests = Arc::new(Mutex::new(Vec::new()));
            let log = Arc::clone(&requests);
            thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut s) = stream else { break };
                    let mut buf = [0u8; 4096];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                    log.lock().unwrap().push(req.clone());
                    match reply(&req) {
                        Some(r) => {
                            let _ = s.write_all(r.as_bytes());
                        }
                        // Pas de réponse et connexion gardée ouverte : simule un Hyprland bloqué.
                        None => thread::sleep(Duration::from_secs(3)),
                    }
                }
            });
            Self { socket, requests }
        }

        pub(crate) fn client(&self) -> HyprlandClient {
            HyprlandClient::new(self.socket.clone(), HyprlandClient::TIMEOUT)
        }

        pub(crate) fn requests(&self) -> Vec<String> {
            self.requests.lock().unwrap().clone()
        }
    }

    pub(crate) fn version_json(tag: &str) -> String {
        format!("{{\"branch\":\"\",\"commit\":\"x\",\"tag\":\"{tag}\"}}")
    }

    #[test]
    fn commands_for_each_action() {
        use Cycle::{All, Monitor};
        assert_eq!(dispatch_command(&Action::NextWorkspace, Syntax::Legacy, Monitor).as_deref(), Some("dispatch workspace m+1"));
        assert_eq!(dispatch_command(&Action::PreviousWorkspace, Syntax::Legacy, Monitor).as_deref(), Some("dispatch workspace m-1"));
        assert_eq!(dispatch_command(&Action::NextWorkspace, Syntax::Legacy, All).as_deref(), Some("dispatch workspace e+1"));
        assert_eq!(dispatch_command(&Action::PreviousWorkspace, Syntax::Legacy, All).as_deref(), Some("dispatch workspace e-1"));
        assert_eq!(dispatch_command(&Action::LastWorkspace, Syntax::Legacy, Monitor).as_deref(), Some("dispatch workspace previous"));
        assert_eq!(dispatch_command(&Action::Workspace(4), Syntax::Legacy, Monitor).as_deref(), Some("dispatch workspace 4"));
        assert_eq!(
            dispatch_command(&Action::NextWorkspace, Syntax::Lua, Monitor).as_deref(),
            Some("dispatch hl.dsp.focus({ workspace = \"m+1\" })")
        );
        assert_eq!(
            dispatch_command(&Action::NextWorkspace, Syntax::Lua, All).as_deref(),
            Some("dispatch hl.dsp.focus({ workspace = \"e+1\" })")
        );
        assert_eq!(
            dispatch_command(&Action::Workspace(4), Syntax::Lua, All).as_deref(),
            Some("dispatch hl.dsp.focus({ workspace = \"4\" })")
        );
    }

    #[test]
    fn app_actions_are_not_workspace_commands() {
        assert_eq!(dispatch_command(&Action::FocusApp(0), Syntax::Lua, Cycle::Monitor), None);
        assert_eq!(dispatch_command(&Action::BackToGame, Syntax::Legacy, Cycle::Monitor), None);
    }

    #[test]
    fn window_and_launch_commands() {
        let c = Command::focus_window("0x55d1c0");
        assert_eq!(c.legacy, "dispatch focuswindow address:0x55d1c0");
        assert_eq!(c.lua, "dispatch hl.dsp.focus({ window = \"address:0x55d1c0\" })");
        let c = Command::launch("sh -c 'echo \"hi\"'");
        assert_eq!(c.legacy, "dispatch exec sh -c 'echo \"hi\"'");
        assert_eq!(c.lua, "dispatch hl.dsp.exec_cmd(\"sh -c 'echo \\\"hi\\\"'\")");
        assert_eq!(Command::toggle_special("magic").legacy, "dispatch togglespecialworkspace magic");
    }

    #[test]
    fn versions() {
        assert_eq!(parse_version("v0.55.2"), Some((0, 55, 2)));
        assert_eq!(parse_version("v0.54.0-dirty"), Some((0, 54, 0)));
        assert_eq!(parse_version("0.41"), Some((0, 41, 0)));
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("inconnue"), None);
    }

    #[test]
    fn request_roundtrip_and_queries() {
        let fake = FakeHyprland::start("queries", |req| {
            Some(match req {
                "j/version" => version_json("v0.54.1"),
                "j/activeworkspace" => "{\"id\":2,\"name\":\"2\",\"monitor\":\"DP-1\",\"windows\":3,\"hasfullscreen\":true}".into(),
                "j/workspaces" => "[{\"id\":3,\"name\":\"3\"},{\"id\":1,\"name\":\"1\"},{\"id\":-98,\"name\":\"special:magic\"}]".into(),
                _ => "?".into(),
            })
        });
        let c = fake.client();
        assert_eq!(c.version().unwrap(), "v0.54.1");
        let ws = c.active_workspace().unwrap();
        assert_eq!((ws.id, ws.windows, ws.has_fullscreen, ws.monitor.as_str()), (2, 3, true, "DP-1"));
        let ids: Vec<i64> = c.workspaces().unwrap().iter().map(|w| w.id).collect();
        assert_eq!(ids, vec![-98, 1, 3]);
    }

    #[test]
    fn legacy_version_uses_legacy_syntax() {
        let fake = FakeHyprland::start("legacy", |req| {
            Some(if req == "j/version" {
                version_json("v0.54.1")
            } else if req.starts_with("dispatch workspace") {
                "ok".into()
            } else {
                "Invalid dispatcher".into()
            })
        });
        let c = fake.client();
        assert_eq!(c.execute(&Action::NextWorkspace).unwrap(), Syntax::Legacy);
        assert_eq!(fake.requests(), vec!["j/version".to_string(), "dispatch workspace m+1".to_string()]);
    }

    #[test]
    fn lua_version_uses_lua_syntax_and_remembers_it() {
        let fake = FakeHyprland::start("lua", |req| {
            Some(if req == "j/version" {
                version_json("v0.55.2")
            } else if req.starts_with("dispatch hl.dsp.focus") {
                "ok".into()
            } else {
                "error: lua".into()
            })
        });
        let c = fake.client();
        assert_eq!(c.execute(&Action::Workspace(2)).unwrap(), Syntax::Lua);
        assert_eq!(c.execute(&Action::LastWorkspace).unwrap(), Syntax::Lua);
        let reqs = fake.requests();
        assert_eq!(reqs.iter().filter(|r| *r == "j/version").count(), 1, "version demandée une seule fois : {reqs:?}");
        assert_eq!(reqs.last().unwrap(), "dispatch hl.dsp.focus({ workspace = \"previous\" })");
    }

    #[test]
    fn falls_back_once_when_syntax_is_refused() {
        // Version récente mais configuration classique : la forme Lua est refusée.
        let fake = FakeHyprland::start("fallback", |req| {
            Some(if req == "j/version" {
                version_json("v0.56.0")
            } else if req.starts_with("dispatch workspace") {
                "ok".into()
            } else {
                "error: [string \"return hl.dispatch(...)\"]".into()
            })
        });
        let c = fake.client();
        assert_eq!(c.execute(&Action::NextWorkspace).unwrap(), Syntax::Legacy);
        assert_eq!(c.known_syntax(), Some(Syntax::Legacy));
        let dispatches: Vec<String> = fake.requests().into_iter().filter(|r| r.starts_with("dispatch")).collect();
        assert_eq!(dispatches.len(), 2, "un essai par syntaxe, pas plus : {dispatches:?}");
    }

    #[test]
    fn refused_by_both_syntaxes_reports_the_response() {
        let fake = FakeHyprland::start("refused", |req| {
            Some(if req == "j/version" { version_json("v0.54.0") } else { "workspace invalide".into() })
        });
        let err = fake.client().execute(&Action::Workspace(7)).unwrap_err();
        assert!(matches!(&err, WmError::Refused { response, .. } if response == "workspace invalide"), "{err:?}");
        assert!(err.to_string().contains("refused"));
    }

    #[test]
    fn slow_server_times_out() {
        let fake = FakeHyprland::start("slow", |_| None);
        let start = Instant::now();
        let err = fake.client().request("j/version").unwrap_err();
        let took = start.elapsed();
        assert_eq!(err, WmError::Timeout);
        assert!(took >= Duration::from_millis(450) && took < Duration::from_millis(1500), "{took:?}");
    }

    #[test]
    fn dead_socket_times_out_or_fails_fast() {
        let missing = HyprlandClient::new("/tmp/cds-inexistant/.socket.sock".into(), HyprlandClient::TIMEOUT);
        assert!(matches!(missing.request("j/version"), Err(WmError::NotFound(_))));

        // Fichier socket resté sur le disque après la fermeture de Hyprland.
        let dir = std::env::temp_dir().join(format!("cds-dead-hypr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".socket.sock");
        drop(UnixListener::bind(&path).unwrap());
        let start = Instant::now();
        let err = HyprlandClient::new(path, HyprlandClient::TIMEOUT).request("j/version").unwrap_err();
        assert!(matches!(&err, WmError::NotFound(m) if m.contains("nothing listens")), "{err:?}");
        assert!(start.elapsed() < Duration::from_millis(200));
    }
}
