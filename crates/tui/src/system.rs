//! Lien avec le système : service systemd, journal, Hyprland, liste des manettes.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::thread;

use config::Config;
use input::linux::enumerate;
use wm::{HyprlandClient, SessionEnv};

use crate::app::{ControllerRow, OpenWindow, Service, ServiceState};

const UNIT: &str = "cds-daemon.service";

/// Service utilisateur systemd.
#[derive(Default)]
pub struct Systemd;

pub type PlatformService = Systemd;

pub fn summary() -> String {
    hyprland_summary()
}

fn systemctl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("systemctl").arg("--user").args(args).output().map_err(|e| format!("cannot run systemctl: {e}"))?;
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
                let Some(stdout) = child.stdout.take() else {
                    return Journal { rx, child: Some(child) };
                };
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

/// La fenêtre active est-elle celle de cds (d'après son titre) ? `None` si Hyprland ne répond pas.
pub fn cds_in_front() -> Option<bool> {
    let client = HyprlandClient::discover(&SessionEnv::from_process()).ok()?;
    let active = client.active_window().ok()?;
    Some(active.is_some_and(|c| wm::cds_window::is_cds(&c)))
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

/// Commande shell qui relance un processus, d'après `/proc/PID/cmdline` (arguments séparés par NUL).
/// `None` si illisible, trop longue ou interne à un bac à sable Flatpak (`/app/...`).
pub fn launch_from_cmdline(raw: &[u8]) -> Option<String> {
    let args: Vec<String> = raw.split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
    let first = args.first()?;
    if first.starts_with("/app/") {
        return None;
    }
    let quote = |a: &String| {
        if !a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:,+@%".contains(c)) {
            a.clone()
        } else {
            format!("'{}'", a.replace('\'', "'\\''"))
        }
    };
    let cmd = args.iter().map(quote).collect::<Vec<_>>().join(" ");
    (cmd.chars().count() <= 200).then_some(cmd)
}

/// Fenêtres ouvertes (vide si Hyprland est injoignable), les plus récentes d'abord.
pub fn open_windows() -> Vec<OpenWindow> {
    let env = SessionEnv::from_process();
    let Ok(client) = HyprlandClient::discover(&env) else { return Vec::new() };
    let Ok(mut list) = client.clients() else { return Vec::new() };
    list.retain(|c| c.mapped && !c.class.is_empty());
    list.sort_by_key(|c| c.focus_history);
    list.into_iter()
        .map(|c| OpenWindow {
            launch: (c.pid > 0)
                .then(|| std::fs::read(format!("/proc/{}/cmdline", c.pid)).ok())
                .flatten()
                .and_then(|b| launch_from_cmdline(&b)),
            class: c.class,
            title: c.title,
            workspace: c.workspace.name,
        })
        .collect()
}

/// Manettes détectées et décision du service pour chacune (mêmes règles que cds-daemon).
pub fn controller_rows(cfg: &Config) -> Vec<ControllerRow> {
    enumerate()
        .into_iter()
        .filter(|d| d.is_gamepad)
        .map(|d| {
            let used = cfg.allows_device(d.sysfs.vendor, d.sysfs.product, d.is_virtual) && d.readable;
            let note = if used {
                let missing: Vec<String> =
                    cfg.unavailable_on(&d.sysfs.keys, &d.sysfs.abs).iter().map(|s| crate::app::describe_gesture(s.gesture)).collect();
                if missing.is_empty() {
                    t!("controller-used").into()
                } else {
                    t!("controller-used-missing", buttons = missing.join(", "))
                }
            } else if d.is_virtual && cfg.ignore_virtual {
                t!("controller-ignored-virtual").into()
            } else if !d.readable {
                t!("controller-ignored-permissions").into()
            } else {
                t!("controller-ignored-only").into()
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

    #[test]
    fn launch_commands_from_proc() {
        assert_eq!(launch_from_cmdline(b"/opt/discord/Discord\0").as_deref(), Some("/opt/discord/Discord"));
        assert_eq!(
            launch_from_cmdline(b"chromium\0--app=https://web.whatsapp.com/\0--name=My App\0").as_deref(),
            Some("chromium --app=https://web.whatsapp.com/ '--name=My App'")
        );
        assert_eq!(launch_from_cmdline(b"sh\0-c\0it's\0").as_deref(), Some("sh -c 'it'\\''s'"));
        assert_eq!(launch_from_cmdline(b"/app/bin/discord\0"), None, "inside a Flatpak sandbox");
        assert_eq!(launch_from_cmdline(b""), None);
        assert_eq!(launch_from_cmdline(&[b'a'; 300]), None, "too long");
    }
}
