//! Textes du diagnostic Windows (rapport, mode test des gestes), sans appel système :
//! compilés et testés sur toutes les plateformes.

#![cfg_attr(not(windows), allow(dead_code))]

use config::{Config, WindowsInput};
use gestures::Output;
use input::xinput;

/// Ce que le rapport Windows rassemble (lu par `windows_main.rs`).
pub struct WinReport {
    pub version: String,
    pub windows: String,
    pub service_running: bool,
    pub autostart: bool,
    pub config_path: String,
    /// Configuration valide, ou l'erreur qui l'empêche d'être appliquée.
    pub config: Result<Config, String>,
    /// Emplacements XInput occupés : (numéro, type).
    pub xinput: Vec<(u32, String)>,
    /// Manettes HID vues par Raw Input.
    pub hid: Vec<String>,
    /// Comment la copie installée se met à jour (commit installé et copie du dépôt, ou installateur).
    pub install_source: String,
    pub log_tail: Vec<String>,
}

fn on(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "no"
    }
}

/// Rapport à partager : ni numéro de série, ni titre de fenêtre, ni commande de lancement.
pub fn render(r: &WinReport) -> String {
    let mut s = String::new();
    let mut line = |text: String| {
        s.push_str(&text);
        s.push('\n');
    };
    line("=== cds-probe report (Windows) ===".into());
    line(format!("Version            : {}", r.version));
    line(format!("System             : {}", r.windows));
    line(format!("Service running    : {}", on(r.service_running)));
    line(format!("Starts with Windows: {}", on(r.autostart)));
    line(format!("Installed from     : {}", r.install_source));
    line(format!("Configuration      : {}", r.config_path));
    match &r.config {
        Err(e) => line(format!("  INVALID, not applied: {e}")),
        Ok(cfg) => {
            line(format!("  controller input : {}", input::source::source_name(cfg.windows_input == WindowsInput::RawInput)));
            line(format!("  focus assist     : {}", on(cfg.windows_focus_assist)));
            line(format!("  updates          : {}", cfg.updates.describe()));
            line(format!(
                "  double click     : {} ms, pause between actions {} ms",
                cfg.engine.double_click_window_ms, cfg.engine.cooldown_ms
            ));
            let (keys, abs) = (xinput::keys(), xinput::axes());
            line(format!("  shortcuts        : {}", cfg.shortcuts.len()));
            for (i, sc) in cfg.shortcuts.iter().enumerate() {
                let note = if !cfg.is_active(sc) {
                    " (disabled)"
                } else if !matches!(sc.action, config::Action::FocusApp(_) | config::Action::BackToGame) {
                    " (not available on Windows)"
                } else if !sc.gesture.available(&keys, &abs) {
                    " (button not reported on Windows)"
                } else {
                    ""
                };
                line(format!("    {}. {} → {}{note}", i + 1, sc.gesture.describe(), cfg.describe_action(&sc.action)));
            }
            line(format!("  apps             : {}", cfg.apps.len()));
            for app in &cfg.apps {
                let launch = if app.launch.is_some() { "launch command set" } else { "no launch command" };
                let off = if app.enabled { "" } else { ", disabled" };
                line(format!("    {} (\"{}\", {launch}{off})", app.name, app.class));
            }
        }
    }
    line(format!("XInput controllers : {}", r.xinput.len()));
    for (slot, kind) in &r.xinput {
        line(format!("  XInput #{} ({kind})", slot + 1));
    }
    line(format!("HID controllers (Raw Input): {}", r.hid.len()));
    for h in &r.hid {
        line(format!("  {h}"));
    }
    line(format!("\nLast {} log lines:", r.log_tail.len()));
    for l in &r.log_tail {
        line(format!("  {l}"));
    }
    s
}

/// Une sortie du moteur de gestes en mode test (rien n'est exécuté).
pub fn describe_output(cfg: &Config, out: &Output, device: &str) -> String {
    match out {
        Output::Gesture { binding, .. } => {
            let s = cfg.shortcuts[binding.0 as usize];
            format!("[GESTURE] {} ({device}) → {}   (test mode: not executed)", s.gesture.describe(), cfg.describe_action(&s.action))
        }
        Output::Suppressed { binding, reason, .. } => {
            let s = cfg.shortcuts[binding.0 as usize];
            format!("[IGNORED] {} ({device}): {}", s.gesture.describe(), reason.describe())
        }
        Output::EmergencyToggled { enabled, .. } => {
            format!("[EMERGENCY] shortcuts {} ({device})", if *enabled { "back ON" } else { "OFF (hold the combo again)" })
        }
    }
}

/// Dernières lignes d'un journal.
pub fn tail(text: &str, n: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|l| l.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use config::{Action, AppSpec, GestureSpec, IfFocused, Shortcut, Target};
    use gestures::{BindingId, SuppressReason};

    fn cfg() -> Config {
        let mut c = Config::platform_defaults();
        c.apps = vec![AppSpec {
            name: "Discord".into(),
            class: "discord".into(),
            launch: Some("C:\\Users\\someone\\discord.exe".into()),
            if_focused: IfFocused::Back,
            enabled: true,
        }];
        c.shortcuts = vec![Shortcut { gesture: GestureSpec::Double(Target::Key(0x13e)), action: Action::FocusApp(0), enabled: true }];
        c
    }

    #[test]
    fn report_is_complete_and_private() {
        let r = WinReport {
            version: "0.11.0".into(),
            windows: "Windows 11 23H2 (build 22631)".into(),
            service_running: true,
            autostart: true,
            config_path: "C:\\cfg.toml".into(),
            config: Ok(cfg()),
            xinput: vec![(0, "gamepad".into())],
            hid: vec!["PlayStation controller 054c:0ce6 (PlayStation layout)".into()],
            install_source: "git clone (commit 42cd251)".into(),
            log_tail: tail("a\nb\nc", 2),
        };
        let text = render(&r);
        for needle in ["0.11.0", "build 22631", "XInput #1 (gamepad)", "054c:0ce6", "Discord", "double click", "\n  b\n  c\n"] {
            assert!(text.contains(needle), "{needle} missing:\n{text}");
        }
        assert!(!text.contains("someone"), "the launch command (user name, paths) is never included");
        let bad = WinReport { config: Err("line 3: unknown key".into()), ..r };
        assert!(render(&bad).contains("INVALID, not applied: line 3"));
    }

    #[test]
    fn test_mode_never_claims_execution() {
        let c = cfg();
        let g = describe_output(&c, &Output::Gesture { binding: BindingId(0), t_ms: 0 }, "XInput #1");
        assert!(g.contains("double click") && g.contains("Discord") && g.contains("not executed"), "{g}");
        let i = describe_output(&c, &Output::Suppressed { binding: BindingId(0), t_ms: 0, reason: SuppressReason::Cooldown }, "x");
        assert!(i.contains("cooldown"));
    }
}
