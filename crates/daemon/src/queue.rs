//! File d'actions : le fil de lecture des manettes n'attend jamais Hyprland.
//!
//! Les actions passent par une file bornée vers un fil dédié. Si la file est
//! pleine, l'action est abandonnée et journalisée : la lecture continue.

#[cfg(unix)]
use config::Cycle;
use config::{Action, AppSpec, Mode};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;
#[cfg(unix)]
use wm::{Focuser, HyprlandClient, SessionEnv, WmError};

pub type LogFn = Arc<dyn Fn(&str) + Send + Sync>;

pub const QUEUE_CAPACITY: usize = 16;

/// Exécute une action ; renvoie un compte rendu lisible.
pub trait Executor {
    fn run(&mut self, action: &Action) -> Result<String, String>;
}

/// Exécuteur réel : Hyprland, retrouvé à la demande (il peut démarrer après le service).
/// La fenêtre « jeu » mémorisée survit tant que Hyprland reste joignable.
#[cfg(unix)]
pub struct HyprExecutor {
    env: SessionEnv,
    cycle: Cycle,
    apps: Vec<AppSpec>,
    focuser: Option<Focuser<HyprlandClient>>,
}

#[cfg(unix)]
impl HyprExecutor {
    pub fn new(env: SessionEnv, cycle: Cycle, apps: Vec<AppSpec>) -> Self {
        Self { env, cycle, apps, focuser: None }
    }
}

#[cfg(unix)]
impl Executor for HyprExecutor {
    fn run(&mut self, action: &Action) -> Result<String, String> {
        let focuser = match self.focuser.take() {
            Some(f) => f,
            None => Focuser::new(HyprlandClient::discover(&self.env).map_err(|e| e.to_string())?.with_cycle(self.cycle), self.apps.clone()),
        };
        let start = Instant::now();
        let result = focuser.run(action);
        // Hyprland disparu, redémarré (ancien socket qui refuse la connexion) ou figé : on le
        // recherchera à la prochaine action au lieu de rester accroché à l'ancien socket.
        if !matches!(&result, Err(WmError::NotFound(_) | WmError::Io(_) | WmError::Timeout)) {
            self.focuser = Some(focuser);
        }
        result.map(|report| format!("{report} ({} ms)", start.elapsed().as_millis())).map_err(|e| e.to_string())
    }
}

/// Exécuteur réel sous Windows : fenêtres et premier plan (pas de bureaux virtuels).
#[cfg(windows)]
pub struct WinExecutor {
    focuser: wm::Focuser<wm::WinDesktop>,
}

#[cfg(windows)]
impl WinExecutor {
    pub fn new(apps: Vec<AppSpec>, focus_assist: bool) -> Self {
        Self { focuser: wm::Focuser::new(wm::WinDesktop { focus_assist }, apps) }
    }
}

#[cfg(windows)]
impl Executor for WinExecutor {
    fn run(&mut self, action: &Action) -> Result<String, String> {
        let start = Instant::now();
        self.focuser.run(action).map(|r| format!("{r} ({} ms)", start.elapsed().as_millis())).map_err(|e| e.to_string())
    }
}

/// Demande d'action, avec son origine pour le journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub action: Action,
    /// Description de l'action pour le journal (avec le nom réel de l'application).
    pub label: String,
    pub origin: String,
}

pub struct ActionQueue {
    tx: SyncSender<Request>,
    log: LogFn,
}

fn worker(rx: Receiver<Request>, mode: Mode, mut executor: Box<dyn Executor + Send>, log: LogFn) {
    for req in rx {
        let what = format!("{} → {}", req.origin, req.label);
        match mode {
            Mode::DryRun => log(&format!("[DRY-RUN] {what}: not executed")),
            Mode::Active => match executor.run(&req.action) {
                Ok(report) => log(&format!("[OK]      {what}: {report}")),
                Err(e) => log(&format!("[FAILED]  {what}: {e}")),
            },
        }
    }
}

impl ActionQueue {
    pub fn start(mode: Mode, executor: Box<dyn Executor + Send>, log: LogFn) -> Result<(Self, JoinHandle<()>), String> {
        let (tx, rx) = sync_channel(QUEUE_CAPACITY);
        let worker_log = Arc::clone(&log);
        let handle = thread::Builder::new()
            .name("cds-actions".into())
            .spawn(move || worker(rx, mode, executor, worker_log))
            .map_err(|e| format!("cannot start the action thread: {e}"))?;
        Ok((Self { tx, log }, handle))
    }

    /// Ne bloque jamais. Renvoie faux si l'action a été abandonnée.
    pub fn submit(&self, req: Request) -> bool {
        match self.tx.try_send(req) {
            Ok(()) => true,
            Err(TrySendError::Full(req)) => {
                (self.log)(&format!("[!]       action queue full: \"{}\" dropped", req.label));
                false
            }
            Err(TrySendError::Disconnected(_)) => {
                (self.log)("[!]       action thread stopped: action dropped");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Duration;

    struct Recorder {
        calls: Arc<Mutex<Vec<Action>>>,
        delay: Duration,
    }

    impl Executor for Recorder {
        fn run(&mut self, action: &Action) -> Result<String, String> {
            thread::sleep(self.delay);
            self.calls.lock().unwrap().push(*action);
            Ok("fait".into())
        }
    }

    fn collector() -> (LogFn, Arc<Mutex<Vec<String>>>) {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&lines);
        (Arc::new(move |l: &str| sink.lock().unwrap().push(l.to_string())), lines)
    }

    fn req(action: Action) -> Request {
        Request { action, label: action.describe(), origin: "double click BTN_THUMBR".into() }
    }

    #[test]
    fn dry_run_never_calls_the_executor() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let (log, lines) = collector();
        let (q, handle) =
            ActionQueue::start(Mode::DryRun, Box::new(Recorder { calls: Arc::clone(&calls), delay: Duration::ZERO }), log).unwrap();
        assert!(q.submit(req(Action::NextWorkspace)));
        drop(q);
        handle.join().unwrap();
        assert!(calls.lock().unwrap().is_empty());
        let lines = lines.lock().unwrap();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("[DRY-RUN]") && lines[0].contains("not executed"), "{}", lines[0]);
    }

    #[test]
    fn active_mode_executes_in_order() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let (log, lines) = collector();
        let (q, handle) =
            ActionQueue::start(Mode::Active, Box::new(Recorder { calls: Arc::clone(&calls), delay: Duration::ZERO }), log).unwrap();
        q.submit(req(Action::NextWorkspace));
        q.submit(req(Action::Workspace(3)));
        drop(q);
        handle.join().unwrap();
        assert_eq!(*calls.lock().unwrap(), vec![Action::NextWorkspace, Action::Workspace(3)]);
        assert!(lines.lock().unwrap().iter().all(|l| l.starts_with("[OK]")));
    }

    #[test]
    fn full_queue_drops_without_blocking() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let (log, lines) = collector();
        let slow = Recorder { calls: Arc::clone(&calls), delay: Duration::from_millis(100) };
        let (q, handle) = ActionQueue::start(Mode::Active, Box::new(slow), log).unwrap();
        let start = Instant::now();
        let accepted = (0..40).filter(|_| q.submit(req(Action::NextWorkspace))).count();
        assert!(start.elapsed() < Duration::from_millis(50), "submit must never wait: {:?}", start.elapsed());
        assert!(accepted <= QUEUE_CAPACITY + 1, "{accepted}");
        assert!(accepted < 40);
        assert!(lines.lock().unwrap().iter().any(|l| l.contains("action queue full")));
        drop(q);
        handle.join().unwrap();
        assert_eq!(calls.lock().unwrap().len(), accepted);
    }

    #[test]
    fn failures_are_logged_not_fatal() {
        struct Failing;
        impl Executor for Failing {
            fn run(&mut self, _: &Action) -> Result<String, String> {
                Err("Hyprland not found: test".into())
            }
        }
        let (log, lines) = collector();
        let (q, handle) = ActionQueue::start(Mode::Active, Box::new(Failing), log).unwrap();
        q.submit(req(Action::LastWorkspace));
        q.submit(req(Action::LastWorkspace));
        drop(q);
        handle.join().unwrap();
        let lines = lines.lock().unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("[FAILED]") && lines[0].contains("not found"));
    }
}
