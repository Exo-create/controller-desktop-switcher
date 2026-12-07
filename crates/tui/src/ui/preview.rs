// Tests de ui.rs (module `preview`), compilés seulement pour les tests.
#![cfg(test)]

// Aperçu visuel : cargo test -p cds-tui preview -- --ignored --nocapture
use super::*;
use crate::app::{ControllerRow, Key, OpenWindow};
use config::Config;
use ratatui::backend::TestBackend;
use ratatui::style::Color;
use ratatui::Terminal;

fn show(app: &App) {
    show_at(app, 140, 34);
}

fn show_at(app: &App, width: u16, height: u16) {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| draw(f, app)).unwrap();
    let buf = term.backend().buffer().clone();
    for y in 0..buf.area.height {
        println!("{}", (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>());
    }
    // CDS_PREVIEW_HTML=fichier : ajoute l'écran en HTML coloré (pour vérifier les couleurs).
    if let Ok(path) = std::env::var("CDS_PREVIEW_HTML") {
        use std::io::Write;
        // Terminal simulé : fond clair ou sombre selon `app.terminal`, palette ANSI courante.
        let light = app.terminal.background == Some(theme::Background::Light);
        let (page_bg, page_fg) = if light { ("#fafafa", "#1f2328") } else { ("#121212", "#d0d0d0") };
        let named = |c: Color| -> Option<&'static str> {
            Some(match (c, light) {
                (Color::Black, _) => "#1a1b26",
                (Color::Red, false) => "#f7768e",
                (Color::Red, true) => "#c4314b",
                (Color::Green, false) => "#9ece6a",
                (Color::Green, true) => "#2f7d32",
                (Color::Yellow, false) => "#e0af68",
                (Color::Yellow, true) => "#9a6700",
                (Color::Blue, false) => "#7aa2f7",
                (Color::Blue, true) => "#0550ae",
                (Color::Magenta, false) => "#bb9af7",
                (Color::Magenta, true) => "#8250df",
                _ => return None,
            })
        };
        let css = |c: Color, default: &str| match c {
            Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
            Color::Reset => default.to_string(),
            other => named(other).map(String::from).unwrap_or_else(|| format!("{other:?}").to_lowercase()),
        };
        let mut html =
            format!("<pre style='background:{page_bg};color:{page_fg};font:14px monospace;line-height:1.25;padding:8px;margin:0 0 12px'>");
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                let c = &buf[(x, y)];
                let sym = c.symbol().replace('&', "&amp;").replace('<', "&lt;");
                let m = c.modifier;
                let (mut fg, mut bg) = (css(c.fg, page_fg), css(c.bg, "transparent"));
                if m.contains(ratatui::style::Modifier::REVERSED) {
                    (fg, bg) = (if bg == "transparent" { page_bg.to_string() } else { bg }, fg);
                }
                let bold = if m.contains(ratatui::style::Modifier::BOLD) { "font-weight:bold;" } else { "" };
                let dim = if m.contains(ratatui::style::Modifier::DIM) { "opacity:0.6;" } else { "" };
                let strike = if m.contains(ratatui::style::Modifier::CROSSED_OUT) { "text-decoration:line-through;" } else { "" };
                html.push_str(&format!("<span style='color:{fg};background:{bg};{bold}{dim}{strike}'>{sym}</span>"));
            }
            html.push('\n');
        }
        html.push_str("</pre>");
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        f.write_all(html.as_bytes()).unwrap();
    }
}

#[test]
#[ignore]
fn preview_themes() {
    let mut a = App::new(Config::defaults(), "/tmp/x/config.toml".into(), None);
    a.service = ServiceState::Running;
    a.controllers.push(crate::app::ControllerRow {
        node: "event20".into(),
        name: "Xbox Wireless Controller".into(),
        vid_pid: "045e:0b13".into(),
        used: true,
        note: "used".into(),
    });
    a.push_journal("[OK] double click BTN_THUMBR (Xbox) → next workspace".into());
    a.terminal = theme::Terminal { depth: theme::Depth::TrueColor, background: Some(theme::Background::Dark), no_color: false };
    a.on_key(Key::Char('2'));
    show(&a); // sombre
    a.on_key(Key::Char('d'));
    show(&a); // question
    a.on_key(Key::Esc);
    a.terminal.background = Some(theme::Background::Light);
    show(&a); // clair
    a.on_key(Key::Char('d'));
    show(&a);
    a.on_key(Key::Esc);
    a.config.terminal_theme = true;
    show(&a); // 16 couleurs du terminal, fond clair
    a.terminal.background = Some(theme::Background::Dark);
    a.config.terminal_theme = false;
    a.config.look = config::Look::Ascii;
    show(&a); // ASCII
}

#[test]
#[ignore]
fn preview() {
    let mut a = App::new(Config::defaults(), "/nonexistent/config.toml".into(), None);
    a.service = ServiceState::Running;
    a.hyprland = "v0.56.2 · active workspace 22 on DP-1".into();
    a.probe =
        crate::fonts::Probe { terminal: Some("alacritty".into()), font: Some("JetBrainsMono Nerd Font".into()), ..Default::default() };
    for (n, name, vp, note) in [
        ("event20", "Microsoft Xbox Series S|X Controller", "045e:0b12", "used"),
        ("event19", "Microsoft X-Box 360 pad", "045e:028e", "used · not available here: single click Share (KEY_RECORD)"),
    ] {
        a.controllers.push(ControllerRow { node: n.into(), name: name.into(), vid_pid: vp.into(), used: true, note: note.into() });
    }
    a.push_journal("[+] controller connected (read-only): Microsoft Xbox Series S|X Controller".into());
    a.push_journal("[OK]      double click BTN_THUMBR (Xbox) → next workspace: workspace 22 → 23 (4 ms)".into());
    a.push_journal("[IGNORED] double click BTN_THUMBR (Xbox): cooldown".into());
    show(&a);
    a.on_key(Key::Char('3'));
    a.windows = vec![
        OpenWindow {
            class: "discord".into(),
            title: "Friends - Discord".into(),
            workspace: "2".into(),
            launch: Some("/opt/discord/Discord".into()),
        },
        OpenWindow {
            class: "firefox".into(),
            title: "Mozilla Firefox".into(),
            workspace: "3".into(),
            launch: Some("/usr/lib/firefox/firefox".into()),
        },
    ];
    a.on_key(Key::Char('a'));
    show(&a);
    a.on_key(Key::Enter);
    a.add_app_from_window(1);
    a.on_key(Key::Char('2'));
    a.on_key(Key::Char('a'));
    a.on_press(Target::Key(0x13e), "Xbox");
    a.on_key(Key::Down);
    a.on_key(Key::Down);
    a.on_key(Key::Enter);
    a.on_press(Target::Key(0x13a), "Xbox");
    for _ in 0..4 {
        a.on_key(Key::Down);
    }
    a.on_key(Key::Enter);
    show(&a);
    a.on_key(Key::Enter);
    show(&a);
    a.toggle_shortcut(1);
    a.on_key(Key::Char('3'));
    show(&a);
    a.on_key(Key::Char('d'));
    show(&a);
    a.on_key(Key::Char('n'));
    a.on_key(Key::Char('5'));
    a.on_key(Key::Enter);
    show(&a);
    a.on_key(Key::Esc);
    a.on_key(Key::Char('?'));
    show(&a);
}

#[test]
#[ignore]
fn preview_french() {
    let mut a = App::new(Config::defaults(), "/tmp/x/config.toml".into(), None);
    a.service = ServiceState::Running;
    a.config.language = config::Language::French;
    a.config.apps = vec![config::AppSpec {
        name: "Discord".into(),
        class: "discord".into(),
        launch: Some("/opt/discord/Discord".into()),
        if_focused: config::IfFocused::Back,
        enabled: true,
    }];
    let b = Target::Key(0x131);
    for gesture in [GestureSpec::Combo { hold: Target::Key(0x13a), button: b }, GestureSpec::Double(b)] {
        a.config.shortcuts.push(config::Shortcut { gesture, action: config::Action::FocusApp(0), enabled: true });
    }
    a.saved = a.config.clone();
    a.windows = vec![OpenWindow { class: "discord".into(), title: "Discord".into(), workspace: "2".into(), launch: None }];
    a.controllers.push(crate::app::ControllerRow {
        node: "event20".into(),
        name: "Xbox Wireless Controller".into(),
        vid_pid: "045e:0b13".into(),
        used: true,
        note: crate::i18n::text("controller-used").into(),
    });
    show(&a);
    a.on_key(Key::Char('3'));
    show(&a);
    a.on_key(Key::Char('d'));
    show(&a);
    a.on_key(Key::Esc);
    a.on_key(Key::Char('5'));
    show(&a);
}

#[test]
#[ignore]
fn preview_shortcuts() {
    let mut a = App::new(Config::defaults(), "/tmp/x/config.toml".into(), None);
    a.service = ServiceState::Running;
    a.config.apps = vec![config::AppSpec {
        name: "Discord".into(),
        class: "discord".into(),
        launch: Some("/opt/discord/Discord".into()),
        if_focused: config::IfFocused::Back,
        enabled: true,
    }];
    let b = Target::Key(0x131);
    for gesture in [GestureSpec::Combo { hold: Target::Key(0x13a), button: b }, GestureSpec::Double(b), GestureSpec::Single(b)] {
        a.config.shortcuts.push(config::Shortcut { gesture, action: config::Action::FocusApp(0), enabled: true });
    }
    a.saved = a.config.clone();
    a.windows = vec![OpenWindow { class: "discord".into(), title: "Discord".into(), workspace: "2".into(), launch: None }];
    a.on_key(Key::Char('3'));
    show(&a);
    a.on_key(Key::Char('x'));
    a.on_key(Key::Char(' '));
    show(&a);
    a.on_key(Key::Esc);
    a.on_key(Key::Char('1'));
    show(&a);
    a.on_key(Key::Char('2'));
    show(&a);
}

#[test]
#[ignore]
fn preview_settings() {
    use crate::settings::Setting;
    let mut a = App::new(Config::defaults(), "/home/you/.config/controller-desktop-switcher/config.toml".into(), None);
    a.service = ServiceState::Running;
    a.probe =
        crate::fonts::Probe { terminal: Some("alacritty".into()), font: Some("JetBrainsMono Nerd Font".into()), ..Default::default() };
    a.about = crate::app::About {
        system: "Arch Linux".into(),
        installed: "0.11.0.r50.g9850fce-1 · from /home/you/Projects/controller-desktop-switcher".into(),
        guide: "/usr/share/doc/controller-desktop-switcher/USER_GUIDE.md".into(),
    };
    a.on_key(Key::Char('5'));
    let at = |a: &mut App, s: Setting| a.setting_sel = a.settings().iter().position(|x| *x == s).unwrap();
    at(&mut a, Setting::Updates);
    show(&a);
    a.on_key(Key::Char('i'));
    show_at(&a, 96, 40);
    at(&mut a, Setting::DoubleClick);
    a.on_key(Key::Enter);
    show(&a);
    a.on_key(Key::Enter);
    at(&mut a, Setting::About);
    show(&a);
    a.windows_mode = true;
    at(&mut a, Setting::ControllerInput);
    show(&a);
    a.windows_mode = false;
    a.on_key(Key::Char('1'));
    a.on_key(Key::Esc);
    show(&a);
    a.on_key(Key::Esc);
    a.on_key(Key::Char('2'));
    a.on_key(Key::Char('a'));
    show(&a);
}
