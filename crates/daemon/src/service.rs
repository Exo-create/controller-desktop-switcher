//! Boucle principale : lit les manettes, reconnaît les gestes, envoie les actions.
//!
//! Un seul fil lit toutes les manettes (`poll`), sans attente active : il dort
//! jusqu'au prochain événement, au prochain délai de geste ou à une
//! notification de branchement. Les actions partent vers un autre fil.

use std::collections::HashMap;
use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::Arc;

use config::Mode;
use input::linux::{enumerate, monotonic_ms, wait_readable, HotplugWatcher};
use wm::{detect, Environment, SessionEnv};

use crate::devices::{plan_rescan, short_name, Slot};
use crate::pipeline::{log_shortcuts, render};
use crate::queue::{ActionQueue, HyprExecutor, LogFn};
use crate::Loaded;

pub fn stdout_log() -> LogFn {
    let t0 = monotonic_ms();
    Arc::new(move |line: &str| {
        let t = monotonic_ms().saturating_sub(t0);
        println!("[{:>8.1} s] {line}", t as f64 / 1000.0);
    })
}

/// Verrou : une seule instance du service à la fois, sinon chaque action serait exécutée deux fois.
///
/// Le verrou est pris (`flock`) sur un dossier privé, sans créer de fichier :
/// `$XDG_RUNTIME_DIR/controller-desktop-switcher/` (ou `~/.cache/…` sans session).
/// Jamais `/tmp`, partagé entre utilisateurs.
pub fn single_instance_lock() -> Result<File, String> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = var("XDG_RUNTIME_DIR")
        .or_else(|| var("HOME").map(|h| h.join(".cache")))
        .ok_or("cannot find a private folder for the lock (neither XDG_RUNTIME_DIR nor HOME is set)")?;
    lock_in(&base)
}

fn lock_in(base: &std::path::Path) -> Result<File, String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let dir = base.join("controller-desktop-switcher");
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    // SAFETY: geteuid ne peut pas échouer.
    let me = unsafe { libc::geteuid() };
    let meta = fs::symlink_metadata(&dir).map_err(|e| format!("cannot check {}: {e}", dir.display()))?;
    if !meta.is_dir() || meta.uid() != me {
        return Err(format!("{} is not a private folder of this user: refusing to use it", dir.display()));
    }
    let handle = File::open(&dir).map_err(|e| format!("cannot open {}: {e}", dir.display()))?;
    // SAFETY: flock sur un descripteur valide ; le verrou est libéré à la fermeture.
    let r = unsafe { libc::flock(std::os::fd::AsRawFd::as_raw_fd(&handle), libc::LOCK_EX | libc::LOCK_NB) };
    if r != 0 {
        return Err("cds-daemon is already running (one instance at a time). Stop it with: systemctl --user stop cds-daemon".into());
    }
    Ok(handle)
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
    log_shortcuts(&cfg, &log, true);

    let (queue, _worker) = ActionQueue::start(cfg.mode, Box::new(HyprExecutor::new(env, cfg.cycle, cfg.apps.clone())), Arc::clone(&log))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_instance_at_a_time_without_creating_files() {
        let base = std::env::temp_dir().join(format!("cds-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let first = lock_in(&base).unwrap();
        assert!(lock_in(&base).unwrap_err().contains("already running"));
        let dir = base.join("controller-desktop-switcher");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "no lock file is created");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        drop(first);
        assert!(lock_in(&base).is_ok(), "released when the service stops");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn refuses_a_symlinked_lock_folder() {
        let base = std::env::temp_dir().join(format!("cds-lock-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(base.join("elsewhere"), base.join("controller-desktop-switcher")).unwrap();
        assert!(lock_in(&base).unwrap_err().contains("not a private folder"));
        let _ = fs::remove_dir_all(&base);
    }
}
