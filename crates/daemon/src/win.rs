//! Service Windows : lecture XInput passive, journal dans un fichier, contrôle
//! (démarrer, arrêter, démarrage avec Windows) et rapport `check`.
//!
//! Pas de bureaux virtuels sous Windows : seulement « afficher une application »
//! et « retour au jeu ».

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use config::{Action, Config, Mode};
use gestures::Output;
use input::xinput::{self, PadState};
use wm::Desktop;

use crate::outputs::render;
use crate::queue::{ActionQueue, LogFn, WinExecutor};
use crate::xslots::{Dedup, XSlot};
use crate::Loaded;

/// Intervalle de lecture des manettes branchées (125 fois par seconde).
const POLL: Duration = Duration::from_millis(8);
/// Les emplacements vides ne sont interrogés qu'une fois par seconde (lecture lente quand rien n'est branché).
const EMPTY_SLOT_EVERY_MS: u64 = 1000;

pub fn log_file() -> Option<PathBuf> {
    platform::log_path(std::env::var_os("LOCALAPPDATA").map(PathBuf::from).as_deref())
}

fn open_log() -> Option<File> {
    let path = log_file()?;
    fs::create_dir_all(path.parent()?).ok()?;
    if fs::metadata(&path).is_ok_and(|m| platform::needs_rotation(m.len())) {
        let _ = fs::rename(&path, path.with_extension("log.old"));
    }
    OpenOptions::new().create(true).append(true).open(&path).ok() // no_grab: allowed (log file, not a device)
}

/// Journal : fichier (lu par `cds`) et, au premier plan, la console.
pub fn make_log(console: bool) -> LogFn {
    let file = Mutex::new(open_log());
    let t0 = Instant::now();
    Arc::new(move |line: &str| {
        let text = format!("[{:>8.1} s] {line}", t0.elapsed().as_secs_f64());
        if console {
            println!("{text}");
        }
        if let Ok(mut guard) = file.lock() {
            if let Some(f) = guard.as_mut() {
                let _ = writeln!(f, "{text}");
            }
        }
    })
}

fn is_workspace(action: &Action) -> bool {
    !matches!(action, Action::FocusApp(_) | Action::BackToGame)
}

fn slot_name(index: u32) -> String {
    let kind = xinput::subtype(index).map(xinput::subtype_name).unwrap_or("controller");
    format!("XInput #{} ({kind})", index + 1)
}

pub fn run(loaded: Loaded, background: bool) -> Result<(), String> {
    let instance = platform::Instance::acquire()?;
    let cfg = loaded.config;
    let log = make_log(!background);
    log(&format!("cds-daemon {} — configuration: {}", env!("CARGO_PKG_VERSION"), loaded.source));
    if let Some(note) = &loaded.note {
        log(&format!("note: {note}"));
    }
    match cfg.mode {
        Mode::Active => log("Shortcuts are active (Windows: show an app, back to the game)."),
        Mode::DryRun => log("DRY RUN: gestures are recognised and logged, nothing is executed."),
    }
    for (i, s) in cfg.shortcuts.iter().enumerate() {
        let off = if !cfg.is_active(s) {
            "  (disabled)"
        } else if is_workspace(&s.action) {
            "  (not available on Windows: no virtual desktops)"
        } else {
            ""
        };
        log(&format!("shortcut #{}: {} → {}{off}", i + 1, s.gesture.describe(), cfg.describe_action(&s.action)));
    }
    log(&format!(
        "emergency: hold {} + {} for {} s to turn shortcuts off / on",
        cfg.emergency.0.name(),
        cfg.emergency.1.name(),
        cfg.engine.emergency_hold_ms / 1000
    ));

    let (queue, _worker) = ActionQueue::start(cfg.mode, Box::new(WinExecutor::new(cfg.apps.clone())), Arc::clone(&log));
    let t0 = Instant::now();
    let now_ms = || t0.elapsed().as_millis() as u64;
    let mut slots: Vec<Option<XSlot>> = (0..xinput::SLOTS).map(|_| None).collect();
    let mut next_empty_check = 0u64;
    let mut dedup = Dedup::default();
    let mut waiting_announced = false;

    loop {
        if instance.stop_requested() {
            log("Stop requested: cds-daemon is shutting down.");
            break;
        }
        let now = now_ms();
        let check_empty = now >= next_empty_check;
        let mut outputs: Vec<(u32, Output)> = Vec::new();
        for i in 0..xinput::SLOTS {
            let slot = &mut slots[i as usize];
            if slot.is_none() && !check_empty {
                continue;
            }
            match (xinput::read(i), slot.as_mut()) {
                (Some(state), Some(s)) => outputs.extend(s.feed(state, now).into_iter().map(|o| (i, o))),
                (Some(state), None) => {
                    let (s, notes) = XSlot::new(i, state, &cfg);
                    log(&format!("[+] controller connected (read-only): {}", slot_name(i)));
                    for n in notes {
                        log(&format!("    {n}"));
                    }
                    *slot = Some(s);
                }
                (None, Some(_)) => {
                    if let Some(mut s) = slot.take() {
                        outputs.extend(s.disconnect(now).into_iter().map(|o| (i, o)));
                    }
                    log(&format!("[-] controller lost (unplugged): XInput #{} — gestures in progress cancelled", i + 1));
                }
                (None, None) => {}
            }
        }
        if check_empty {
            next_empty_check = now + EMPTY_SLOT_EVERY_MS;
        }
        for s in slots.iter_mut().flatten() {
            let index = s.index;
            outputs.extend(s.tick(now).into_iter().map(|o| (index, o)));
        }
        for (index, out) in outputs {
            if let Output::Gesture { binding, .. } = out {
                if !dedup.accept(binding.0, index, now) {
                    let s = cfg.shortcuts[binding.0 as usize];
                    log(&format!(
                        "[IGNORED] {} (XInput #{}): same press already seen on another slot (Steam Input virtual copy?)",
                        s.gesture.describe(),
                        index + 1
                    ));
                    continue;
                }
            }
            render(out, &cfg, &format!("XInput #{}", index + 1), &queue, &log);
        }
        let connected = slots.iter().any(Option::is_some);
        if !connected && !waiting_announced {
            log("No controller found. Waiting: plug one in (Xbox and XInput-compatible controllers).");
            waiting_announced = true;
        } else if connected {
            waiting_announced = false;
        }
        sleep(POLL);
    }
    Ok(())
}

/// `cds-daemon check` sous Windows : rien n'est exécuté.
pub fn check_report(cfg: &Config, source: &str) -> String {
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&s);
        out.push('\n');
    };
    line(format!("Configuration : {source}"));
    line("System        : Windows — app focus only (no virtual desktops)".into());
    line(format!(
        "Service       : {}{}",
        if platform::is_running() { "running" } else { "stopped" },
        if platform::autostart_enabled() { ", starts with Windows" } else { "" }
    ));
    if let Some(p) = log_file() {
        line(format!("Log file      : {}", p.display()));
    }
    line("Controllers (XInput):".into());
    let mut any = false;
    for i in 0..xinput::SLOTS {
        if let Some(state) = xinput::read(i) {
            any = true;
            let held = if state == PadState::default() { "" } else { " — a button is held right now" };
            line(format!("  {}{held}", slot_name(i)));
        }
    }
    if !any {
        line("  none: plug in an Xbox or XInput-compatible controller".into());
    }
    line("Shortcuts:".into());
    if cfg.shortcuts.is_empty() {
        line("  (none)".into());
    }
    let (keys, abs) = (xinput::keys(), xinput::axes());
    for (i, sc) in cfg.shortcuts.iter().enumerate() {
        let note = if !cfg.is_active(sc) {
            "  (disabled)"
        } else if is_workspace(&sc.action) {
            "  (NOT AVAILABLE on Windows: no virtual desktops)"
        } else if !sc.gesture.targets().iter().all(|t| t.available(&keys, &abs)) {
            "  (NOT AVAILABLE: Windows does not report this button through XInput)"
        } else {
            ""
        };
        line(format!("  {}. {} → {}{note}", i + 1, sc.gesture.describe(), cfg.describe_action(&sc.action)));
    }
    if !cfg.apps.is_empty() {
        line("Apps:".into());
        let windows = wm::WinDesktop.clients().unwrap_or_default();
        for app in &cfg.apps {
            let n = windows.iter().filter(|c| c.is_app(app)).count();
            let state = match (n, &app.launch) {
                (0, Some(cmd)) => format!("not open (will start \"{cmd}\")"),
                (0, None) => "not open (no launch command)".into(),
                (1, _) => "1 window open".into(),
                (n, _) => format!("{n} windows open"),
            };
            line(format!("  {} (\"{}\"): {state}", app.name, app.class));
        }
    }
    out
}

fn wait_until(want_running: bool) -> bool {
    for _ in 0..30 {
        if platform::is_running() == want_running {
            return true;
        }
        sleep(Duration::from_millis(100));
    }
    false
}

/// `cds-daemon start` : lance le service sans fenêtre et active le démarrage avec Windows.
pub fn start() -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    platform::set_autostart(Some(&platform::sibling_exe(&me, "cds-service")))?;
    if platform::is_running() {
        println!("cds-daemon is already running. It also starts with Windows.");
        return Ok(());
    }
    platform::spawn_background(&me)?;
    if wait_until(true) {
        println!("cds-daemon started. It will also start with Windows.");
        Ok(())
    } else {
        Err(format!("cds-daemon did not start; see the log: {}", log_file().map(|p| p.display().to_string()).unwrap_or_default()))
    }
}

/// `cds-daemon stop` : arrêt propre et plus de démarrage avec Windows.
pub fn stop() -> Result<(), String> {
    platform::set_autostart(None)?;
    if !platform::is_running() {
        println!("cds-daemon is not running. It will not start with Windows.");
        return Ok(());
    }
    platform::request_stop()?;
    if wait_until(false) {
        println!("cds-daemon stopped. It will not start with Windows any more.");
        Ok(())
    } else {
        Err("cds-daemon did not stop within 3 s".into())
    }
}

pub fn status() {
    println!("cds-daemon: {}", if platform::is_running() { "running" } else { "stopped" });
    println!("Starts with Windows: {}", if platform::autostart_enabled() { "yes" } else { "no" });
    if let Some(p) = log_file() {
        println!("Log file: {}", p.display());
    }
}
