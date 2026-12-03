//! Lien avec le système : service systemd, journal, Hyprland, liste des manettes.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::thread;

use config::Config;
use input::linux::enumerate;
use wm::{HyprlandClient, SessionEnv};

use crate::app::{ControllerRow, Service, ServiceState};

const UNIT: &str = "cds-daemon.service";

/// Service utilisateur systemd.
pub struct Systemd;

fn systemctl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .map_err(|e| format!("cannot run systemctl: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { format!("systemctl {} failed", args.join(" ")) } else { err })
    }
}

/// Interprète `systemctl show -p LoadState,ActiveState --value` (une valeur par ligne).
pub fn parse_show(output: &str) -> ServiceState {
    let mut lines = output.lines().map(str::trim);
    let load = lines.next().unwrap_or("");
    let active = lines.next().unwrap_or("");
    if load == "not-found" {
        return ServiceState::NotInstalled;
    }
    match active {
        "active" | "reloading" => ServiceState::Running,
        "inactive" | "deactivating" => ServiceState::Stopped,
        "failed" => ServiceState::Failed,
        "activating" => ServiceState::Starting,
        other => ServiceState::Unknown(other.to_string()),
    }
}

impl Service for Systemd {
    fn state(&self) -> ServiceState {
        match systemctl(&["show", UNIT, "-p", "LoadState,ActiveState", "--value"]) {
            Ok(out) => parse_show(&out),
            Err(e) => ServiceState::Unknown(e),
        }
    }
    fn start(&self) -> Result<(), String> {
        systemctl(&["start", UNIT]).map(drop)
    }
    fn stop(&self) -> Result<(), String> {
        systemctl(&["stop", UNIT]).map(drop)
    }
    fn restart(&self) -> Result<(), String> {
        systemctl(&["restart", UNIT]).map(drop)
    }
}

/// Suit le journal du service dans un fil séparé.
pub struct Journal {
    child: Option<Child>,
    rx: Receiver<String>,
}

impl Journal {
    pub fn follow() -> Self {
        let (tx, rx) = channel();
        let child = Command::new("journalctl")
            .args(["--user", "-u", UNIT, "-f", "-n", "40", "-o", "cat"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        match child {
            Ok(mut child) => {
                let stdout = child.stdout.take().expect("piped stdout");
                thread::spawn(move || {
                    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                        if tx.send(line).is_err() {
                            break;
                        }
                    }
                });
                Self { child: Some(child), rx }
            }
            Err(e) => {
                let _ = tx.send(format!("(cannot read the service log: {e})"));
                Self { child: None, rx }
            }
        }
    }

    pub fn drain(&self) -> Vec<String> {
        self.rx.try_iter().collect()
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Résumé Hyprland : version et bureau actif.
pub fn hyprland_summary() -> String {
    let env = SessionEnv::from_process();
    match HyprlandClient::discover(&env) {
        Err(e) => e.to_string(),
        Ok(client) => {
            let version = client.version().unwrap_or_else(|e| e.to_string());
            match client.active_workspace() {
                Ok(ws) => format!("{version} · active workspace {} on {}", ws.id, ws.monitor),
                Err(e) => format!("{version} · {e}"),
            }
        }
    }
}

/// Manettes détectées et décision du service pour chacune (mêmes règles que cds-daemon).
pub fn controller_rows(cfg: &Config) -> Vec<ControllerRow> {
    enumerate()
        .into_iter()
        .filter(|d| d.is_gamepad)
        .map(|d| {
            let used = cfg.allows_device(d.sysfs.vendor, d.sysfs.product, d.is_virtual) && d.readable;
            let note = if used {
                let missing: Vec<String> = cfg
                    .shortcuts
                    .iter()
                    .filter(|s| !s.gesture.targets().iter().all(|t| t.available(&d.sysfs.keys, &d.sysfs.abs)))
                    .map(|s| crate::app::describe_gesture(s.gesture))
                    .collect();
                if missing.is_empty() { "used".into() } else { format!("used · not available here: {}", missing.join(", ")) }
            } else if d.is_virtual && cfg.ignore_virtual {
                "ignored: virtual controller (Steam Input...)".into()
            } else if !d.readable {
                "ignored: missing permissions (see cds-probe info)".into()
            } else {
                "ignored: not in [controllers] only".into()
            };
            ControllerRow {
                node: d.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                name: d.display_name(),
                vid_pid: format!("{:04x}:{:04x}", d.sysfs.vendor, d.sysfs.product),
                used,
                note,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systemctl_show_parsing() {
        assert_eq!(parse_show("loaded\nactive\n"), ServiceState::Running);
        assert_eq!(parse_show("loaded\ninactive\n"), ServiceState::Stopped);
        assert_eq!(parse_show("loaded\nfailed\n"), ServiceState::Failed);
        assert_eq!(parse_show("loaded\nactivating\n"), ServiceState::Starting);
        assert_eq!(parse_show("not-found\ninactive\n"), ServiceState::NotInstalled);
        assert!(matches!(parse_show(""), ServiceState::Unknown(_)));
    }
}
