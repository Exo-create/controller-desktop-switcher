//! Service Windows : lecture XInput passive, journal dans un fichier, contrôle
//! (démarrer, arrêter, démarrage avec Windows) et rapport `check`.
//!
//! Pas de bureaux virtuels sous Windows : seulement « afficher une application »
//! et « retour au jeu ».

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use config::{Action, Config, Mode, WindowsInput};
use gestures::Output;
use input::source::{self, PadSource};
use input::xinput::{self, PadState};
use wm::Desktop;

use crate::pipeline::{log_shortcuts, render};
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

/// Journal : fichier (lu par `cds`) et, au premier plan, la console.
pub fn make_log(console: bool) -> LogFn {
    let file = Mutex::new(log_file().map(|p| platform::FileLog::open(&p)));
    let t0 = Instant::now();
    Arc::new(move |line: &str| {
        let text = format!("[{:>8.1} s] {line}", t0.elapsed().as_secs_f64());
        if console {
            println!("{text}");
        }
        if let Ok(mut guard) = file.lock() {
            if let Some(f) = guard.as_mut() {
                f.line(&text);
            }
        }
    })
}

fn is_workspace(action: &Action) -> bool {
    !matches!(action, Action::FocusApp(_) | Action::BackToGame)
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
    log_shortcuts(&cfg, &log, false);
    let raw_input = cfg.windows_input == WindowsInput::RawInput;
    let pads: Box<dyn PadSource> = source::open(raw_input)?;
    log(&format!("Controllers are read with {} (read-only).", source::source_name(raw_input)));

    let (queue, _worker) =
        ActionQueue::start(cfg.mode, Box::new(WinExecutor::new(cfg.apps.clone(), cfg.windows_focus_assist)), Arc::clone(&log))?;
    let t0 = Instant::now();
    let now_ms = || t0.elapsed().as_millis() as u64;
    let count = pads.slots();
    let mut slots: Vec<Option<XSlot>> = (0..count).map(|_| None).collect();
    let mut names: Vec<String> = (0..count).map(|i| pads.name(i)).collect();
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
        for i in 0..count {
            let slot = &mut slots[i as usize];
            if slot.is_none() && !check_empty {
                continue;
            }
            match (pads.read(i), slot.as_mut()) {
                (Some(state), Some(s)) => outputs.extend(s.feed(state, now).into_iter().map(|o| (i, o))),
                (Some(state), None) => {
                    let (s, notes) = XSlot::new(i, state, &cfg);
                    names[i as usize] = pads.name(i);
                    log(&format!("[+] controller connected (read-only): {}", names[i as usize]));
                    for n in notes {
                        log(&format!("    {n}"));
                    }
                    *slot = Some(s);
                }
                (None, Some(_)) => {
                    if let Some(mut s) = slot.take() {
                        outputs.extend(s.disconnect(now).into_iter().map(|o| (i, o)));
                    }
                    log(&format!("[-] controller lost (unplugged): {} — gestures in progress cancelled", names[i as usize]));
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
                        "[IGNORED] {} ({}): same press already seen on another slot (Steam Input virtual copy?)",
                        s.gesture.describe(),
                        names[index as usize]
                    ));
                    continue;
                }
            }
            render(out, &cfg, &names[index as usize], &queue, &log);
        }
        let connected = slots.iter().any(Option::is_some);
        if !connected && !waiting_announced {
            let which = if raw_input { "HID controllers, Raw Input" } else { "Xbox and XInput-compatible controllers" };
            log(&format!("No controller found. Waiting: plug one in ({which}; with Raw Input, press a button)."));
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
    let raw_input = cfg.windows_input == WindowsInput::RawInput;
    line(format!("Controllers ({}):", source::source_name(raw_input)));
    let mut any = false;
    if raw_input {
        for d in input::rawinput::list_devices() {
            any = true;
            line(format!("  {}", d.name()));
        }
    } else {
        let pads = source::XInputSource;
        for i in 0..pads.slots() {
            if let Some(state) = pads.read(i) {
                any = true;
                let held = if state == PadState::default() { "" } else { " — a button is held right now" };
                line(format!("  {}{held}", pads.name(i)));
            }
        }
    }
    if !any {
        let hint = if raw_input { "plug in a controller (HID)" } else { "plug in an Xbox or XInput-compatible controller" };
        line(format!("  none: {hint}"));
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
        } else if !sc.gesture.available(&keys, &abs) {
            "  (NOT AVAILABLE: Windows does not report this button to programs (XInput / Raw Input))"
        } else {
            ""
        };
        line(format!("  {}. {} → {}{note}", i + 1, sc.gesture.describe(), cfg.describe_action(&sc.action)));
    }
    if !cfg.apps.is_empty() {
        line("Apps:".into());
        let windows = wm::WinDesktop::default().clients().unwrap_or_default();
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

/// `cds-daemon start` : lance le service sans fenêtre et active le démarrage avec Windows.
pub fn start() -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let already = platform::is_running();
    platform::start_service(&me)?;
    if already {
        println!("cds-daemon is already running. It also starts with Windows.");
        Ok(())
    } else if platform::wait_running(true) {
        println!("cds-daemon started. It will also start with Windows.");
        Ok(())
    } else {
        Err(format!("cds-daemon did not start; see the log: {}", log_file().map(|p| p.display().to_string()).unwrap_or_default()))
    }
}

/// `cds-daemon stop` : arrêt propre et plus de démarrage avec Windows.
pub fn stop() -> Result<(), String> {
    let was_running = platform::is_running();
    platform::stop_service()?;
    if !was_running {
        println!("cds-daemon is not running. It will not start with Windows.");
        Ok(())
    } else if platform::wait_running(false) {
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
