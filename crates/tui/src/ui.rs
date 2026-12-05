//! Affichage (ratatui). Aucune logique ici : tout vient de `App`.
//!
//! Couleurs : uniquement par `theme` (sens fixe : bleu = sélection et touches,
//! jaune plein = bouton de manette, vert = OK, rouge = problème, gris clair =
//! secondaire). Chaque couleur d'état est doublée d'un texte ou d'un symbole.

use std::time::Instant;

use config::{GestureSpec, Target};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;

use crate::app::{gesture_meaning, gesture_notation, App, AppForm, Confirm, Field, Key, ServiceState, Tab, Wizard, GESTURE_CHOICES};
use crate::fonts::Shape;
use crate::notify::Level;
use crate::settings::{Kind, Setting};
use crate::theme::{self, Badge};
#[allow(unused_imports)]
use crate::widgets::*;

/// En dessous de cette largeur, le détail passe sous la liste au lieu d'être à côté.
const NARROW: u16 = 110;

/// Liste et détail : côte à côte si la place le permet, sinon l'un sous l'autre.
fn list_and_detail(area: Rect, detail_height: u16) -> (Rect, Rect) {
    if area.width < NARROW {
        let [list, detail] = Layout::vertical([Constraint::Min(5), Constraint::Length(detail_height)]).areas(area);
        (list, detail)
    } else {
        let [list, detail] = Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).areas(area);
        (list, detail)
    }
}

pub fn draw(f: &mut Frame, app: &App) {
    let look = app.look();
    theme::set(look);
    clear_hits();
    draw_frame(f, app);
    if look.shape == Shape::Ascii {
        ascii_pass(f.buffer_mut());
    }
}

fn draw_frame(f: &mut Frame, app: &App) {
    // Toute la fenêtre du terminal, avec une petite marge sur les côtés.
    let full = f.area();
    let margin = if full.width >= 80 { 1 } else { 0 };
    let frame = Rect { x: full.x + margin, width: full.width - 2 * margin, ..full };
    let [header, body, footer] = Layout::vertical([Constraint::Length(4), Constraint::Min(8), Constraint::Length(6)]).areas(frame);
    draw_header(f, app, header);
    match app.tab {
        Tab::Dashboard => dashboard(f, app, body),
        Tab::Shortcuts => shortcuts(f, app, body),
        Tab::Apps => apps(f, app, body),
        Tab::Settings => settings(f, app, body),
    }
    draw_footer(f, app, footer);

    let over = frame;
    if let Some(w) = &app.wizard {
        wizard(f, over, app, w);
    }
    if let Some(form) = &app.app_form {
        app_form(f, over, app, form);
    }
    if let Some(c) = app.confirm {
        confirm(f, over, app, c);
    }
    if app.help {
        help(f, over, app);
    }
}

// ---- éléments communs ----------------------------------------------------

fn service_badge(app: &App) -> Vec<Span<'static>> {
    let t = th();
    let (text, kind) = if app.service_check.is_some() {
        ("● SERVICE: APPLYING…", Badge::Warn)
    } else {
        match &app.service {
            ServiceState::Running => ("● SERVICE ON", Badge::Ok),
            ServiceState::Starting => ("● SERVICE STARTING", Badge::Warn),
            ServiceState::Stopped => ("○ SERVICE OFF", Badge::Warn),
            ServiceState::Failed => ("✗ SERVICE FAILED", Badge::Bad),
            ServiceState::NotInstalled => ("✗ SERVICE NOT INSTALLED", Badge::Bad),
            ServiceState::Unknown(_) => ("? SERVICE", Badge::Warn),
        }
    };
    pill(text, t.badge(kind))
}

fn config_badge(app: &App) -> Vec<Span<'static>> {
    if app.dirty() && app.autosave() && app.editing() {
        // L'enregistrement automatique attend la fin de la saisie.
        pill("● EDITING", th().badge(Badge::Accent))
    } else if app.dirty() && app.autosave() {
        pill("● SAVING…", th().badge(Badge::Accent))
    } else if app.dirty() {
        pill("● UNSAVED CHANGES (s)", th().badge(Badge::Warn))
    } else {
        pill("✓ SAVED", th().badge(Badge::Ok))
    }
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    // Nom de l'application, puis onglets et badges, puis un trait fin.
    let rule = Block::default().borders(Borders::BOTTOM).border_style(t.border);
    let inner = rule.inner(area);
    f.render_widget(rule, area);
    // Nom et version, puis une ligne d'espace avant les onglets.
    let [name_row, _, tabs_row] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Length(1)]).areas(inner);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" Controller Desktop Switcher", t.title),
            muted(format!("  v{}", env!("CARGO_PKG_VERSION"))),
        ])),
        name_row,
    );
    let mut badges = service_badge(app);
    badges.push(Span::raw("  "));
    badges.extend(config_badge(app));
    let badges = Line::from(badges);
    let [left, right] = Layout::horizontal([Constraint::Min(10), Constraint::Length(badges.width() as u16 + 1)]).areas(tabs_row);
    // Onglets : l'actif en pastille bleue, les autres en gris clair.
    let mut tabs = vec![Span::raw(" ")];
    for (i, tab) in Tab::ALL.iter().enumerate() {
        let label = format!("{} {}", i + 1, tab.title());
        let x = left.x + spans_width(&tabs) as u16;
        let part = if *tab == app.tab { pill(label, t.badge(Badge::Accent)) } else { vec![muted(format!(" {label} "))] };
        // Un clic sur l'onglet fait comme sa touche 1 à 4.
        let key = char::from_digit(i as u32 + 1, 10).unwrap_or('1');
        hit(Rect { x, y: left.y, width: spans_width(&part) as u16, height: 1 }, Click::Key(Key::Char(key)));
        tabs.extend(part);
        tabs.push(Span::raw("  "));
    }
    f.render_widget(Paragraph::new(Line::from(tabs)), left);
    f.render_widget(Paragraph::new(badges).alignment(Alignment::Right), right);
}

/// Notification : bande sombre avec une barre de couleur à gauche (comme la maquette).
fn draw_toast(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let now = Instant::now();
    let [_, middle, _] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Length(1)]).areas(area);
    let Some(n) = app.notice.as_ref().filter(|n| n.visible(now)) else {
        // Rien à signaler : ligne vide (l'aide est déjà dans la barre de commandes).
        return;
    };
    let (style, symbol) = match n.level {
        Level::Pending => {
            let frames = g().spinner;
            let i = (now.saturating_duration_since(n.at).as_millis() / 100) as usize % frames.len();
            (t.warn, frames[i].to_string())
        }
        Level::Success => (t.ok, n.level.symbol().into()),
        Level::Info => (t.accent, n.level.symbol().into()),
        Level::Warning => (t.warn, n.level.symbol().into()),
        Level::Error => (t.bad, n.level.symbol().into()),
    };
    let bg = t.toast.bg;
    let on = |s: Style| match bg {
        Some(c) => s.bg(c),
        None => s,
    };
    // Bande pleine largeur sur trois lignes, barre de couleur à gauche, texte au milieu.
    let bar = g().bar;
    f.render_widget(Paragraph::new(vec![Line::from(Span::styled(bar, on(style))); 3]).style(on(Style::new())), area);
    let mut spans = vec![
        Span::styled(bar, on(style)),
        Span::styled(format!("  {symbol}  {}", n.text), on(style.add_modifier(ratatui::style::Modifier::BOLD))),
    ];
    match n.level {
        Level::Success | Level::Info => spans.push(Span::styled(format!("   · {}", n.age_text(now)), on(t.muted))),
        Level::Warning | Level::Error => spans.push(Span::styled("   · any key to dismiss", on(t.muted))),
        Level::Pending => {}
    }
    f.render_widget(Paragraph::new(Line::from(spans)).style(on(Style::new())), middle);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let [_, toast, _, keys_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(3), Constraint::Length(1), Constraint::Length(1)]).areas(area);
    draw_toast(f, app, toast);
    let bar = command_bar_at(&app.footer_keys(), &app.global_keys(), keys_area);
    f.render_widget(Paragraph::new(bar), keys_area);
}

/// Ligne du journal : horodatage en gris, étiquette colorée, reste en couleur normale.
fn log_line(line: &str) -> Line<'static> {
    let t = th();
    let (stamp, rest) = match line.strip_prefix('[').and_then(|r| r.split_once(" s] ")) {
        Some((time, rest)) => (format!("{:>6} s  ", time.trim()), rest),
        None => (String::new(), line),
    };
    let rest = rest.trim_start();
    let tags: [(&str, Style); 11] = [
        ("[cds FAILED]", t.bad),
        ("[cds OK]", t.ok),
        ("[cds !]", t.warn),
        ("[FAILED]", t.bad),
        ("[OK]", t.ok),
        ("[IGNORED]", t.warn),
        ("[DRY-RUN]", t.warn),
        ("[EMERGENCY]", t.bad),
        ("[+]", t.ok),
        ("[-]", t.warn),
        ("[!]", t.warn),
    ];
    let mut spans = vec![muted(stamp)];
    match tags.iter().find(|(tag, _)| rest.starts_with(tag)) {
        Some((tag, style)) => {
            let label = tag.trim_start_matches('[').trim_end_matches(']').trim_start_matches("cds ");
            spans.push(Span::styled(format!("{label:<8}"), *style));
            spans.push(Span::raw(crate::app::friendly_codes(rest[tag.len()..].trim_start())));
        }
        None => spans.push(muted(crate::app::friendly_codes(rest))),
    }
    Line::from(spans)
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
    let top_h = 3.max(shortcuts).min(10) + 2;
    let [top, controllers, bottom] =
        Layout::vertical([Constraint::Length(top_h), Constraint::Length(pads + 2), Constraint::Min(5)]).areas(area);

    let [status, yours] = Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(top);
    let source = if app.config_path.exists() { app.config_path.display().to_string() } else { "built-in defaults".into() };
    f.render_widget(
        Paragraph::new(vec![
            service_line(&app.service),
            Line::from(vec![muted(if app.windows_mode { "System     " } else { "Hyprland   " }), Span::raw(app.hyprland.clone())]),
            Line::from(vec![muted("Settings   "), Span::raw(source)]),
        ])
        .wrap(Wrap { trim: true })
        .block(block("Status")),
        status,
    );
    let lines: Vec<Line> = if app.config.shortcuts.is_empty() {
        vec![Line::from(Span::styled("No shortcut yet: add one in the Shortcuts tab.", t.warn))]
    } else {
        let items: Vec<ShortcutItem> = app
            .config
            .shortcuts
            .iter()
            .map(|s| {
                let active = app.config.is_active(s) && !app.unavailable_here(&s.action);
                let action = if active {
                    vec![Span::styled(app.config.describe_action(&s.action), t.ok)]
                } else {
                    vec![
                        Span::styled(app.config.describe_action(&s.action), off_style()),
                        muted(if app.unavailable_here(&s.action) { "  (Linux only)" } else { "  (off)" }),
                    ]
                };
                ShortcutItem { gesture: s.gesture, active, action: Some(action) }
            })
            .collect();
        let mut lines = Vec::new();
        for row in shortcut_rows(&items) {
            lines.push(Line::from(row));
        }
        lines
    };
    f.render_widget(Paragraph::new(lines).block(block("Your shortcuts")), yours);

    let rows: Vec<ListItem> = if app.controllers.is_empty() {
        vec![ListItem::new(Span::styled("No controller plugged in.", t.warn))]
    } else {
        app.controllers
            .iter()
            .map(|c| {
                let mark = if c.used { Span::styled(format!("{} ", g().on), t.ok) } else { Span::styled(format!("{} ", g().off), t.warn) };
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
        app.journal.iter().rev().take(height).rev().map(|l| log_line(l)).collect()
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

fn shortcuts(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let (list, detail) = list_and_detail(area, 9);
    if app.config.shortcuts.is_empty() {
        f.render_widget(
            Paragraph::new(Line::from(vec![Span::raw("No shortcut yet. Press "), Span::styled("a", t.accent), Span::raw(" to add one.")]))
                .block(focus_block("Shortcuts")),
            list,
        );
    } else {
        let rows: Vec<Row> = app
            .config
            .shortcuts
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let active = app.config.is_active(s) && !app.unavailable_here(&s.action);
                let action = Span::styled(app.config.describe_action(&s.action), if active { t.ok } else { off_style() });
                Row::new(vec![
                    Cell::from(state_cell(s.enabled)),
                    Cell::from(Line::from(gesture_keys(s.gesture, false, active))),
                    Cell::from(muted(gesture_meaning(s.gesture))),
                    Cell::from(action),
                ])
                .style(if i == app.shortcut_sel { t.selected } else { Style::new() })
            })
            .collect();
        // Colonnes à la largeur du plus long geste : rien n'est coupé, rien n'est trop large.
        let keys_w = app.config.shortcuts.iter().map(|s| gesture_notation(s.gesture).chars().count()).max().unwrap_or(0).max(6) as u16;
        let meaning_w = app.config.shortcuts.iter().map(|s| gesture_meaning(s.gesture).chars().count()).max().unwrap_or(0).max(7) as u16;
        let table = Table::new(
            rows,
            [Constraint::Length(5), Constraint::Length(keys_w + 3), Constraint::Length(meaning_w + 3), Constraint::Min(16)],
        )
        .header(header_row(&["", "BUTTON", "GESTURE", "ACTION"]))
        .highlight_symbol(highlight_symbol())
        .block(focus_block("Shortcuts"));
        let mut state = TableState::default().with_selected(Some(app.shortcut_sel));
        f.render_stateful_widget(table, list, &mut state);
        table_rows_clickable(list, state.offset(), app.config.shortcuts.len(), crate::widgets::List::Shortcuts);
    }

    let (e1, e2) = app.config.emergency;
    let label = |s: &str| label(s, 11);
    let mut lines: Vec<Line> = Vec::new();
    if let Some(s) = app.config.shortcuts.get(app.shortcut_sel) {
        lines.push(Line::from(
            [
                vec![label("State"), if s.enabled { Span::styled("on", t.ok) } else { Span::styled("off", t.warn) }],
                hint("e", if s.enabled { "to disable" } else { "to enable" }),
            ]
            .concat(),
        ));
        let mut press = vec![label("Press")];
        press.extend(gesture_keys(s.gesture, true, true));
        press.push(muted(format!("  {}", gesture_meaning(s.gesture))));
        lines.push(Line::from(press));
        lines.push(Line::from(vec![label("Does"), Span::styled(app.config.describe_action(&s.action), t.ok)]));
        let shared: Vec<Target> = s.gesture.targets().into_iter().filter(|x| x.game_exposure().contains("ALSO")).collect();
        let mut game = vec![label("Game")];
        if shared.is_empty() {
            game.push(Span::styled("rarely uses this button", t.ok));
        } else {
            game.push(Span::styled("also receives ", t.warn));
            for (i, x) in shared.iter().enumerate() {
                if i > 0 {
                    game.push(Span::raw("  "));
                }
                game.extend(cap(*x));
            }
        }
        lines.push(Line::from(game));
        // Seulement les conflits de CE raccourci.
        let issues = app.conflicts_of(app.shortcut_sel);
        if issues.is_empty() {
            lines.push(Line::from(vec![label("Conflicts"), Span::styled("none", t.ok)]));
        }
        for issue in issues {
            lines.push(Line::from(vec![label("Conflict"), Span::styled(issue, t.bad)]));
        }
        lines.push(Line::from(""));
    }
    let mut emergency = vec![label("Emergency"), muted("hold ")];
    emergency.extend(cap(e1));
    emergency.push(Span::raw(" + "));
    emergency.extend(cap(e2));
    emergency.push(muted(format!(" for {:.1} s: every shortcut off / on", app.config.engine.emergency_hold_ms as f64 / 1000.0)));
    lines.push(Line::from(emergency));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }).block(block("Selected shortcut")), detail);
}

fn apps(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let [top, how] = Layout::vertical([Constraint::Min(8), Constraint::Length(5)]).areas(area);
    let (list, detail) = list_and_detail(top, 9);

    if app.config.apps.is_empty() {
        f.render_widget(
            Paragraph::new(vec![
                Line::from("No app yet."),
                Line::from(vec![
                    Span::raw("Open Discord, your browser... then press "),
                    Span::styled("a", t.accent),
                    Span::raw(" and pick its window."),
                ]),
            ])
            .wrap(Wrap { trim: true })
            .block(focus_block("Your apps")),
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
                        let mut spans = gesture_keys(*g, false, a.enabled);
                        if gestures.len() > 1 {
                            // « +2 » seul se lirait comme un troisième bouton du combo.
                            spans.push(muted(format!("   and {} more", gestures.len() - 1)));
                        }
                        Line::from(spans)
                    }
                    None => Line::from(Span::styled("no shortcut yet", t.bad)),
                };
                let name = if a.enabled { Span::styled(a.name.clone(), t.title) } else { Span::styled(a.name.clone(), off_style()) };
                Row::new(vec![
                    Cell::from(state_cell(a.enabled)),
                    Cell::from(if open { Span::styled("●", t.ok) } else { muted("○") }),
                    Cell::from(name),
                    Cell::from(shortcut),
                ])
                .style(if i == app.app_sel { t.selected } else { Style::new() })
            })
            .collect();
        let table = Table::new(rows, [Constraint::Length(5), Constraint::Length(2), Constraint::Length(16), Constraint::Min(14)])
            .header(header_row(&["", "", "APP", "SHORTCUTS"]))
            .highlight_symbol(highlight_symbol())
            .block(focus_block("Your apps"));
        let mut state = TableState::default().with_selected(Some(app.app_sel.min(app.config.apps.len() - 1)));
        f.render_stateful_widget(table, list, &mut state);
        table_rows_clickable(list, state.offset(), app.config.apps.len(), crate::widgets::List::Apps);
        app_detail(f, app, detail);
    }

    f.render_widget(
        Paragraph::new(vec![
            Line::from(vec![
                Span::styled("1", t.accent),
                Span::raw(" Open the app, press "),
                Span::styled("a", t.accent),
                Span::raw(" here and pick its window."),
            ]),
            Line::from({
                let mut step = vec![
                    Span::styled("2", t.accent),
                    Span::raw(" Select it, press "),
                    Span::styled("Enter", t.accent),
                    Span::raw(", then the controller button you want."),
                ];
                if !app.autosave() {
                    step.extend([Span::raw(" "), Span::styled("s", t.accent), Span::raw(" to save.")]);
                }
                step
            }),
            Line::from(muted(if app.windows_mode {
                "Nothing is sent to the game: Windows only changes which window is in front."
            } else {
                "Nothing is sent to the game: Hyprland only changes which window is in front."
            })),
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
    let label = |s: &str| label(s, 15);
    let mut lines = vec![Line::from(
        [
            vec![label("State"), if a.enabled { Span::styled("on", t.ok) } else { Span::styled("off: its shortcuts do nothing", t.warn) }],
            hint("e", if a.enabled { "to disable" } else { "to enable" }),
        ]
        .concat(),
    )];
    lines.push(match window {
        Some(w) if w.workspace.is_empty() => Line::from(vec![label("Status"), status(true, "open")]),
        Some(w) => Line::from(vec![label("Status"), status(true, "open"), muted(format!("  (workspace {})", w.workspace))]),
        None => Line::from(vec![label("Status"), status(false, "not open")]),
    });
    lines.push(Line::from(vec![label("Window"), muted(format!("class \"{}\"", a.class))]));

    // Raccourcis : une section, une ligne par raccourci, colonnes alignées.
    let heading = |text: &str| Span::styled(text.to_string(), t.title);
    lines.push(Line::from(""));
    let mine = app.app_shortcuts(i);
    if mine.is_empty() {
        lines.push(Line::from(heading("Shortcuts")));
        lines.push(Line::from([vec![Span::raw("  "), Span::styled("none yet", t.bad)], hint("Enter", "to add one")].concat()));
    } else {
        let mut head =
            [vec![heading("Shortcuts")], hint("Enter", "to add,"), vec![Span::styled(" x", t.accent), muted(" to remove")]].concat();
        if mine.len() > 1 {
            head.push(muted(format!("  ({})", mine.len())));
        }
        lines.push(Line::from(head));
        let items: Vec<ShortcutItem> = mine
            .iter()
            .map(|&k| {
                let s = &app.config.shortcuts[k];
                ShortcutItem { gesture: s.gesture, active: app.config.is_active(s), action: None }
            })
            .collect();
        for row in shortcut_rows(&items) {
            lines.push(Line::from([vec![Span::raw("  ")], row].concat()));
        }
    }

    // Comportement : ce que fait le raccourci, puis les cas particuliers.
    let label = |s: &str| crate::widgets::label(&format!("  {s}"), 17);
    lines.push(Line::from(""));
    lines.push(Line::from(heading("Behavior")));
    lines.push(Line::from(vec![label("Shortcut"), Span::styled(format!("brings {} to the front", a.name), t.ok)]));
    let again = match a.if_focused {
        config::IfFocused::Back => "goes back to the game",
        config::IfFocused::Stay => "stays on the app",
    };
    lines.push(Line::from([vec![label("Pressed again"), Span::styled(again, t.ok)], hint("f", "to change")].concat()));
    lines.push(match &a.launch {
        Some(cmd) => {
            // La commande d'abord : l'indication « l to change » n'est ajoutée que si elle tient
            // sur la ligne (la barre du bas a toujours « l change if closed »).
            let mut spans = vec![label("If closed"), Span::raw(format!("starts {cmd}"))];
            if 4 + 17 + 7 + cmd.chars().count() + 15 <= area.width as usize {
                spans.extend(hint("l", "to change"));
            }
            Line::from(spans)
        }
        None => Line::from([vec![label("If closed"), Span::styled("nothing happens", t.warn)], hint("l", "to set a command")].concat()),
    });
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(block(&a.name)), area);
}

fn settings(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let list = app.settings();
    let current = app.current_setting();
    let (list_area, detail_area) = list_and_detail(area, 15);

    // Liste : un titre par section, une ligne par réglage, la valeur mise en avant.
    let label_width = list.iter().map(|s| s.title().len()).max().unwrap_or(0) + 3;
    let mut items: Vec<ListItem> = Vec::new();
    // Pour les clics : quel réglage est sur chaque ligne (les titres et les blancs : aucun).
    let mut item_setting: Vec<Option<usize>> = Vec::new();
    let mut selected_item = 0;
    let mut last_section = None;
    for &s in &list {
        if last_section != Some(s.section()) {
            if last_section.is_some() {
                items.push(ListItem::new(Line::from("")));
                item_setting.push(None);
            }
            items.push(ListItem::new(Line::from(Span::styled(s.section().title(), t.title))));
            item_setting.push(None);
            last_section = Some(s.section());
        }
        let selected = s == current;
        if selected {
            selected_item = items.len();
        }
        let marker = cursor(selected);
        let label = format!("{:<label_width$}", s.title());
        let label = if selected { Span::styled(label, t.accent.add_modifier(Modifier::BOLD)) } else { Span::raw(label) };
        let value = app.setting_value(s);
        let value = if selected && app.setting_edit {
            Span::styled(format!(" ◀ {value} ▶ "), t.keycap)
        } else if s.kind() == Kind::Info {
            muted(value)
        } else {
            Span::styled(value, t.accent)
        };
        items.push(ListItem::new(Line::from(vec![Span::raw(" "), marker, label, value])));
        item_setting.push(list.iter().position(|x| *x == s));
    }
    let mut state = ListState::default().with_selected(Some(selected_item));
    f.render_stateful_widget(List::new(items).block(focus_block("Settings")), list_area, &mut state);
    let inner = focus_block("").inner(list_area);
    for (n, which) in item_setting.iter().enumerate().skip(state.offset()) {
        let y = inner.y + (n - state.offset()) as u16;
        if y >= inner.bottom() {
            break;
        }
        if let Some(i) = which {
            hit(row(inner, y), Click::Row(crate::widgets::List::Settings, *i));
        }
    }

    // Détail : titre, une phrase, puis chaque possibilité sur sa ligne.
    // Résumé coupé à l'avance : la position de chaque choix est connue (pour les clics).
    let mut lines = vec![Line::from(Span::styled(current.title(), t.title))];
    lines.extend(wrap_words(current.summary(), content_width(detail_area)).into_iter().map(Line::from));
    lines.push(Line::from(""));
    let mut choice_lines: Vec<(usize, usize)> = Vec::new();
    match current.kind() {
        Kind::Choices(choices) => {
            let now = current.choice_index(&app.config);
            let width = choices.iter().map(|c| c.label.len()).max().unwrap_or(0);
            // Explication alignée sous elle-même quand elle passe à la ligne.
            let indent = 3 + width + 3;
            let room = content_width(detail_area).saturating_sub(indent).max(12);
            for (i, c) in choices.iter().enumerate() {
                let label = format!("{:<width$}", c.label);
                let text = wrap_words(c.text, room);
                let (mark, label, style) = if i == now {
                    (
                        Span::styled(format!(" {} ", g().on), t.accent),
                        Span::styled(label, t.accent.add_modifier(Modifier::BOLD)),
                        Style::new(),
                    )
                } else {
                    (muted(format!(" {} ", g().off)), Span::raw(label), t.muted)
                };
                let mut rows = text.into_iter();
                choice_lines.push((lines.len(), i));
                lines.push(Line::from(vec![mark, label, Span::raw("   "), Span::styled(rows.next().unwrap_or_default(), style)]));
                for more in rows {
                    lines.push(Line::from(vec![Span::raw(" ".repeat(indent)), Span::styled(more, style)]));
                }
            }
        }
        Kind::Number { min, max, unit, .. } => {
            let value = unit.format(current.number(&app.config));
            let value = if app.setting_edit {
                Span::styled(format!(" ◀ {value} ▶ "), t.keycap)
            } else {
                Span::styled(format!(" {value}"), t.accent.add_modifier(Modifier::BOLD))
            };
            lines.push(Line::from(vec![value, muted(format!("     from {} to {}", unit.format(min), unit.format(max)))]));
        }
        Kind::Info => lines.extend(about_lines(app, content_width(detail_area))),
    }
    lines.push(Line::from(""));
    let mut hint = Vec::new();
    if app.setting_edit {
        hint.extend([Span::styled("←/→", t.accent), muted(" change   "), Span::styled("Enter", t.accent), muted(" done")]);
    } else if current.kind() != Kind::Info {
        hint.extend([Span::styled("Enter", t.accent), muted(" change")]);
    }
    if current.more().is_some() && !app.setting_edit {
        hint.extend([muted("   "), Span::styled("i", t.accent), muted(if app.setting_more { " hide details" } else { " more details" })]);
    }
    lines.push(Line::from(hint));
    if app.setting_more {
        if let Some(more) = current.more() {
            lines.push(Line::from(""));
            lines.push(Line::from(muted(more)));
        }
    }
    let detail_block = block(current.section().title());
    let inner = detail_block.inner(detail_area);
    for (n, i) in choice_lines {
        let y = inner.y + n as u16;
        if y < inner.bottom() {
            hit(row(inner, y), Click::Choice(i));
        }
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(detail_block), detail_area);
}

/// Liste d'une fenêtre : un clic choisit l'élément, un double clic le valide.
fn popup_rows_clickable(inner: Rect, lines: &[Line], list: Option<(usize, usize)>) {
    if let Some((start, n)) = list {
        for k in 0..n {
            hit(row(inner, line_y(inner, lines, start + k)), Click::Row(crate::widgets::List::Popup, k));
        }
    }
}

/// Lignes d'un tableau (en-tête et sa marge en haut) : un clic choisit la ligne.
fn table_rows_clickable(area: Rect, offset: usize, len: usize, list: crate::widgets::List) {
    let inner = focus_block("").inner(area);
    let first = inner.y + 2;
    for i in offset..len {
        let y = first + (i - offset) as u16;
        if y >= inner.bottom() {
            break;
        }
        hit(row(inner, y), Click::Row(list, i));
    }
}

/// Largeur utile d'un cadre `block` (bordures et marges retirées).
fn content_width(area: Rect) -> usize {
    (area.width as usize).saturating_sub(4)
}

/// Coupe un texte en lignes d'au plus `width` caractères, entre les mots ; un mot plus
/// long que la ligne (un chemin de fichier) est coupé lui-même.
fn wrap_words(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    let pieces = text.split_whitespace().flat_map(|w| {
        let chars: Vec<char> = w.chars().collect();
        chars.chunks(width).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>()
    });
    for word in pieces {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&word);
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

/// Linux : le dossier personnel écrit « ~ », plus court à lire.
fn home_short(text: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !cfg!(windows) && !home.is_empty() && home != "/" => text.replace(&home, "~"),
        _ => text.to_string(),
    }
}

/// Entrée About : version, système, mises à jour, documentation, diagnostic.
fn about_lines(app: &App, width: usize) -> Vec<Line<'static>> {
    let t = th();
    const LABEL: usize = 15;
    let room = width.saturating_sub(LABEL).max(12);
    let row = |label: &str, value: String| -> Vec<Line<'static>> {
        let mut parts = wrap_words(&value, room).into_iter();
        let mut out =
            vec![Line::from(vec![muted(format!(" {label:<width$}", width = LABEL - 1)), Span::raw(parts.next().unwrap_or_default())])];
        out.extend(parts.map(|p| Line::from(vec![Span::raw(" ".repeat(LABEL)), Span::raw(p)])));
        out
    };
    let installed =
        if app.about.installed.is_empty() { "not installed by the install script".to_string() } else { home_short(&app.about.installed) };
    let mut lines = vec![
        Line::from(vec![Span::styled(" Controller Desktop Switcher ", t.title), Span::styled(env!("CARGO_PKG_VERSION"), t.accent)]),
        Line::from(""),
    ];
    for (label, value) in [
        ("System", app.about.system.clone()),
        ("Terminal", format!("{}{}", app.probe.terminal.as_deref().map(|t| format!("{t}, ")).unwrap_or_default(), app.terminal.describe())),
        ("Installed", installed),
        ("Updates", format!("{} · check now: cds update --check", Setting::Updates.value_text(&app.config))),
        ("Settings file", home_short(&app.config_path.display().to_string())),
        ("User guide", app.about.guide.clone()),
        ("Diagnostics", "cds report -o report.txt".into()),
    ] {
        lines.extend(row(label, value));
    }
    lines
}

// ---- fenêtres surgissantes ----------------------------------------------------

fn gesture_line(g: GestureSpec) -> Line<'static> {
    let mut spans = vec![muted("Gesture  ")];
    spans.extend(gesture_keys(g, true, true));
    spans.push(muted(format!("  {}", gesture_meaning(g))));
    Line::from(spans)
}

/// Pendant le choix d'un bouton : prévenir s'il n'y a aucune manette (ou si elle vient d'être débranchée).
fn no_controller_hint(app: &App, lines: &mut Vec<Line<'static>>) {
    if app.controllers.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled("No controller is connected: plug one in, or press Esc.", th().warn)));
    }
}

fn wizard(f: &mut Frame, over: Rect, app: &App, w: &Wizard) {
    let t = th();
    let mut lines: Vec<Line> = Vec::new();
    // Liste de choix de l'étape : (première ligne, nombre), pour les clics.
    let mut list: Option<(usize, usize)> = None;
    match w {
        Wizard::Button => {
            lines.push(Line::from(Span::styled("Press the button you want to use", t.title)));
            lines.push(Line::from("on your controller."));
            lines.push(Line::from(muted("Existing shortcuts are paused meanwhile.")));
            no_controller_hint(app, &mut lines);
        }
        Wizard::Gesture { button, sel } => {
            lines.push(Line::from([vec![muted("Button   ")], cap(*button)].concat()));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled("How do you press it?", t.title)));
            list = Some((lines.len(), GESTURE_CHOICES.len()));
            lines.extend(choices(&owned(&GESTURE_CHOICES), *sel));
        }
        Wizard::Hold { button } => {
            lines.push(Line::from([vec![muted("Combo with ")], cap(*button)].concat()));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled("Now press the button to HOLD first", t.title)));
            lines.push(Line::from(muted("(for example View).")));
            no_controller_hint(app, &mut lines);
        }
        Wizard::Action { gesture, sel } => {
            lines.push(gesture_line(*gesture));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled("What should it do?", t.title)));
            list = Some((lines.len(), app.action_choices().len()));
            lines.extend(choices(&owned(app.action_choices()), *sel));
        }
        Wizard::Number { gesture, digits } => {
            lines.push(gesture_line(*gesture));
            lines.push(Line::from(""));
            lines.push(Line::from(heading("Workspace number (1-99)")));
            lines.push(text_input(&crate::app::TextInput::new(digits.clone()), "3"));
        }
        Wizard::App { gesture, sel } => {
            lines.push(gesture_line(*gesture));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled("Which app?", t.title)));
            let names: Vec<String> = app.config.apps.iter().map(|a| a.name.clone()).collect();
            list = Some((lines.len(), names.len()));
            lines.extend(choices(&names, *sel));
        }
    }
    let copy = lines.clone();
    let inner = popup(f, over, "Add a shortcut", t.focus, lines, 62);
    modal(inner);
    popup_rows_clickable(inner, &copy, list);
}

fn app_form(f: &mut Frame, over: Rect, app: &App, form: &AppForm) {
    let t = th();
    let mut lines: Vec<Line> = Vec::new();
    let mut rows_at: Option<(usize, usize)> = None;
    let mut checks: Option<(usize, usize)> = None;
    let title = match form {
        AppForm::Pick { choices: list, sel } => {
            lines.push(Line::from(Span::styled("Pick the window of the app to add:", t.title)));
            lines.push(Line::from(""));
            let labels: Vec<String> = list
                .iter()
                .filter_map(|&i| app.windows.get(i))
                .map(|w| format!("{:<24} {}", w.class, w.title.chars().take(34).collect::<String>()))
                .collect();
            rows_at = Some((lines.len(), labels.len()));
            lines.extend(choices(&labels, *sel));
            "Add an app"
        }
        AppForm::Edit { index, field, input } => {
            let name = app.config.apps.get(*index).map(|a| a.name.clone()).unwrap_or_default();
            match field {
                Field::Name => lines.push(Line::from(Span::styled(format!("New name for {name}:"), t.title))),
                Field::Launch => {
                    lines.push(Line::from(Span::styled(format!("Command that starts {name} when it is closed"), t.title)));
                    lines.push(Line::from(muted("(empty = never start it)")));
                }
            }
            lines.push(Line::from(""));
            let example = match field {
                Field::Name => "Discord",
                Field::Launch => "discord",
            };
            lines.push(text_input(input, example));
            match field {
                Field::Name => "Rename",
                Field::Launch => "If closed",
            }
        }
        AppForm::Remove { app: index, items, sel, marked } => {
            let name = app.config.apps.get(*index).map(|a| a.name.clone()).unwrap_or_default();
            lines.push(Line::from(Span::styled(format!("Which shortcuts of {name} do you want to remove?"), t.title)));
            lines.push(Line::from(""));
            let rows: Vec<ShortcutItem> = items
                .iter()
                .filter_map(|&k| app.config.shortcuts.get(k))
                .map(|s| ShortcutItem { gesture: s.gesture, active: app.config.is_active(s), action: None })
                .collect();
            checks = Some((lines.len(), rows.len()));
            for (n, row) in shortcut_rows(&rows).into_iter().enumerate() {
                let here = n == *sel;
                let line = Line::from([vec![cursor(here), checkbox(marked.get(n).copied().unwrap_or(false))], row].concat());
                lines.push(line);
            }
            lines.push(Line::from(""));
            let count = marked.iter().filter(|&&m| m).count();
            lines.push(Line::from(match count {
                0 => muted("Nothing selected: Enter removes the highlighted shortcut."),
                n => Span::styled(format!("{n} of {} selected: Enter removes them. {name} stays in your apps.", marked.len()), t.warn),
            }));
            "Remove shortcuts"
        }
    };
    let copy = lines.clone();
    let inner = popup(f, over, title, t.focus, lines, 72);
    modal(inner);
    popup_rows_clickable(inner, &copy, rows_at);
    if let Some((start, n)) = checks {
        for k in 0..n {
            hit(row(inner, line_y(inner, &copy, start + k)), Click::Check(k));
        }
    }
}

/// Nom d'une touche sur un bouton.
fn key_name(k: Key) -> String {
    match k {
        Key::Char(c) => c.to_string(),
        Key::Esc => "Esc".into(),
        Key::Enter => "Enter".into(),
        other => format!("{other:?}"),
    }
}

fn confirm(f: &mut Frame, over: Rect, app: &App, c: Confirm) {
    let t = th();
    let mut lines = vec![Line::from(Span::styled(app.confirm_question(), t.title))];
    let (title, border) = match c {
        Confirm::Quit => {
            // Fermer la fenêtre n'arrête pas le service : le dire clairement.
            lines.push(match app.service {
                ServiceState::Running | ServiceState::Starting => {
                    Line::from(muted("The background service keeps running: your controller shortcuts keep working."))
                }
                ServiceState::NotInstalled => Line::from(muted("The background service is not installed.")),
                _ => Line::from(Span::styled("The background service is stopped: shortcuts do nothing until you start it.", t.warn)),
            });
            if app.dirty() && !app.autosave() {
                lines.push(Line::from(Span::styled("You have unsaved changes.", t.warn)));
            } else if app.dirty() {
                lines.push(Line::from(muted("Your last changes are saved first.")));
            }
            ("Quit", t.focus)
        }
        Confirm::ResetAll => ("Reset", t.warn),
        Confirm::RemoveAppShortcuts(_) => ("Remove shortcut", t.warn),
        Confirm::DeleteShortcut(_) | Confirm::DeleteApp(_) => ("Delete", t.bad),
    };
    lines.push(Line::from(""));
    let names: Vec<(String, &str)> = app.confirm_buttons().into_iter().map(|(k, text)| (key_name(k), text)).collect();
    let items: Vec<(&str, &str)> = names.iter().map(|(k, text)| (k.as_str(), *text)).collect();
    let (button_row, places) = buttons(&items, app.button_focus);
    let at = lines.len();
    lines.push(button_row);
    let copy = lines.clone();
    let inner = popup(f, over, title, border, lines, 66);
    modal(inner);
    let y = line_y(inner, &copy, at);
    for ((x, width), (k, _)) in places.into_iter().zip(app.confirm_buttons()) {
        hit(Rect { x: inner.x + x, y, width, height: 1 }, Click::Key(k));
    }
}

fn help(f: &mut Frame, over: Rect, app: &App) {
    let t = th();
    let mut lines: Vec<Line> = vec![Line::from(Span::styled(format!("{} tab", app.tab.title()), t.title)), Line::from("")];
    for (k, text) in app.help_lines() {
        if k.is_empty() {
            lines.push(Line::from(muted(text)));
        } else {
            lines.push(Line::from(vec![Span::styled(format!("{k:<12}"), t.accent), Span::raw(text)]));
        }
    }
    let inner = popup(f, over, "Help", t.focus, lines, 96);
    modal(inner);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{ControllerRow, Key, OpenWindow};
    use config::Config;
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;
    use ratatui::Terminal;

    fn render(app: &App) -> ratatui::buffer::Buffer {
        let mut term = Terminal::new(TestBackend::new(140, 40)).unwrap();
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
        OpenWindow {
            class: "discord".into(),
            title: "Friends - Discord".into(),
            workspace: "2".into(),
            launch: Some("/opt/discord/Discord".into()),
        }
    }

    #[test]
    fn dashboard_shows_badges_shortcuts_and_activity() {
        let s = screen(&app());
        for needle in [
            "SERVICE ON",
            "SAVED",
            "Your shortcuts",
            "R3",
            "next workspace",
            "v0.56.2",
            "built-in defaults",
            "Xbox Series",
            "Activity",
            "Last buttons",
        ] {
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
        for needle in ["BUTTON", "GESTURE", "ACTION", "double click", "previous workspace", "also receives", "Conflicts", "Emergency"] {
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
        assert!(screen(&a).contains("If closed") && screen(&a).contains("Command that starts Discord"));
    }

    #[test]
    fn settings_edit_mode_and_help() {
        let mut a = app();
        a.on_key(Key::Char('4'));
        let s = screen(&a);
        for needle in ["General", "Controller", "Behavior", "Linux (Hyprland)", "About", "Double-click speed", "300 ms"] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
        assert!(!s.contains("Focus assist") && !s.contains("Windows"), "no Windows setting on Linux\n{s}");
        for needle in ["Interface", "Colors", "Look", "Mouse"] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
        a.setting_sel = a.settings().iter().position(|x| *x == crate::settings::Setting::Look).unwrap();
        let s = screen(&a);
        assert!(
            s.contains("● Auto") && s.contains("○ Square") && s.contains("○ ASCII"),
            "each choice on its own line, the current one marked\n{s}"
        );
        a.setting_sel = a.settings().iter().position(|x| *x == crate::settings::Setting::DoubleClick).unwrap();
        assert!(screen(&a).contains("from 150 ms to 600 ms"));
        a.on_key(Key::Enter);
        assert!(screen(&a).contains("◀ 300 ms ▶"));
        a.on_key(Key::Enter);
        a.on_key(Key::Char('?'));
        let s = screen(&a);
        assert!(s.contains("Help") && s.contains("Settings tab"), "{s}");
    }

    #[test]
    fn rounded_with_a_nerd_font_square_otherwise() {
        let mut a = app();
        let s = screen(&a);
        assert!(!s.contains(CAP_LEFT) && s.contains("┌"), "no Nerd Font known: square\n{s}");
        a.probe =
            crate::fonts::Probe { terminal: Some("alacritty".into()), font: Some("JetBrainsMono Nerd Font".into()), ..Default::default() };
        let s = screen(&a);
        assert!(s.contains(CAP_LEFT) && s.contains(CAP_RIGHT) && s.contains("╭"), "Nerd Font: pills and rounded corners\n{s}");
        a.config.look = config::Look::Square;
        assert!(!screen(&a).contains(CAP_LEFT), "Settings can force square");
    }

    #[test]
    fn narrow_terminal_stacks_the_detail_under_the_list() {
        let mut a = app();
        a.on_key(Key::Char('2'));
        let mut term = Terminal::new(TestBackend::new(90, 40)).unwrap();
        term.draw(|f| draw(f, &a)).unwrap();
        let buf = term.backend().buffer().clone();
        let row_of = |needle: &str| {
            (0..buf.area.height)
                .find(|&y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>().contains(needle))
        };
        let list = row_of("Shortcuts ─").expect("list title");
        let detail = row_of("Selected shortcut").expect("detail title");
        assert!(detail > list + 3, "detail below the list on a narrow terminal");
    }

    #[test]
    fn errors_show_how_to_dismiss() {
        let mut a = app();
        a.notify(Level::Error, "Not saved: disk full");
        let s = screen(&a);
        assert!(s.contains("✗  Not saved: disk full") && s.contains("any key to dismiss"), "{s}");
    }

    #[test]
    fn settings_details_about_and_windows_list() {
        use crate::settings::Setting;
        let mut a = app();
        a.on_key(Key::Char('4'));
        a.setting_sel = a.settings().iter().position(|x| *x == Setting::Updates).unwrap();
        let s = screen(&a);
        assert!(s.contains("Checks for new versions") && s.contains("● Off") && s.contains("○ Ask") && s.contains("○ Auto"), "{s}");
        assert!(!s.contains("fetched with git"), "details only on demand\n{s}");
        a.on_key(Key::Char('i'));
        assert!(screen(&a).contains("fetched with git"));
        a.setting_sel = a.settings().len() - 1;
        a.about =
            crate::app::About { system: "Arch Linux".into(), installed: "0.11.0.r48.g820d2d1-1".into(), guide: "/usr/share/doc/x".into() };
        let s = screen(&a);
        for needle in ["Arch Linux", "0.11.0.r48.g820d2d1-1", "cds update --check", "cds report -o report.txt", "/usr/share/doc/x"] {
            assert!(s.contains(needle), "About misses {needle:?}\n{s}");
        }
        a.windows_mode = true;
        a.setting_sel = 0;
        let s = screen(&a);
        assert!(s.contains("Windows") && s.contains("Controller reading") && s.contains("Focus assist"), "{s}");
        assert!(!s.contains("Workspace switching") && !s.contains("Steam virtual"), "no Linux setting on Windows\n{s}");
    }

    #[test]
    fn long_choice_texts_wrap_under_themselves() {
        assert_eq!(wrap_words("one two three four", 9), vec!["one two", "three", "four"]);
        assert_eq!(wrap_words("/usr/share/doc", 6), vec!["/usr/s", "hare/d", "oc"], "a path longer than the line is cut");
        assert_eq!(wrap_words("", 5), vec![String::new()]);
    }

    #[test]
    fn badge_says_editing_then_saving() {
        let mut a = app();
        a.config.autosave = true;
        a.saved.autosave = true;
        a.on_key(Key::Char('4'));
        a.setting_sel = a.settings().iter().position(|x| *x == crate::settings::Setting::DoubleClick).unwrap();
        a.on_key(Key::Enter);
        a.on_key(Key::Right);
        let s = screen(&a);
        assert!(s.contains("EDITING") && !s.contains("SAVING"), "{s}");
        a.on_key(Key::Enter);
        assert!(screen(&a).contains("SAVING"));
    }

    #[test]
    fn footer_wraps_instead_of_cutting_keys() {
        let mut a = app();
        a.on_key(Key::Char('3'));
        a.config.apps = vec![config::AppSpec {
            name: "Discord".into(),
            class: "discord".into(),
            launch: None,
            if_focused: config::IfFocused::Back,
            enabled: true,
        }];
        a.config.shortcuts.push(config::Shortcut {
            gesture: GestureSpec::Double(Target::Key(0x13d)),
            action: config::Action::FocusApp(0),
            enabled: true,
        });
        let mut term = Terminal::new(TestBackend::new(110, 40)).unwrap();
        term.draw(|f| draw(f, &a)).unwrap();
        let buf = term.backend().buffer().clone();
        let text: String = (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n")
            .collect();
        let bar = text.lines().last().unwrap();
        assert!(bar.contains("x remove") && bar.trim_end().ends_with("Tab tabs   ? help   q quit"), "{text}");
    }

    fn bar_text(line: &Line) -> String {
        line.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    const GLOBALS: [(&str, &str, bool); 3] = [("Tab", "tabs", true), ("?", "help", true), ("q", "quit", true)];
    const APPS: [(&str, &str); 9] = [
        ("Enter", "add shortcut"),
        ("a", "add app"),
        ("e", "disable"),
        ("x", "remove shortcut"),
        ("n", "rename"),
        ("l", "launch command"),
        ("f", "when pressed again"),
        ("d", "delete app"),
        ("Esc", "back"),
    ];

    #[test]
    fn global_keys_stay_on_the_right_at_every_width() {
        for width in [140usize, 110, 90, 70, 50, 40, 30] {
            let text = bar_text(&command_bar(&APPS, &GLOBALS, width));
            assert!(text.chars().count() <= width, "no overflow at {width}: {text:?}");
            assert!(text.contains('q') && text.contains('?') && text.contains("Tab"), "globals kept at {width}: {text:?}");
            assert!(text.contains("Esc"), "the way out is never hidden at {width}: {text:?}");
            if width >= 70 {
                assert!(text.ends_with("Tab tabs   ? help   q quit "), "right-aligned at {width}: {text:?}");
                assert_eq!(text.chars().count(), width, "{text:?}");
            }
        }
        let wide = bar_text(&command_bar(&APPS, &GLOBALS, 180));
        assert!(wide.contains("Enter add shortcut") && wide.contains("f when pressed again") && !wide.contains('…'), "{wide:?}");
        let medium = bar_text(&command_bar(&APPS, &GLOBALS, 140));
        assert!(
            medium.contains("x remove ") && medium.contains("f again") && !medium.contains('…'),
            "shortened descriptions first: {medium:?}"
        );
        let usual = bar_text(&command_bar(&APPS, &GLOBALS, 110));
        assert!(
            usual.contains("x remove ") && usual.contains("Esc back") && usual.contains('…') && !usual.contains("d delete"),
            "{usual:?}"
        );
        let narrow = bar_text(&command_bar(&APPS, &GLOBALS, 60));
        assert!(
            narrow.starts_with(" Enter shortcut") && narrow.contains('…') && !narrow.contains("delete"),
            "most important first: {narrow:?}"
        );
        let tiny = bar_text(&command_bar(&APPS, &GLOBALS, 30));
        assert!(tiny.trim_end().ends_with("Tab   ?   q"), "keys only when very narrow: {tiny:?}");
        let mini = bar_text(&command_bar(&APPS, &GLOBALS, 8));
        assert!(mini.chars().count() <= 8, "{mini:?}");
    }

    #[test]
    fn contextual_and_global_zones_never_overlap() {
        for width in 0..200usize {
            let text = bar_text(&command_bar(&APPS, &GLOBALS, width));
            assert!(text.chars().count() <= width.max(1), "{width}: {text:?}");
            if let Some(start) = text.find("Tab") {
                let left = &text[..start];
                assert!(left.trim_end().is_empty() || left.ends_with("    "), "gap before globals at {width}: {text:?}");
            }
        }
    }

    #[test]
    fn unavailable_global_keys_are_dimmed_in_place() {
        let off = [("Tab", "tabs", false), ("?", "help", false), ("q", "quit", true)];
        let line = command_bar(&[("Esc", "cancel")], &off, 100);
        let tab = line.spans.iter().find(|s| s.content == "Tab").unwrap();
        let q = line.spans.iter().find(|s| s.content == "q").unwrap();
        assert!(tab.style.add_modifier.contains(ratatui::style::Modifier::DIM));
        assert!(!q.style.add_modifier.contains(ratatui::style::Modifier::DIM));
        assert!(bar_text(&line).ends_with("Tab tabs   ? help   q quit "), "same place");
    }

    #[test]
    fn quit_dialog_says_the_service_keeps_running() {
        let mut a = app();
        a.service = ServiceState::Running;
        a.on_key(Key::Char('q'));
        let s = screen(&a);
        assert!(s.is_empty() || a.quit, "q quits at once");
        let mut a = app();
        a.service = ServiceState::Running;
        a.on_key(Key::Esc);
        let s = screen(&a);
        assert!(s.contains("Quit Controller Desktop Switcher?") && s.contains("keeps running") && s.contains("q quit"), "{s}");
        a.on_key(Key::Esc);
        a.service = ServiceState::Stopped;
        a.config.cycle = config::Cycle::All;
        a.on_key(Key::Esc);
        let s = screen(&a);
        assert!(s.contains("is stopped") && s.contains("unsaved changes") && s.contains("s  Save and quit"), "{s}");
    }

    #[test]
    fn choosing_a_button_without_controller_says_so() {
        let mut a = app();
        a.controllers.clear();
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('a'));
        let s = screen(&a);
        assert!(s.contains("No controller is connected") && s.contains("paused meanwhile"), "{s}");
    }

    #[test]
    fn a_popup_grows_when_a_sentence_wraps() {
        let mut a = app();
        a.service = ServiceState::Running;
        a.on_key(Key::Esc);
        let s = screen(&a);
        // La ligne des touches est dans la fenêtre (et pas seulement en bas de l'écran).
        assert!(s.contains("q  Quit") && s.contains("Esc  Cancel"), "the buttons are inside the window\n{s}");
    }

    #[test]
    fn ascii_look_leaves_no_symbol_the_terminal_cannot_draw() {
        let mut a = app();
        a.config.look = config::Look::Ascii;
        a.notify(Level::Success, "Saved and applied");
        let mut screens = Vec::new();
        for tab in ['1', '2', '3', '4'] {
            a.on_key(Key::Char(tab));
            screens.push(screen(&a));
        }
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('d'));
        screens.push(screen(&a));
        a.on_key(Key::Esc);
        a.on_key(Key::Esc);
        screens.push(screen(&a));
        for s in screens {
            let bad: Vec<char> = s.chars().filter(|c| !c.is_ascii()).collect();
            assert!(bad.is_empty(), "non-ASCII {bad:?}\n{s}");
        }
    }

    #[test]
    fn dialog_shows_its_buttons_with_their_keys() {
        let mut a = app();
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('d'));
        let s = screen(&a);
        assert!(s.contains("y  Yes") && s.contains("n  No"), "{s}");
        assert!(s.contains("Enter confirm") && s.contains("Esc cancel"), "{s}");
    }

    /// Clique (comme la souris) sur l'occurrence la plus basse de `text` à l'écran (une
    /// fenêtre ouverte est sous l'en-tête et les panneaux du haut).
    fn click(a: &mut App, text: &str, double: bool) -> crate::app::Effect {
        let buf = render(a);
        let hits = take_hits();
        let (x, y) = (0..buf.area.height)
            .rev()
            .find_map(|y| {
                let line: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect();
                line.find(text).map(|byte| (line[..byte].chars().count() as u16, y))
            })
            .unwrap_or_else(|| panic!("{text:?} is not on screen\n{}", screen(a)));
        match hits.find(x, y) {
            Some(c) => a.on_click(c, double),
            None => crate::app::Effect::None,
        }
    }

    #[test]
    fn mouse_tabs_rows_and_settings() {
        let mut a = app();
        click(&mut a, "4 Settings", false);
        assert_eq!(a.tab, Tab::Settings);
        click(&mut a, "Autosave", false);
        assert_eq!(a.current_setting(), crate::settings::Setting::Autosave, "a click selects the row");
        click(&mut a, "Saved and applied 1 second", false);
        assert!(a.config.autosave, "a click on a choice takes it");
        click(&mut a, "2 Shortcuts", false);
        click(&mut a, "L3", false);
        assert_eq!(a.shortcut_sel, 1);
        click(&mut a, "Controller Desktop Switcher", false);
        assert_eq!(a.tab, Tab::Shortcuts, "plain text does nothing");
    }

    #[test]
    fn mouse_dialogs_buttons_and_outside_clicks() {
        let mut a = app();
        a.on_key(Key::Char('2'));
        click(&mut a, "d delete", false);
        assert!(a.confirm.is_some(), "the bottom bar is clickable");
        click(&mut a, "L3", false);
        assert!(a.confirm.is_some() && a.shortcut_sel == 0, "a click outside the window does nothing");
        click(&mut a, "n  No", false);
        assert!(a.confirm.is_none() && a.config.shortcuts.len() == 3, "No keeps it");
        click(&mut a, "d delete", false);
        click(&mut a, "Esc cancel", false);
        assert!(a.confirm.is_none(), "the bottom bar works with a window open");
        click(&mut a, "d delete", false);
        click(&mut a, "y  Yes", false);
        assert_eq!(a.config.shortcuts.len(), 2);
        // Quitter à la souris : la question, puis le bouton.
        a.on_key(Key::Esc);
        click(&mut a, "q  Quit", false);
        assert!(a.quit);
    }

    #[test]
    fn mouse_lists_in_windows_double_click_and_checkboxes() {
        let mut a = app();
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('a'));
        a.on_press(config::Target::Key(0x13e), "Xbox");
        click(&mut a, "single click", false);
        assert!(matches!(a.wizard, Some(Wizard::Gesture { sel: 1, .. })), "a click chooses");
        click(&mut a, "single click", true);
        assert!(matches!(a.wizard, Some(Wizard::Action { .. })), "a double click goes on, like Enter");
        a.on_key(Key::Esc);
        // Cases à cocher du retrait de raccourcis.
        let mut b = app();
        b.config.apps = vec![config::AppSpec {
            name: "Discord".into(),
            class: "discord".into(),
            launch: None,
            if_focused: config::IfFocused::Back,
            enabled: true,
        }];
        for gesture in [GestureSpec::Single(config::Target::Key(0x131)), GestureSpec::Double(config::Target::Key(0x131))] {
            b.config.shortcuts.push(config::Shortcut { gesture, action: config::Action::FocusApp(0), enabled: true });
        }
        b.on_key(Key::Char('3'));
        b.on_key(Key::Char('x'));
        click(&mut b, "B ×2", false);
        match &b.app_form {
            Some(AppForm::Remove { marked, sel, .. }) => assert_eq!((marked.clone(), *sel), (vec![false, true], 1)),
            other => panic!("{other:?}"),
        }
        click(&mut b, "B ×2", false);
        assert!(matches!(&b.app_form, Some(AppForm::Remove { marked, .. }) if marked == &vec![false, false]), "a second click unchecks");
    }

    #[test]
    fn a_window_blocks_clicks_but_not_the_bottom_bar() {
        let mut h = Hits::default();
        let _ = &mut h;
        clear_hits();
        hit(Rect::new(0, 0, 10, 1), Click::Key(Key::Char('1')));
        modal(Rect::new(20, 5, 10, 5));
        hit(Rect::new(21, 6, 5, 1), Click::Key(Key::Char('y')));
        let h = take_hits();
        assert_eq!(h.find(1, 0), None, "under the window: blocked");
        assert_eq!(h.find(22, 6), Some(Click::Key(Key::Char('y'))));
        assert_eq!(h.find(25, 9), None, "inside the window, nothing there");
        assert_eq!(h.find(50, 20), None, "outside: nothing");
    }
}

#[cfg(test)]
mod preview {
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
            let mut html = format!(
                "<pre style='background:{page_bg};color:{page_fg};font:14px monospace;line-height:1.25;padding:8px;margin:0 0 12px'>"
            );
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
        a.config.colors = config::Colors::Terminal;
        show(&a); // 16 couleurs du terminal, fond clair
        a.terminal.background = Some(theme::Background::Dark);
        a.config.colors = config::Colors::Auto;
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
        a.on_key(Key::Char('4'));
        a.on_key(Key::Enter);
        show(&a);
        a.on_key(Key::Esc);
        a.on_key(Key::Char('?'));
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
        a.on_key(Key::Char('4'));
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
}
