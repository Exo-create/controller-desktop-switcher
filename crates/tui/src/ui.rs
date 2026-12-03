//! Affichage (ratatui). Aucune logique ici : tout vient de `App`.
//!
//! Couleurs : uniquement par `theme` (sens fixe : bleu = sélection et touches,
//! jaune plein = bouton de manette, vert = OK, rouge = problème, gris clair =
//! secondaire). Chaque couleur d'état est doublée d'un texte ou d'un symbole.

use std::time::Instant;

use config::{GestureSpec, Target};
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Cell, Clear, List, ListItem, Paragraph, Row, Table, TableState, Tabs, Wrap};
use ratatui::Frame;

use crate::app::{
    setting_help, short_name, App, AppForm, Confirm, Field, ServiceState, Tab, Wizard,
    ACTION_CHOICES, GESTURE_CHOICES,
};
use crate::notify::Level;
use crate::theme::{self, Theme};

fn th() -> &'static Theme {
    theme::get()
}

pub fn draw(f: &mut Frame, app: &App) {
    let [header, body, footer] = Layout::vertical([Constraint::Length(3), Constraint::Min(8), Constraint::Length(4)]).areas(f.area());
    draw_header(f, app, header);
    match app.tab {
        Tab::Dashboard => dashboard(f, app, body),
        Tab::Shortcuts => shortcuts(f, app, body),
        Tab::Apps => apps(f, app, body),
        Tab::Settings => settings(f, app, body),
    }
    draw_footer(f, app, footer);

    if let Some(w) = &app.wizard {
        wizard(f, app, w);
    }
    if let Some(form) = &app.app_form {
        app_form(f, app, form);
    }
    if let Some(c) = app.confirm {
        confirm(f, app, c);
    }
    if app.help {
        help(f, app);
    }
}

// ---- éléments communs ----------------------------------------------------

/// Bouton de manette affiché comme une touche : ` R3 `.
fn cap(t: Target) -> Span<'static> {
    Span::styled(format!(" {} ", short_name(t)), th().keycap)
}

fn caps(g: GestureSpec) -> Vec<Span<'static>> {
    match g {
        GestureSpec::Single(t) | GestureSpec::Double(t) => vec![cap(t)],
        GestureSpec::Combo { hold, button } => vec![cap(hold), Span::raw(" + "), cap(button)],
    }
}

fn gesture_word(g: GestureSpec) -> &'static str {
    match g {
        GestureSpec::Single(_) => "single click",
        GestureSpec::Double(_) => "double click",
        GestureSpec::Combo { .. } => "hold first, then press",
    }
}

fn block(title: &str) -> Block<'static> {
    Block::bordered().title(Span::styled(format!(" {title} "), th().title))
}

fn muted(text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), th().muted)
}

fn service_badge(app: &App) -> Span<'static> {
    let t = th();
    let (text, color) = if app.service_check.is_some() {
        (" ● SERVICE: APPLYING… ", Color::Yellow)
    } else {
        match &app.service {
            ServiceState::Running => (" ● SERVICE ON ", Color::Green),
            ServiceState::Starting => (" ● SERVICE STARTING ", Color::Yellow),
            ServiceState::Stopped => (" ○ SERVICE OFF ", Color::Yellow),
            ServiceState::Failed => (" ✗ SERVICE FAILED ", Color::Red),
            ServiceState::NotInstalled => (" ✗ SERVICE NOT INSTALLED ", Color::Red),
            ServiceState::Unknown(_) => (" ? SERVICE ", Color::Yellow),
        }
    };
    Span::styled(text, t.badge(color))
}

fn config_badge(app: &App) -> Span<'static> {
    if app.dirty() {
        Span::styled(" ● UNSAVED CHANGES (s) ", th().badge(Color::Yellow))
    } else {
        Span::styled(" ✓ SAVED ", th().badge(Color::Green))
    }
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let outer = Block::bordered().title(Span::styled(" Controller Desktop Switcher ", t.title));
    let inner = outer.inner(area);
    f.render_widget(outer, area);
    let badges = Line::from(vec![service_badge(app), Span::raw(" "), config_badge(app)]);
    let [left, right] = Layout::horizontal([Constraint::Min(10), Constraint::Length(badges.width() as u16)]).areas(inner);
    let titles: Vec<Line> = Tab::ALL.iter().enumerate().map(|(i, tab)| Line::from(format!(" {} {} ", i + 1, tab.title()))).collect();
    let selected = Tab::ALL.iter().position(|x| *x == app.tab).unwrap_or(0);
    f.render_widget(Tabs::new(titles).select(selected).style(t.muted).highlight_style(t.badge(Color::Blue)).divider(" "), left);
    f.render_widget(Paragraph::new(badges).alignment(Alignment::Right), right);
}

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

fn notice_line(app: &App, now: Instant) -> Line<'static> {
    let t = th();
    match app.notice.as_ref().filter(|n| n.visible(now)) {
        None => Line::from(muted("Press ? for help on this tab.")),
        Some(n) => {
            let (style, symbol) = match n.level {
                Level::Pending => {
                    let i = (now.saturating_duration_since(n.at).as_millis() / 100) as usize % SPINNER.len();
                    (t.warn, SPINNER[i].to_string())
                }
                Level::Success => (t.ok, n.level.symbol().into()),
                Level::Info => (Style::new(), n.level.symbol().into()),
                Level::Warning => (t.warn, n.level.symbol().into()),
                Level::Error => (t.bad, n.level.symbol().into()),
            };
            let mut spans = vec![Span::styled(format!("{symbol} {}", n.text), style)];
            match n.level {
                Level::Success | Level::Info => spans.push(muted(format!("  · {}", n.age_text(now)))),
                Level::Warning | Level::Error => spans.push(muted("  · any key to dismiss")),
                Level::Pending => {}
            }
            Line::from(spans)
        }
    }
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let mut keys: Vec<Span> = Vec::new();
    for (i, (k, label)) in app.footer_keys().into_iter().enumerate() {
        if i > 0 {
            keys.push(Span::raw("   "));
        }
        keys.push(Span::styled(k, t.accent));
        keys.push(muted(format!(" {label}")));
    }
    f.render_widget(Paragraph::new(vec![notice_line(app, Instant::now()), Line::from(keys)]).block(Block::bordered()), area);
}

fn log_style(line: &str) -> Style {
    let t = th();
    let has = |p: &str| line.contains(p);
    if has("[FAILED]") || has("[cds FAILED]") || has("Error") {
        t.bad
    } else if has("[OK]") || has("[cds OK]") || has("[+]") {
        t.ok
    } else if has("[IGNORED]") || has("[DRY-RUN]") || has("[!]") || has("[cds !]") || has("[-]") || has("[EMERGENCY]") {
        t.warn
    } else {
        Style::new()
    }
}

// ---- onglets -------------------------------------------------------------

fn service_line(state: &ServiceState) -> Line<'static> {
    let t = th();
    let style = match state {
        ServiceState::Running => t.ok,
        ServiceState::Failed | ServiceState::NotInstalled => t.bad,
        _ => t.warn,
    };
    Line::from(vec![muted("Service    "), Span::styled(state.describe(), style)])
}

fn dashboard(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let pads = app.controllers.len().max(1) as u16;
    let shortcuts = app.config.shortcuts.len().max(1) as u16;
    let top_h = 3.max(shortcuts).min(8) + 2;
    let [top, controllers, bottom] =
        Layout::vertical([Constraint::Length(top_h), Constraint::Length(pads + 2), Constraint::Min(5)]).areas(area);

    let [status, yours] = Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(top);
    let source = if app.config_path.exists() { app.config_path.display().to_string() } else { "built-in defaults".into() };
    f.render_widget(
        Paragraph::new(vec![
            service_line(&app.service),
            Line::from(vec![muted("Hyprland   "), Span::raw(app.hyprland.clone())]),
            Line::from(vec![muted("Settings   "), Span::raw(source)]),
        ])
        .wrap(Wrap { trim: true })
        .block(block("Status")),
        status,
    );
    let lines: Vec<Line> = if app.config.shortcuts.is_empty() {
        vec![Line::from(Span::styled("No shortcut yet: add one in the Shortcuts tab.", t.warn))]
    } else {
        app.config
            .shortcuts
            .iter()
            .map(|s| {
                let mut spans = caps(s.gesture);
                spans.push(muted(format!(" {}", gesture_word(s.gesture))));
                spans.push(Span::raw("  →  "));
                spans.push(Span::styled(app.config.describe_action(&s.action), t.ok));
                Line::from(spans)
            })
            .collect()
    };
    f.render_widget(Paragraph::new(lines).block(block("Your shortcuts")), yours);

    let rows: Vec<ListItem> = if app.controllers.is_empty() {
        vec![ListItem::new(Span::styled("No controller plugged in.", t.warn))]
    } else {
        app.controllers
            .iter()
            .map(|c| {
                let mark = if c.used { Span::styled("● ", t.ok) } else { Span::styled("○ ", t.warn) };
                ListItem::new(Line::from(vec![
                    mark,
                    Span::styled(format!("{:<38}", c.name), Style::new().add_modifier(ratatui::style::Modifier::BOLD)),
                    muted(format!(" {} {:<8} ", c.vid_pid, c.node)),
                    Span::styled(c.note.clone(), if c.used { t.ok } else { t.warn }),
                ]))
            })
            .collect()
    };
    f.render_widget(List::new(rows).block(block("Controllers")), controllers);

    let [log, presses] = Layout::horizontal([Constraint::Percentage(70), Constraint::Percentage(30)]).areas(bottom);
    let height = log.height.saturating_sub(2) as usize;
    let lines: Vec<Line> = if app.journal.is_empty() {
        vec![Line::from(muted("Nothing yet. Use a shortcut on your controller and it shows up here."))]
    } else {
        app.journal.iter().rev().take(height).rev().map(|l| Line::from(Span::styled(l.clone(), log_style(l)))).collect()
    };
    f.render_widget(Paragraph::new(lines).block(block("Activity")), log);
    let height = presses.height.saturating_sub(2) as usize;
    let lines: Vec<Line> = if app.presses.is_empty() {
        vec![Line::from(muted("Press a button on a controller..."))]
    } else {
        app.presses.iter().rev().take(height).rev().map(|l| Line::from(l.clone())).collect()
    };
    f.render_widget(Paragraph::new(lines).block(block("Last buttons")), presses);
}

fn header_row(cols: &[&'static str]) -> Row<'static> {
    Row::new(cols.iter().map(|c| Cell::from(Span::styled(*c, th().title))).collect::<Vec<_>>())
}

fn shortcuts(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let [list, detail] = Layout::vertical([Constraint::Min(5), Constraint::Length(7)]).areas(area);
    if app.config.shortcuts.is_empty() {
        f.render_widget(
            Paragraph::new(Line::from(vec![Span::raw("No shortcut yet. Press "), Span::styled("a", t.accent), Span::raw(" to add one.")]))
                .block(block("Shortcuts")),
            list,
        );
    } else {
        let rows: Vec<Row> = app
            .config
            .shortcuts
            .iter()
            .map(|s| {
                Row::new(vec![
                    Cell::from(Line::from(caps(s.gesture))),
                    Cell::from(muted(gesture_word(s.gesture))),
                    Cell::from(Span::styled(app.config.describe_action(&s.action), t.ok)),
                ])
            })
            .collect();
        let table = Table::new(rows, [Constraint::Length(18), Constraint::Length(24), Constraint::Min(20)])
            .header(header_row(&["BUTTON", "GESTURE", "ACTION"]))
            .row_highlight_style(t.selected)
            .highlight_symbol("▶ ")
            .block(block("Shortcuts"));
        let mut state = TableState::default().with_selected(Some(app.shortcut_sel));
        f.render_stateful_widget(table, list, &mut state);
    }

    let (e1, e2) = app.config.emergency;
    let mut lines: Vec<Line> = Vec::new();
    if let Some(s) = app.config.shortcuts.get(app.shortcut_sel) {
        let mut head = caps(s.gesture);
        head.push(Span::raw(format!("  {}  →  ", gesture_word(s.gesture))));
        head.push(Span::styled(app.config.describe_action(&s.action), t.ok));
        lines.push(Line::from(head));
        for target in s.gesture.targets() {
            lines.push(Line::from(vec![cap(target), Span::styled(format!(" {}", target.game_exposure()), t.warn)]));
        }
        let ids = app.config.bindings();
        for issue in gestures::find_issues(&ids, Some(app.config.emergency_ids())) {
            lines.push(Line::from(Span::styled(format!("! {}", issue.message()), t.bad)));
        }
    }
    lines.push(Line::from(vec![muted("Emergency: hold "), cap(e1), Span::raw(" + "), cap(e2), muted(" to turn every shortcut off / on.")]));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }).block(block("Selected")), detail);
}

fn apps(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let [top, how] = Layout::vertical([Constraint::Min(6), Constraint::Length(5)]).areas(area);
    let [list, detail] = Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(top);

    if app.config.apps.is_empty() {
        f.render_widget(
            Paragraph::new(vec![
                Line::from("No app yet."),
                Line::from(vec![Span::raw("Open Discord, your browser... then press "), Span::styled("a", t.accent), Span::raw(" and pick its window.")]),
            ])
            .wrap(Wrap { trim: true })
            .block(block("Your apps")),
            list,
        );
        f.render_widget(Paragraph::new(Line::from(muted("Select an app to see what its shortcut does."))).block(block("Details")), detail);
    } else {
        let rows: Vec<Row> = app
            .config
            .apps
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let open = app.windows.iter().any(|w| a.matches(&w.class));
                let gestures = app.shortcuts_of_app(i);
                let shortcut = match gestures.first() {
                    Some(g) => {
                        let mut spans = caps(*g);
                        if matches!(g, GestureSpec::Double(_)) {
                            spans.push(muted(" ×2"));
                        }
                        if gestures.len() > 1 {
                            spans.push(muted(format!(" +{}", gestures.len() - 1)));
                        }
                        Line::from(spans)
                    }
                    None => Line::from(Span::styled("no shortcut yet", t.bad)),
                };
                Row::new(vec![
                    Cell::from(if open { Span::styled("●", t.ok) } else { muted("○") }),
                    Cell::from(Span::styled(a.name.clone(), t.title)),
                    Cell::from(shortcut),
                ])
            })
            .collect();
        let table = Table::new(rows, [Constraint::Length(2), Constraint::Length(16), Constraint::Min(14)])
            .header(header_row(&["", "APP", "SHORTCUT"]))
            .row_highlight_style(t.selected)
            .highlight_symbol("▶ ")
            .block(block("Your apps"));
        let mut state = TableState::default().with_selected(Some(app.app_sel.min(app.config.apps.len() - 1)));
        f.render_stateful_widget(table, list, &mut state);
        app_detail(f, app, detail);
    }

    f.render_widget(
        Paragraph::new(vec![
            Line::from(vec![Span::styled("1", t.accent), Span::raw(" Open the app, press "), Span::styled("a", t.accent), Span::raw(" here and pick its window.")]),
            Line::from(vec![
                Span::styled("2", t.accent),
                Span::raw(" In Shortcuts, press "),
                Span::styled("a", t.accent),
                Span::raw(" and choose \"show an app...\". Then "),
                Span::styled("s", t.accent),
                Span::raw(" to save."),
            ]),
            Line::from(muted("Nothing is sent to the game: Hyprland only changes which window is in front.")),
        ])
        .wrap(Wrap { trim: true })
        .block(block("How it works")),
        how,
    );
}

fn app_detail(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let i = app.app_sel.min(app.config.apps.len() - 1);
    let a = &app.config.apps[i];
    let window = app.windows.iter().find(|w| a.matches(&w.class));
    let label = |s: &str| muted(format!("{s:<9}"));
    let mut lines = vec![match window {
        Some(w) => Line::from(vec![label("Status"), Span::styled("● open", t.ok), muted(format!("  (workspace {})", w.workspace))]),
        None => Line::from(vec![label("Status"), Span::styled("○ not open", t.warn)]),
    }];
    let gestures = app.shortcuts_of_app(i);
    if gestures.is_empty() {
        lines.push(Line::from(vec![label("Shortcut"), Span::styled("none: add one in Shortcuts (\"show an app...\")", t.bad)]));
    } else {
        for g in gestures {
            let mut spans = vec![label("Shortcut")];
            spans.extend(caps(g));
            spans.push(muted(format!(" {}", gesture_word(g))));
            lines.push(Line::from(spans));
        }
    }
    lines.push(Line::from(vec![label("Press"), Span::styled(format!("brings {} to the front", a.name), t.ok)]));
    let again = match a.if_focused {
        config::IfFocused::Back => "back to the game",
        config::IfFocused::Stay => "stays on it",
    };
    lines.push(Line::from(vec![label("Again"), Span::styled(again, t.ok), muted("  (f to change)")]));
    lines.push(match &a.launch {
        Some(cmd) => Line::from(vec![label("Closed?"), Span::raw(format!("starts {cmd}"))]),
        None => Line::from(vec![label("Closed?"), Span::styled("nothing happens (l to set a command)", t.warn)]),
    });
    lines.push(Line::from(vec![label("Window"), muted(format!("class \"{}\"", a.class))]));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }).block(block(&a.name)), area);
}

fn settings(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let [list, detail] = Layout::vertical([Constraint::Length(crate::app::SETTINGS_COUNT as u16 + 2), Constraint::Min(3)]).areas(area);
    let rows: Vec<ListItem> = app
        .setting_rows()
        .iter()
        .enumerate()
        .map(|(i, (label, value))| {
            let selected = i == app.setting_sel;
            let marker = if selected { Span::styled("▶ ", t.accent) } else { Span::raw("  ") };
            let value = if selected && app.setting_edit {
                Span::styled(format!(" ◀ {value} ▶ "), t.keycap)
            } else if selected {
                Span::styled(value.clone(), t.accent)
            } else {
                Span::raw(value.clone())
            };
            let label = if selected { Span::styled(format!("{label:<38}"), t.accent) } else { Span::raw(format!("{label:<38}")) };
            ListItem::new(Line::from(vec![marker, label, value]))
        })
        .collect();
    f.render_widget(List::new(rows).block(block("Settings")), list);
    let hint = if app.setting_edit {
        Line::from(vec![Span::styled("←/→", t.accent), muted(" change the value   "), Span::styled("Enter", t.accent), muted(" done")])
    } else {
        Line::from(vec![Span::styled("Enter", t.accent), muted(" to change this setting")])
    };
    f.render_widget(
        Paragraph::new(vec![Line::from(setting_help(app.setting_sel)), Line::from(""), hint]).wrap(Wrap { trim: true }).block(block("About this setting")),
        detail,
    );
}

// ---- fenêtres surgissantes ----------------------------------------------------

fn popup_area(area: Rect, width: u16, height: u16) -> Rect {
    let [v] = Layout::vertical([Constraint::Length(height.min(area.height))]).flex(Flex::Center).areas(area);
    let [h] = Layout::horizontal([Constraint::Length(width.min(area.width))]).flex(Flex::Center).areas(v);
    h
}

fn popup(f: &mut Frame, title: &str, border: Style, lines: Vec<Line<'static>>, width: u16) {
    let area = popup_area(f.area(), width, lines.len() as u16 + 2);
    f.render_widget(Clear, area);
    f.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(Block::bordered().title(Span::styled(format!(" {title} "), border)).border_style(border)),
        area,
    );
}

fn choices(options: &[String], sel: usize) -> Vec<Line<'static>> {
    let t = th();
    options
        .iter()
        .enumerate()
        .map(|(i, o)| if i == sel { Line::from(Span::styled(format!(" ▶ {o} "), t.selected)) } else { Line::from(format!("   {o}")) })
        .collect()
}

fn owned(options: &[&str]) -> Vec<String> {
    options.iter().map(|s| s.to_string()).collect()
}

fn gesture_line(g: GestureSpec) -> Line<'static> {
    let mut spans = vec![muted("Gesture  ")];
    spans.extend(caps(g));
    spans.push(Span::raw(format!("  {}", gesture_word(g))));
    Line::from(spans)
}

fn wizard(f: &mut Frame, app: &App, w: &Wizard) {
    let t = th();
    let mut lines: Vec<Line> = Vec::new();
    match w {
        Wizard::Button => {
            lines.push(Line::from(Span::styled("Press the button you want to use", t.title)));
            lines.push(Line::from("on your controller."));
        }
        Wizard::Gesture { button, sel } => {
            lines.push(Line::from(vec![muted("Button   "), cap(*button)]));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled("How do you press it?", t.title)));
            lines.extend(choices(&owned(&GESTURE_CHOICES), *sel));
        }
        Wizard::Hold { button } => {
            lines.push(Line::from(vec![muted("Combo with "), cap(*button)]));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled("Now press the button to HOLD first", t.title)));
            lines.push(Line::from(muted("(for example View).")));
        }
        Wizard::Action { gesture, sel } => {
            lines.push(gesture_line(*gesture));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled("What should it do?", t.title)));
            lines.extend(choices(&owned(&ACTION_CHOICES), *sel));
        }
        Wizard::Number { gesture, digits } => {
            lines.push(gesture_line(*gesture));
            lines.push(Line::from(""));
            lines.push(Line::from(vec![Span::styled("Workspace number (1-99): ", t.title), Span::styled(format!("{digits}_"), t.accent)]));
        }
        Wizard::App { gesture, sel } => {
            lines.push(gesture_line(*gesture));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled("Which app?", t.title)));
            let names: Vec<String> = app.config.apps.iter().map(|a| a.name.clone()).collect();
            lines.extend(choices(&names, *sel));
        }
    }
    popup(f, "Add a shortcut", t.accent, lines, 62);
}

fn app_form(f: &mut Frame, app: &App, form: &AppForm) {
    let t = th();
    let mut lines: Vec<Line> = Vec::new();
    let title = match form {
        AppForm::Pick { choices: list, sel } => {
            lines.push(Line::from(Span::styled("Pick the window of the app to add:", t.title)));
            lines.push(Line::from(""));
            let labels: Vec<String> = list
                .iter()
                .filter_map(|&i| app.windows.get(i))
                .map(|w| format!("{:<24} {}", w.class, w.title.chars().take(34).collect::<String>()))
                .collect();
            lines.extend(choices(&labels, *sel));
            "Add an app"
        }
        AppForm::Edit { index, field, text } => {
            let name = app.config.apps.get(*index).map(|a| a.name.clone()).unwrap_or_default();
            match field {
                Field::Name => lines.push(Line::from(Span::styled(format!("New name for {name}:"), t.title))),
                Field::Launch => {
                    lines.push(Line::from(Span::styled(format!("Command that starts {name} when it is closed"), t.title)));
                    lines.push(Line::from(muted("(empty = never start it)")));
                }
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(format!("{text}_"), t.accent)));
            match field {
                Field::Name => "Rename",
                Field::Launch => "Launch command",
            }
        }
    };
    popup(f, title, t.accent, lines, 72);
}

fn confirm(f: &mut Frame, app: &App, c: Confirm) {
    let t = th();
    let question = app.confirm_question();
    let (title, border, lines) = match c {
        Confirm::Quit => (
            "Quit",
            t.warn,
            vec![
                Line::from(Span::styled(question, t.title)),
                Line::from(""),
                Line::from(vec![Span::styled("s", t.accent), Span::raw(" save and quit   "), Span::styled("q", t.accent), Span::raw(" quit without saving   "), Span::styled("Esc", t.accent), Span::raw(" stay")]),
            ],
        ),
        _ => (
            "Delete",
            t.bad,
            vec![
                Line::from(Span::styled(question, t.title)),
                Line::from(""),
                Line::from(vec![Span::styled("y", t.accent), Span::raw(" delete   "), Span::styled("n", t.accent), Span::raw(" keep")]),
            ],
        ),
    };
    popup(f, title, border, lines, 66);
}

fn help(f: &mut Frame, app: &App) {
    let t = th();
    let mut lines: Vec<Line> = vec![Line::from(Span::styled(format!("{} tab", app.tab.title()), t.title)), Line::from("")];
    for (k, text) in app.help_lines() {
        if k.is_empty() {
            lines.push(Line::from(muted(text)));
        } else {
            lines.push(Line::from(vec![Span::styled(format!("{k:<12}"), t.accent), Span::raw(text)]));
        }
    }
    popup(f, "Help", t.accent, lines, 96);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{ControllerRow, Key, OpenWindow};
    use config::Config;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn render(app: &App) -> ratatui::buffer::Buffer {
        let mut term = Terminal::new(TestBackend::new(110, 32)).unwrap();
        term.draw(|f| draw(f, app)).unwrap();
        term.backend().buffer().clone()
    }

    fn screen(app: &App) -> String {
        let buf = render(app);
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

    fn discord() -> OpenWindow {
        OpenWindow { class: "discord".into(), title: "Friends - Discord".into(), workspace: "2".into(), launch: Some("/opt/discord/Discord".into()) }
    }

    #[test]
    fn dashboard_shows_badges_shortcuts_and_activity() {
        let s = screen(&app());
        for needle in ["SERVICE ON", "SAVED", "Your shortcuts", " R3 ", "next workspace", "v0.56.2", "built-in defaults", "Xbox Series", "Activity", "Last buttons"] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
    }

    #[test]
    fn never_dark_gray() {
        let mut a = app();
        for tab in ['1', '2', '3', '4'] {
            a.on_key(Key::Char(tab));
            let buf = render(&a);
            assert!(buf.content.iter().all(|c| c.fg != Color::DarkGray && c.bg != Color::DarkGray), "dark gray on tab {tab}");
        }
    }

    #[test]
    fn shortcuts_table_and_detail() {
        let mut a = app();
        a.on_key(Key::Char('2'));
        let s = screen(&a);
        for needle in ["BUTTON", "GESTURE", "ACTION", "double click", "previous workspace", "the game ALSO receives", "Emergency: hold"] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
    }

    #[test]
    fn wizard_popup_and_unsaved_badge() {
        let mut a = app();
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('a'));
        assert!(screen(&a).contains("Press the button you want to use"));
        a.on_press(Target::Key(0x130), "Xbox");
        assert!(screen(&a).contains("How do you press it?"));
        a.on_key(Key::Enter);
        a.on_key(Key::Enter);
        let s = screen(&a);
        assert!(s.contains("UNSAVED CHANGES"), "{s}");
        assert!(s.contains("Shortcut added"), "{s}");
    }

    #[test]
    fn apps_tab_table_detail_and_popups() {
        let mut a = app();
        a.on_key(Key::Char('3'));
        assert!(screen(&a).contains("No app yet"));
        a.windows = vec![discord()];
        a.on_key(Key::Char('a'));
        let s = screen(&a);
        assert!(s.contains("Add an app") && s.contains("Friends - Discord"), "{s}");
        a.on_key(Key::Enter);
        let s = screen(&a);
        for needle in ["APP", "SHORTCUT", "no shortcut yet", "● open", "workspace 2", "back to the game", "starts /opt/discord/Discord"] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
        a.on_key(Key::Char('d'));
        assert!(screen(&a).contains("Delete Discord?"));
        a.on_key(Key::Char('n'));
        a.on_key(Key::Char('l'));
        assert!(screen(&a).contains("Launch command"));
    }

    #[test]
    fn settings_edit_mode_and_help() {
        let mut a = app();
        a.on_key(Key::Char('4'));
        let s = screen(&a);
        assert!(s.contains("Double-click delay") && s.contains("300 ms") && s.contains("Maximum time between"), "{s}");
        a.on_key(Key::Enter);
        assert!(screen(&a).contains("◀ 300 ms ▶"));
        a.on_key(Key::Enter);
        a.on_key(Key::Char('?'));
        let s = screen(&a);
        assert!(s.contains("Help") && s.contains("Settings tab"), "{s}");
    }

    #[test]
    fn errors_show_how_to_dismiss() {
        let mut a = app();
        a.notify(Level::Error, "Not saved: disk full");
        let s = screen(&a);
        assert!(s.contains("✗ Not saved: disk full") && s.contains("any key to dismiss"), "{s}");
    }
}

#[cfg(test)]
mod preview {
    // Aperçu visuel : cargo test -p cds-tui preview -- --ignored --nocapture
    use super::*;
    use crate::app::{ControllerRow, Key, OpenWindow};
    use config::Config;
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
        a.push_journal("[+] controller connected (read-only): Microsoft Xbox Series S|X Controller".into());
        a.push_journal("[OK]      double click BTN_THUMBR (Xbox) → next workspace: workspace 22 → 23 (4 ms)".into());
        a.push_journal("[IGNORED] double click BTN_THUMBR (Xbox): cooldown".into());
        show(&a);
        a.on_key(Key::Char('3'));
        a.windows = vec![
            OpenWindow { class: "discord".into(), title: "Friends - Discord".into(), workspace: "2".into(), launch: Some("/opt/discord/Discord".into()) },
            OpenWindow { class: "firefox".into(), title: "Mozilla Firefox".into(), workspace: "3".into(), launch: Some("/usr/lib/firefox/firefox".into()) },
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
        a.on_key(Key::Char('3'));
        show(&a);
        a.on_key(Key::Char('d'));
        show(&a);
        a.on_key(Key::Char('n'));
        a.on_key(Key::Char('4'));
        a.on_key(Key::Enter);
        show(&a);
        a.on_key(Key::Esc);
        a.on_key(Key::Char('?'));
        show(&a);
    }
}
