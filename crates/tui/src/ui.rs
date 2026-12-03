//! Affichage (ratatui). Aucune logique ici : tout vient de `App`.

use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Paragraph, Tabs, Wrap};
use ratatui::Frame;

use crate::app::{describe_gesture, friendly, App, ServiceState, Tab, Wizard, ACTION_CHOICES, GESTURE_CHOICES};

const ACCENT: Color = Color::Cyan;

pub fn draw(f: &mut Frame, app: &App) {
    let [header, body, footer] = Layout::vertical([Constraint::Length(3), Constraint::Min(8), Constraint::Length(4)]).areas(f.area());

    let titles: Vec<Line> = Tab::ALL.iter().enumerate().map(|(i, t)| Line::from(format!(" {} {} ", i + 1, t.title()))).collect();
    let selected = Tab::ALL.iter().position(|t| *t == app.tab).unwrap_or(0);
    let unsaved = if app.dirty() { "  ● unsaved changes (s to save) " } else { "" };
    f.render_widget(
        Tabs::new(titles)
            .select(selected)
            .highlight_style(Style::new().fg(ACCENT).add_modifier(Modifier::BOLD | Modifier::REVERSED))
            .block(Block::bordered().title(" Controller Desktop Switcher ").title_bottom(Line::from(unsaved).yellow().right_aligned())),
        header,
    );

    match app.tab {
        Tab::Dashboard => dashboard(f, app, body),
        Tab::Shortcuts => shortcuts(f, app, body),
        Tab::Settings => settings(f, app, body),
    }

    let hints = match app.tab {
        Tab::Dashboard => "t start/stop · r restart · s save · Tab next tab · ? help · q quit",
        Tab::Shortcuts => "a add · d delete · ↑/↓ select · s save and apply · q quit",
        Tab::Settings => "↑/↓ select · ←/→ change · s save and apply · q quit",
    };
    f.render_widget(
        Paragraph::new(vec![Line::from(app.status.clone()), Line::from(hints).dark_gray()])
            .block(Block::bordered().border_style(Style::new().dark_gray())),
        footer,
    );

    if let Some(w) = &app.wizard {
        wizard(f, w);
    }
}

fn service_line(state: &ServiceState) -> Line<'static> {
    let color = match state {
        ServiceState::Running => Color::Green,
        ServiceState::Starting => Color::Yellow,
        ServiceState::Stopped | ServiceState::NotInstalled => Color::Yellow,
        ServiceState::Failed | ServiceState::Unknown(_) => Color::Red,
    };
    Line::from(vec![Span::raw("Service      "), Span::styled("● ", Style::new().fg(color)), Span::styled(state.describe(), Style::new().fg(color).bold())])
}

fn dashboard(f: &mut Frame, app: &App, area: Rect) {
    let pads = app.controllers.len().max(1) as u16;
    let [status, controllers, bottom] =
        Layout::vertical([Constraint::Length(5), Constraint::Length(pads + 2), Constraint::Min(5)]).areas(area);

    let source = if app.config_path.exists() { app.config_path.display().to_string() } else { "built-in defaults".into() };
    f.render_widget(
        Paragraph::new(vec![
            service_line(&app.service),
            Line::from(format!("Hyprland     {}", app.hyprland)),
            Line::from(format!("Settings     {source}")),
        ])
        .block(Block::bordered().title(" Status ")),
        status,
    );

    let rows: Vec<ListItem> = if app.controllers.is_empty() {
        vec![ListItem::new("No controller plugged in.").dark_gray()]
    } else {
        app.controllers
            .iter()
            .map(|c| {
                let mark = if c.used { Span::styled("● ", Style::new().green()) } else { Span::styled("○ ", Style::new().dark_gray()) };
                ListItem::new(Line::from(vec![
                    mark,
                    Span::styled(format!("{:<40}", c.name), Style::new().bold()),
                    Span::raw(format!(" {} {:<8} ", c.vid_pid, c.node)),
                    Span::styled(c.note.clone(), Style::new().dark_gray()),
                ]))
            })
            .collect()
    };
    f.render_widget(List::new(rows).block(Block::bordered().title(" Controllers ")), controllers);

    let [log, presses] = Layout::horizontal([Constraint::Percentage(68), Constraint::Percentage(32)]).areas(bottom);
    let height = log.height.saturating_sub(2) as usize;
    let lines: Vec<Line> = app.journal.iter().rev().take(height).rev().map(|l| Line::from(l.clone())).collect();
    f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" Service log ")), log);
    let height = presses.height.saturating_sub(2) as usize;
    let lines: Vec<Line> = if app.presses.is_empty() {
        vec![Line::from("Press a button on a controller...").dark_gray()]
    } else {
        app.presses.iter().rev().take(height).rev().map(|l| Line::from(l.clone())).collect()
    };
    f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" Last buttons ")), presses);
}

fn shortcuts(f: &mut Frame, app: &App, area: Rect) {
    let [list, help] = Layout::vertical([Constraint::Min(5), Constraint::Length(6)]).areas(area);
    let items: Vec<ListItem> = if app.config.shortcuts.is_empty() {
        vec![ListItem::new("No shortcut yet: press a to add one.").dark_gray()]
    } else {
        app.config
            .shortcuts
            .iter()
            .enumerate()
            .map(|(i, s)| ListItem::new(format!("{:>2}. {:<44} →  {}", i + 1, describe_gesture(s.gesture), s.action.describe())))
            .collect()
    };
    let mut state = ListState::default().with_selected((!app.config.shortcuts.is_empty()).then_some(app.shortcut_sel));
    f.render_stateful_widget(
        List::new(items).highlight_style(Style::new().fg(ACCENT).bold()).highlight_symbol("▶ ").block(Block::bordered().title(" Shortcuts ")),
        list,
        &mut state,
    );
    let (e1, e2) = app.config.emergency;
    f.render_widget(
        Paragraph::new(vec![
            Line::from("The game also receives every button press: prefer buttons your game does not use."),
            Line::from(format!("Emergency: hold {} + {} to turn all shortcuts off / on.", friendly(e1), friendly(e2))),
            Line::from("Changes apply when you press s (the service restarts by itself).").dark_gray(),
        ])
        .wrap(Wrap { trim: true })
        .block(Block::bordered().title(" Good to know ")),
        help,
    );
}

fn settings(f: &mut Frame, app: &App, area: Rect) {
    let items: Vec<ListItem> = app.setting_rows().iter().map(|(label, value)| ListItem::new(format!("{label:<38} ◀ {value} ▶"))).collect();
    let mut state = ListState::default().with_selected(Some(app.setting_sel));
    f.render_stateful_widget(
        List::new(items).highlight_style(Style::new().fg(ACCENT).bold()).highlight_symbol("▶ ").block(Block::bordered().title(" Settings ")),
        area,
        &mut state,
    );
}

fn popup_area(area: Rect, width: u16, height: u16) -> Rect {
    let [v] = Layout::vertical([Constraint::Length(height)]).flex(Flex::Center).areas(area);
    let [h] = Layout::horizontal([Constraint::Length(width)]).flex(Flex::Center).areas(v);
    h
}

fn choices<'a>(options: &[&'a str], sel: usize) -> Vec<Line<'a>> {
    options
        .iter()
        .enumerate()
        .map(|(i, o)| {
            if i == sel {
                Line::from(format!("  ▶ {o}")).fg(ACCENT).bold()
            } else {
                Line::from(format!("    {o}"))
            }
        })
        .collect()
}

fn wizard(f: &mut Frame, w: &Wizard) {
    let mut lines: Vec<Line> = Vec::new();
    match w {
        Wizard::Button => {
            lines.push(Line::from("Press the button you want to use"));
            lines.push(Line::from("on your controller."));
        }
        Wizard::Gesture { button, sel } => {
            lines.push(Line::from(format!("Button: {}", friendly(*button))).bold());
            lines.push(Line::from(""));
            lines.push(Line::from("Gesture:"));
            lines.extend(choices(&GESTURE_CHOICES, *sel));
        }
        Wizard::Hold { button } => {
            lines.push(Line::from(format!("Combo with {}.", friendly(*button))).bold());
            lines.push(Line::from(""));
            lines.push(Line::from("Now press the button to HOLD first"));
            lines.push(Line::from("(for example View)."));
        }
        Wizard::Action { gesture, sel } => {
            lines.push(Line::from(format!("Gesture: {}", describe_gesture(*gesture))).bold());
            lines.push(Line::from(""));
            lines.push(Line::from("Action:"));
            lines.extend(choices(&ACTION_CHOICES, *sel));
        }
        Wizard::Number { gesture, digits } => {
            lines.push(Line::from(format!("Gesture: {}", describe_gesture(*gesture))).bold());
            lines.push(Line::from(""));
            lines.push(Line::from(format!("Workspace number (1-99): {digits}_")));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from("↑/↓ choose · Enter confirm · Esc cancel").dark_gray());
    let area = popup_area(f.area(), 62, lines.len() as u16 + 2);
    f.render_widget(Clear, area);
    f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" Add a shortcut ").border_style(Style::new().fg(ACCENT))), area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{ControllerRow, Key};
    use config::{Config, Target};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn screen(app: &App) -> String {
        let mut term = Terminal::new(TestBackend::new(110, 32)).unwrap();
        term.draw(|f| draw(f, app)).unwrap();
        let buf = term.backend().buffer().clone();
        (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn app() -> App {
        let mut a = App::new(Config::defaults(), "/nonexistent/config.toml".into(), None);
        a.service = ServiceState::Running;
        a.hyprland = "v0.56.2 · active workspace 2 on DP-1".into();
        a.controllers.push(ControllerRow {
            node: "event20".into(),
            name: "Microsoft Xbox Series S|X Controller".into(),
            vid_pid: "045e:0b12".into(),
            used: true,
            note: "used".into(),
        });
        a.push_journal("[OK] double click BTN_THUMBR → next workspace".into());
        a
    }

    #[test]
    fn dashboard_shows_status_controllers_and_log() {
        let s = screen(&app());
        for needle in ["Dashboard", "running", "v0.56.2", "built-in defaults", "Xbox Series", "045e:0b12", "next workspace", "Last buttons"] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
    }

    #[test]
    fn shortcuts_tab_lists_defaults() {
        let mut a = app();
        a.on_key(Key::Char('2'));
        let s = screen(&a);
        assert!(s.contains("double click R3 (BTN_THUMBR)"), "{s}");
        assert!(s.contains("previous workspace"), "{s}");
        assert!(s.contains("Emergency: hold View"), "{s}");
    }

    #[test]
    fn wizard_popup_and_unsaved_marker() {
        let mut a = app();
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('a'));
        assert!(screen(&a).contains("Press the button you want to use"));
        a.on_press(Target::Key(0x130), "Xbox");
        assert!(screen(&a).contains("Button: A (BTN_SOUTH)"));
        a.on_key(Key::Enter);
        a.on_key(Key::Enter);
        let s = screen(&a);
        assert!(s.contains("unsaved changes"), "{s}");
        assert!(s.contains("double click A (BTN_SOUTH)"), "{s}");
    }

    #[test]
    fn settings_tab_shows_values() {
        let mut a = app();
        a.on_key(Key::Char('3'));
        let s = screen(&a);
        assert!(s.contains("Double-click delay") && s.contains("300 ms"), "{s}");
        assert!(s.contains("current screen only"), "{s}");
    }
}

#[cfg(test)]
mod preview {
    // Aperçu visuel : cargo test -p cds-tui preview -- --ignored --nocapture
    use super::*;
    use crate::app::{ControllerRow, Key};
    use config::{Config, Target};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn show(app: &App) {
        let mut term = Terminal::new(TestBackend::new(110, 30)).unwrap();
        term.draw(|f| draw(f, app)).unwrap();
        let buf = term.backend().buffer().clone();
        for y in 0..buf.area.height {
            println!("{}", (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>());
        }
    }

    #[test]
    #[ignore]
    fn preview() {
        let mut a = App::new(Config::defaults(), "/nonexistent/config.toml".into(), None);
        a.service = ServiceState::Running;
        a.hyprland = "v0.56.2 · active workspace 22 on DP-1".into();
        for (n, name, vp, note) in [
            ("event20", "Microsoft Xbox Series S|X Controller", "045e:0b12", "used"),
            ("event19", "Microsoft X-Box 360 pad", "045e:028e", "used · not available here: single click Share (KEY_RECORD)"),
        ] {
            a.controllers.push(ControllerRow { node: n.into(), name: name.into(), vid_pid: vp.into(), used: true, note: note.into() });
        }
        for l in ["[   0.1 s] [+] controller connected (read-only): Microsoft Xbox Series S|X Controller [045e:0b12, event20]", "[  12.4 s] [OK]      double click BTN_THUMBR (Xbox) → next workspace: workspace 22 → 23 (4 ms, Lua (0.55+) syntax)"] {
            a.push_journal(l.into());
        }
        a.on_press(Target::Key(0x13e), "Xbox Series");
        show(&a);
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('a'));
        a.on_press(Target::Key(0x130), "Xbox");
        show(&a);
        a.on_key(Key::Esc);
        a.on_key(Key::Char('3'));
        show(&a);
    }
}
