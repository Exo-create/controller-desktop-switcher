//! File d'actions : le fil de lecture des manettes n'attend jamais Hyprland.
//!
//! Les actions passent par une file bornée vers un fil dédié. Si la file est
//! pleine, l'action est abandonnée et journalisée : la lecture continue.

use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

use config::{Action, Cycle, Mode};
use wm::{HyprlandClient, SessionEnv, WmError};

pub type LogFn = Arc<dyn Fn(&str) + Send + Sync>;

pub const QUEUE_CAPACITY: usize = 16;

/// Exécute une action ; renvoie un compte rendu lisible.
pub trait Executor {
    fn run(&mut self, action: &Action) -> Result<String, String>;
}

/// Exécuteur réel : Hyprland, retrouvé à la demande (il peut démarrer après le service).
pub struct HyprExecutor {
    env: SessionEnv,
    cycle: Cycle,
    client: Option<HyprlandClient>,
}

impl HyprExecutor {
    pub fn new(env: SessionEnv, cycle: Cycle) -> Self {
        Self { env, cycle, client: None }
    }
}

impl Executor for HyprExecutor {
    fn run(&mut self, action: &Action) -> Result<String, String> {
        if self.client.is_none() {
            self.client = Some(HyprlandClient::discover(&self.env).map_err(|e| e.to_string())?.with_cycle(self.cycle));
        }
        let client = self.client.as_ref().expect("client was just set");
        let before = client.active_workspace().ok().map(|w| w.id);
        let start = Instant::now();
        match client.execute(action) {
            Ok(syntax) => {
                let after = client.active_workspace().ok().map(|w| w.id);
                let show = |w: Option<i64>| w.map(|i| i.to_string()).unwrap_or_else(|| "?".into());
                Ok(format!(
                    "workspace {} → {} ({} ms, {} syntax)",
                    show(before),
                    show(after),
                    start.elapsed().as_millis(),
                    syntax.name()
                ))
            }
            Err(e) => {
                if matches!(e, WmError::NotFound(_)) {
                    self.client = None;
                }
                Err(e.to_string())
            }
        }
    }
}

/// Demande d'action, avec son origine pour le journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub action: Action,
    pub origin: String,
}

pub struct ActionQueue {
    tx: SyncSender<Request>,
    log: LogFn,
}

fn worker(rx: Receiver<Request>, mode: Mode, mut executor: Box<dyn Executor + Send>, log: LogFn) {
    for req in rx {
        let what = format!("{} → {}", req.origin, req.action.describe());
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
    pub fn start(mode: Mode, executor: Box<dyn Executor + Send>, log: LogFn) -> (Self, JoinHandle<()>) {
        let (tx, rx) = sync_channel(QUEUE_CAPACITY);
        let worker_log = Arc::clone(&log);
        let handle = thread::Builder::new()
            .name("cds-actions".into())
            .spawn(move || worker(rx, mode, executor, worker_log))
            .expect("cannot start the action thread");
        (Self { tx, log }, handle)
    }

    /// Ne bloque jamais. Renvoie faux si l'action a été abandonnée.
    pub fn submit(&self, req: Request) -> bool {
        match self.tx.try_send(req) {
            Ok(()) => true,
            Err(TrySendError::Full(req)) => {
                (self.log)(&format!("[!]       action queue full: \"{}\" dropped", req.action.describe()));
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
        Request { action, origin: "double click BTN_THUMBR".into() }
    }

    #[test]
    fn dry_run_never_calls_the_executor() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let (log, lines) = collector();
        let (q, handle) = ActionQueue::start(Mode::DryRun, Box::new(Recorder { calls: Arc::clone(&calls), delay: Duration::ZERO }), log);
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
        let (q, handle) = ActionQueue::start(Mode::Active, Box::new(Recorder { calls: Arc::clone(&calls), delay: Duration::ZERO }), log);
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
        let (q, handle) = ActionQueue::start(Mode::Active, Box::new(slow), log);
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
        let (q, handle) = ActionQueue::start(Mode::Active, Box::new(Failing), log);
        q.submit(req(Action::LastWorkspace));
        q.submit(req(Action::LastWorkspace));
        drop(q);
        handle.join().unwrap();
        let lines = lines.lock().unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("[FAILED]") && lines[0].contains("not found"));
    }
}
