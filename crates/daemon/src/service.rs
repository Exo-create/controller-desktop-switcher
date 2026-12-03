//! Boucle principale : lit les manettes, reconnaît les gestes, envoie les actions.
//!
//! Un seul fil lit toutes les manettes (`poll`), sans attente active : il dort
//! jusqu'au prochain événement, au prochain délai de geste ou à une
//! notification de branchement. Les actions partent vers un autre fil.

use std::collections::HashMap;
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::Arc;

use config::{Config, Mode};
use gestures::{Output, SuppressReason};
use input::linux::{enumerate, monotonic_ms, wait_readable, HotplugWatcher};
use wm::{detect, Environment, SessionEnv};

use crate::devices::{plan_rescan, short_name, Slot};
use crate::queue::{ActionQueue, HyprExecutor, LogFn, Request};
use crate::Loaded;

pub fn stdout_log() -> LogFn {
    let t0 = monotonic_ms();
    Arc::new(move |line: &str| {
        let t = monotonic_ms().saturating_sub(t0);
        println!("[{:>8.1} s] {line}", t as f64 / 1000.0);
    })
}

/// Verrou : une seule instance du service à la fois, sinon chaque action serait exécutée deux fois.
pub fn single_instance_lock() -> Result<File, String> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let path = dir.join("cds-daemon.lock");
    if !path.exists() {
        fs::write(&path, b"").map_err(|e| format!("cannot create the lock file {}: {e}", path.display()))?;
    }
    let file = File::open(&path).map_err(|e| format!("cannot open the lock file {}: {e}", path.display()))?;
    // SAFETY: flock sur un descripteur valide ; le verrou est libéré à la fermeture du fichier.
    let r = unsafe { libc::flock(std::os::fd::AsRawFd::as_raw_fd(&file), libc::LOCK_EX | libc::LOCK_NB) };
    if r != 0 {
        return Err("cds-daemon is already running (one instance at a time). Stop it with: systemctl --user stop cds-daemon".into());
    }
    Ok(file)
}

fn render(out: Output, cfg: &Config, device: &str, queue: &ActionQueue, log: &LogFn) {
    match out {
        Output::Gesture { binding, .. } => {
            let s = cfg.shortcuts[binding.0 as usize];
            queue.submit(Request { action: s.action, label: cfg.describe_action(&s.action), origin: format!("{} ({device})", s.gesture.describe()) });
        }
        Output::Suppressed { binding, reason, .. } => {
            let s = cfg.shortcuts[binding.0 as usize];
            let why = match reason {
                SuppressReason::Cooldown => "cooldown",
                SuppressReason::RateLimit => "too many actions in one minute (loop protection)",
                SuppressReason::Disabled => "shortcuts turned off with the emergency combo",
            };
            log(&format!("[IGNORED] {} ({device}): {why}", s.gesture.describe()));
        }
        Output::EmergencyToggled { enabled, .. } => log(&format!(
            "[EMERGENCY] shortcuts {} ({device})",
            if enabled { "back ON" } else { "OFF — hold the combo again to turn them back on" }
        )),
    }
}

const RESCAN_DELAYS_MS: [u64; 2] = [300, 1500];

pub fn run(loaded: Loaded) -> Result<(), String> {
    let _lock = single_instance_lock()?;
    let cfg = loaded.config;
    let log = stdout_log();
    log(&format!("cds-daemon {} — configuration: {}", env!("CARGO_PKG_VERSION"), loaded.source));
    if let Some(note) = &loaded.note {
        log(&format!("note: {note}"));
    }
    match cfg.mode {
        Mode::Active => log("Shortcuts are active."),
        Mode::DryRun => log("DRY RUN: gestures are recognised and logged, nothing is executed."),
    }
    let env = SessionEnv::from_process();
    match detect(&env) {
        Environment::Hyprland { socket } => log(&format!("Hyprland socket: {}", socket.display())),
        Environment::Unsupported { reason } => log(&format!("[!] {reason} Actions will fail until Hyprland is reachable.")),
    }
    log(&format!("next / previous workspace: {}", cfg.cycle.describe()));
    for (i, s) in cfg.shortcuts.iter().enumerate() {
        let off = if cfg.is_active(s) { "" } else { "  (disabled)" };
        log(&format!("shortcut #{}: {} → {}{off}", i + 1, s.gesture.describe(), cfg.describe_action(&s.action)));
    }
    log(&format!(
        "emergency: hold {} + {} for {} s to turn shortcuts off / on",
        cfg.emergency.0.name(),
        cfg.emergency.1.name(),
        cfg.engine.emergency_hold_ms / 1000
    ));

    let (queue, _worker) = ActionQueue::start(cfg.mode, Box::new(HyprExecutor::new(env, cfg.cycle, cfg.apps.clone())), Arc::clone(&log));
    let mut watcher = HotplugWatcher::new().map_err(|e| format!("cannot watch /dev/input: {e}"))?;
    let mut slots: Vec<Slot> = Vec::new();
    let mut rescans: Vec<u64> = vec![monotonic_ms()];
    let mut reported: HashMap<PathBuf, String> = HashMap::new();
    let mut waiting_announced = false;

    loop {
        let now = monotonic_ms();
        if rescans.iter().any(|&t| t <= now) {
            rescans.retain(|&t| t > now);
            let found = enumerate();
            let open: Vec<PathBuf> = slots.iter().map(|s| s.info.path.clone()).collect();
            let (to_open, skipped) = plan_rescan(&open, &found, &cfg);
            for (d, why) in skipped {
                if reported.get(&d.path) != Some(&why) {
                    log(&format!("controller ignored: {} — {why}", short_name(d)));
                    reported.insert(d.path.clone(), why);
                }
            }
            for d in to_open {
                match Slot::open(d, &cfg) {
                    Ok((slot, notes)) => {
                        log(&format!("[+] controller connected (read-only): {}", short_name(d)));
                        for n in notes {
                            log(&format!("    {n}"));
                        }
                        reported.remove(&d.path);
                        slots.push(slot);
                    }
                    Err(why) => {
                        if reported.get(&d.path) != Some(&why) {
                            log(&format!("controller not opened: {} — {why}", short_name(d)));
                            reported.insert(d.path.clone(), why);
                        }
                    }
                }
            }
            let waiting = slots.is_empty();
            if waiting && !waiting_announced {
                log("no controller yet: waiting for one to be plugged in...");
            }
            waiting_announced = waiting;
        }

        let deadline = slots.iter().filter_map(Slot::next_deadline).chain(rescans.iter().copied()).min();
        let timeout = match deadline {
            Some(d) => d.saturating_sub(monotonic_ms()).min(i32::MAX as u64) as i32,
            None => -1,
        };
        let mut fds = vec![watcher.fd()];
        fds.extend(slots.iter().map(|s| s.dev.fd()));
        let ready = wait_readable(&fds, timeout).map_err(|e| format!("cannot wait for events: {e}"))?;

        if ready[0] && watcher.drain() {
            let t = monotonic_ms();
            // udev applique les droits juste après la création du nœud : deux examens espacés.
            rescans.extend(RESCAN_DELAYS_MS.iter().map(|d| t + d));
        }

        let now = monotonic_ms();
        let mut gone = Vec::new();
        for (i, slot) in slots.iter_mut().enumerate() {
            if !ready[i + 1] {
                continue;
            }
            // Journal des gestes : le nom de la manette suffit (détails à la connexion).
            let name = slot.info.display_name();
            match slot.read(now) {
                Ok(outs) => outs.into_iter().for_each(|o| render(o, &cfg, &name, &queue, &log)),
                Err(e) => {
                    let why = if e.raw_os_error() == Some(libc::ENODEV) { "unplugged".to_string() } else { e.to_string() };
                    slot.disconnect(now).into_iter().for_each(|o| render(o, &cfg, &name, &queue, &log));
                    log(&format!("[-] controller lost ({why}): {} — gestures in progress cancelled", short_name(&slot.info)));
                    gone.push(i);
                }
            }
        }
        for i in gone.into_iter().rev() {
            slots.remove(i);
        }
        for slot in &mut slots {
            let name = slot.info.display_name();
            slot.tick(now).into_iter().for_each(|o| render(o, &cfg, &name, &queue, &log));
        }
    }
}
