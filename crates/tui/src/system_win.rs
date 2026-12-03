//! Windows : service (processus `cds-daemon`), journal (fichier), manettes
//! (XInput), fenêtres ouvertes.

use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::Duration;

use config::Config;
use input::xinput;
use wm::Desktop;

use crate::app::{ControllerRow, OpenWindow, Service, ServiceState};

fn exe(name: &str) -> Result<PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(platform::sibling_exe(&me, name))
}

fn wait_until(running: bool) -> bool {
    for _ in 0..30 {
        if platform::is_running() == running {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Le service : démarrer active aussi le démarrage avec Windows, arrêter le désactive.
#[derive(Default)]
pub struct WinService;

pub type PlatformService = WinService;

impl Service for WinService {
    fn state(&self) -> ServiceState {
        if !exe("cds-daemon").is_ok_and(|p| p.exists()) {
            ServiceState::NotInstalled
        } else if platform::is_running() {
            ServiceState::Running
        } else {
            ServiceState::Stopped
        }
    }

    fn start(&self) -> Result<(), String> {
        platform::set_autostart(Some(&exe("cds-service")?))?;
        if !platform::is_running() {
            platform::spawn_background(&exe("cds-daemon")?)?;
        }
        Ok(())
    }

    fn stop(&self) -> Result<(), String> {
        platform::set_autostart(None)?;
        if platform::is_running() {
            platform::request_stop()?;
        }
        Ok(())
    }

    fn restart(&self) -> Result<(), String> {
        if platform::is_running() {
            platform::request_stop()?;
            if !wait_until(false) {
                return Err("the service did not stop within 3 s".into());
            }
        }
        platform::spawn_background(&exe("cds-daemon")?)
    }
}

/// Suit le fichier journal du service (comme `tail -f`), dans un fil à part.
pub struct Journal {
    rx: Receiver<String>,
}

impl Journal {
    pub fn follow() -> Journal {
        let (tx, rx) = channel();
        let path = platform::log_path(std::env::var_os("LOCALAPPDATA").map(PathBuf::from).as_deref());
        thread::spawn(move || {
            let Some(path) = path else { return };
            let mut pos: u64 = 0;
            let mut first = true;
            loop {
                if let Ok(mut f) = File::open(&path) {
                    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                    if len < pos {
                        pos = 0; // journal mis de côté : on reprend au début du nouveau
                    }
                    if first {
                        // Au lancement : seulement les 64 derniers kilo-octets.
                        pos = len.saturating_sub(64 * 1024);
                        first = false;
                    }
                    if f.seek(SeekFrom::Start(pos)).is_ok() {
                        let mut reader = BufReader::new(f);
                        let mut line = String::new();
                        while reader.read_line(&mut line).unwrap_or(0) > 0 {
                            if line.ends_with('\n') {
                                pos += line.len() as u64;
                                if tx.send(line.trim_end().to_string()).is_err() {
                                    return;
                                }
                                line.clear();
                            } else {
                                break; // ligne en cours d'écriture : on la relira
                            }
                        }
                    }
                }
                thread::sleep(Duration::from_millis(300));
            }
        });
        Journal { rx }
    }

    pub fn drain(&self) -> Vec<String> {
        self.rx.try_iter().collect()
    }
}

pub fn summary() -> String {
    "Windows · app focus (no virtual desktops)".into()
}

/// Fenêtres ouvertes, les plus récentes d'abord ; la commande de lancement est le chemin de l'exécutable.
pub fn open_windows() -> Vec<OpenWindow> {
    wm::WinDesktop
        .clients()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| !c.class.is_empty())
        .map(|c| OpenWindow {
            launch: wm::windows::exe_path(c.pid as u32).map(|p| format!("\"{p}\"")),
            class: c.class,
            title: c.title,
            workspace: String::new(),
        })
        .collect()
}

pub fn controller_rows(cfg: &Config) -> Vec<ControllerRow> {
    let (keys, abs) = (xinput::keys(), xinput::axes());
    let missing: Vec<String> = cfg
        .shortcuts
        .iter()
        .filter(|s| cfg.is_active(s))
        .filter(|s| !s.gesture.targets().iter().all(|t| t.available(&keys, &abs)))
        .map(|s| crate::app::describe_gesture(s.gesture))
        .collect();
    (0..xinput::SLOTS)
        .filter(|&i| xinput::read(i).is_some())
        .map(|i| ControllerRow {
            node: format!("XInput #{}", i + 1),
            name: format!("XInput {}", xinput::subtype(i).map(xinput::subtype_name).unwrap_or("controller")),
            vid_pid: String::new(),
            used: true,
            note: if missing.is_empty() { "used".into() } else { format!("used · not available here: {}", missing.join(", ")) },
        })
        .collect()
}
