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
use ratatui::widgets::{
    Block, Borders, Cell, List, ListItem, ListState, Paragraph, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table, TableState,
    Wrap,
};
use ratatui::Frame;

use crate::app::{action_text, gesture_meaning, gesture_notation, App, AppForm, Confirm, Field, Key, ServiceState, Tab, Wizard};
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
    crate::i18n::set(app.lang());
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
        Tab::Console => console(f, app, body),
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
        (t!("badge-service-applying"), Badge::Warn)
    } else {
        match &app.service {
            ServiceState::Running => (t!("badge-service-on"), Badge::Ok),
            ServiceState::Starting => (t!("badge-service-starting"), Badge::Warn),
            ServiceState::Stopped => (t!("badge-service-off"), Badge::Warn),
            ServiceState::Failed => (t!("badge-service-failed"), Badge::Bad),
            ServiceState::NotInstalled => (t!("badge-service-not-installed"), Badge::Bad),
            ServiceState::Unknown(_) => (t!("badge-service-unknown"), Badge::Warn),
        }
    };
    pill(text, t.badge(kind))
}

fn config_badge(app: &App) -> Vec<Span<'static>> {
    if app.dirty() && app.autosave() && app.editing() {
        // L'enregistrement automatique attend la fin de la saisie.
        pill(t!("badge-editing"), th().badge(Badge::Accent))
    } else if app.dirty() && app.autosave() {
        pill(t!("badge-saving"), th().badge(Badge::Accent))
    } else if app.dirty() {
        pill(t!("badge-unsaved"), th().badge(Badge::Warn))
    } else {
        pill(t!("badge-saved"), th().badge(Badge::Ok))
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
        // Un clic choisit l'onglet (comme sa touche 1 à 5, sans passer par la saisie de la console).
        hit(Rect { x, y: left.y, width: spans_width(&part) as u16, height: 1 }, Click::Tab(*tab));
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
        Level::Warning | Level::Error => spans.push(Span::styled(format!("   · {}", t!("toast-dismiss")), on(t.muted))),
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

/// Largeur des libellés du cadre État (au plus long, dans la langue courante).
fn status_width() -> usize {
    [t!("status-service"), t!("status-system"), t!("status-hyprland"), t!("status-settings")]
        .iter()
        .map(|s| s.chars().count())
        .max()
        .unwrap_or(8)
        + 3
}

fn service_line(state: &ServiceState) -> Line<'static> {
    let t = th();
    let style = match state {
        ServiceState::Running => t.ok,
        ServiceState::Failed | ServiceState::NotInstalled => t.bad,
        _ => t.warn,
    };
    Line::from(vec![label(t!("status-service"), status_width()), Span::styled(state.describe(), style)])
}

fn dashboard(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let pads = app.controllers.len().max(1) as u16;
    let shortcuts = app.config.shortcuts.len().max(1) as u16;
    let top_h = 3.max(shortcuts).min(10) + 2;
    let [top, controllers, bottom] =
        Layout::vertical([Constraint::Length(top_h), Constraint::Length(pads + 2), Constraint::Min(5)]).areas(area);

    let [status, yours] = Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(top);
    let source = if app.config_path.exists() { app.config_path.display().to_string() } else { t!("status-built-in-defaults").into() };
    f.render_widget(
        Paragraph::new(vec![
            service_line(&app.service),
            Line::from(vec![
                label(if app.windows_mode { t!("status-system") } else { t!("status-hyprland") }, status_width()),
                Span::raw(app.hyprland.clone()),
            ]),
            Line::from(vec![label(t!("status-settings"), status_width()), Span::raw(source)]),
        ])
        .wrap(Wrap { trim: true })
        .block(block(t!("panel-status"))),
        status,
    );
    let lines: Vec<Line> = if app.config.shortcuts.is_empty() {
        vec![Line::from(Span::styled(t!("dashboard-no-shortcut"), t.warn))]
    } else {
        let items: Vec<ShortcutItem> = app
            .config
            .shortcuts
            .iter()
            .map(|s| {
                let active = app.config.is_active(s) && !app.unavailable_here(&s.action);
                let action = if active {
                    vec![Span::styled(action_text(&app.config, &s.action), t.ok)]
                } else {
                    vec![
                        Span::styled(action_text(&app.config, &s.action), off_style()),
                        muted(format!("  ({})", if app.unavailable_here(&s.action) { t!("linux-only") } else { t!("state-off") })),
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
    f.render_widget(Paragraph::new(lines).block(block(t!("panel-your-shortcuts"))), yours);

    let rows: Vec<ListItem> = if app.controllers.is_empty() {
        vec![ListItem::new(Span::styled(t!("dashboard-no-controller"), t.warn))]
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
    f.render_widget(List::new(rows).block(block(t!("panel-controllers"))), controllers);

    let [log, presses] = Layout::horizontal([Constraint::Percentage(70), Constraint::Percentage(30)]).areas(bottom);
    let height = log.height.saturating_sub(2) as usize;
    let lines: Vec<Line> = if app.journal.is_empty() {
        vec![Line::from(muted(t!("dashboard-no-activity")))]
    } else {
        app.journal.iter().rev().take(height).rev().map(|l| log_line(l)).collect()
    };
    f.render_widget(Paragraph::new(lines).block(block(t!("panel-activity"))), log);
    let height = presses.height.saturating_sub(2) as usize;
    let lines: Vec<Line> = if app.presses.is_empty() {
        vec![Line::from(muted(t!("dashboard-no-press")))]
    } else {
        app.presses.iter().rev().take(height).rev().map(|l| Line::from(l.clone())).collect()
    };
    f.render_widget(Paragraph::new(lines).block(block(t!("panel-last-buttons"))), presses);
}

fn shortcuts(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let (list, detail) = list_and_detail(area, 9);
    if app.config.shortcuts.is_empty() {
        f.render_widget(Paragraph::new(Line::from(rich(t!("shortcuts-empty")))).block(focus_block(t!("tab-shortcuts"))), list);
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
        .header(header_row(&["", t!("column-button"), t!("column-gesture"), t!("column-action")]))
        .highlight_symbol(highlight_symbol())
        .block(focus_block(t!("tab-shortcuts")));
        let mut state = TableState::default().with_selected(Some(app.shortcut_sel));
        f.render_stateful_widget(table, list, &mut state);
        table_rows_clickable(list, state.offset(), app.config.shortcuts.len(), crate::widgets::List::Shortcuts);
    }

    let (e1, e2) = app.config.emergency;
    let width =
        [t!("detail-state"), t!("detail-press"), t!("detail-does"), t!("detail-game"), t!("detail-conflicts"), t!("detail-emergency")]
            .iter()
            .map(|s| s.chars().count())
            .max()
            .unwrap_or(9)
            + 2;
    let label = |s: &str| label(s, width);
    let mut lines: Vec<Line> = Vec::new();
    if let Some(s) = app.config.shortcuts.get(app.shortcut_sel) {
        lines.push(Line::from(
            [
                vec![
                    label(t!("detail-state")),
                    if s.enabled { Span::styled(t!("state-on"), t.ok) } else { Span::styled(t!("state-off"), t.warn) },
                ],
                hint("e", if s.enabled { t!("hint-to-disable") } else { t!("hint-to-enable") }),
            ]
            .concat(),
        ));
        let mut press = vec![label(t!("detail-press"))];
        press.extend(gesture_keys(s.gesture, true, true));
        press.push(muted(format!("  {}", gesture_meaning(s.gesture))));
        lines.push(Line::from(press));
        lines.push(Line::from(vec![label(t!("detail-does")), Span::styled(action_text(&app.config, &s.action), t.ok)]));
        let shared: Vec<Target> = s.gesture.targets().into_iter().filter(|x| x.game_exposure().contains("ALSO")).collect();
        let mut game = vec![label(t!("detail-game"))];
        if shared.is_empty() {
            game.push(Span::styled(t!("detail-game-rarely"), t.ok));
        } else {
            game.push(Span::styled(format!("{} ", t!("detail-game-also")), t.warn));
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
            lines.push(Line::from(vec![label(t!("detail-conflicts")), Span::styled(t!("detail-conflicts-none"), t.ok)]));
        }
        for issue in issues {
            lines.push(Line::from(vec![label(t!("detail-conflicts")), Span::styled(issue, t.bad)]));
        }
        lines.push(Line::from(""));
    }
    let mut emergency = vec![label(t!("detail-emergency"))];
    if app.config.emergency_enabled {
        emergency.push(muted(format!("{} ", t!("detail-emergency-hold"))));
        emergency.extend(cap(e1));
        emergency.push(Span::raw(" + "));
        emergency.extend(cap(e2));
        let seconds = crate::i18n::decimal(app.config.engine.emergency_hold_ms as f64 / 1000.0, 1);
        emergency.push(muted(format!(" {}", t!("detail-emergency-for", seconds = seconds))));
    } else {
        emergency.push(Span::styled(t!("detail-emergency-off"), t.warn));
    }
    lines.push(Line::from(emergency));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }).block(block(t!("panel-selected-shortcut"))), detail);
}

fn apps(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let [top, how] = Layout::vertical([Constraint::Min(8), Constraint::Length(5)]).areas(area);
    let (list, detail) = list_and_detail(top, 9);

    if app.config.apps.is_empty() {
        f.render_widget(
            Paragraph::new(vec![Line::from(t!("apps-empty")), Line::from(rich(t!("apps-empty-how")))])
                .wrap(Wrap { trim: true })
                .block(focus_block(t!("panel-your-apps"))),
            list,
        );
        f.render_widget(Paragraph::new(Line::from(muted(t!("apps-select-one")))).block(block(t!("panel-details"))), detail);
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
                            spans.push(muted(format!("   {}", t!("apps-and-more", n = gestures.len() - 1))));
                        }
                        Line::from(spans)
                    }
                    None => Line::from(Span::styled(t!("apps-no-shortcut"), t.bad)),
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
            .header(header_row(&["", "", t!("column-app"), t!("column-shortcuts")]))
            .highlight_symbol(highlight_symbol())
            .block(focus_block(t!("panel-your-apps")));
        let mut state = TableState::default().with_selected(Some(app.app_sel.min(app.config.apps.len() - 1)));
        f.render_stateful_widget(table, list, &mut state);
        table_rows_clickable(list, state.offset(), app.config.apps.len(), crate::widgets::List::Apps);
        app_detail(f, app, detail);
    }

    f.render_widget(
        Paragraph::new(vec![
            Line::from(rich(t!("how-step-1"))),
            Line::from({
                let mut step = rich(t!("how-step-2"));
                if !app.autosave() {
                    step.push(Span::raw(" "));
                    step.extend(rich(t!("how-step-2-save")));
                }
                step
            }),
            Line::from(muted(if app.windows_mode { t!("how-nothing-sent-windows") } else { t!("how-nothing-sent-hyprland") })),
        ])
        .wrap(Wrap { trim: true })
        .block(block(t!("panel-how-it-works"))),
        how,
    );
}

fn app_detail(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let i = app.app_sel.min(app.config.apps.len() - 1);
    let a = &app.config.apps[i];
    let window = app.windows.iter().find(|w| a.matches(&w.class));
    let width = [t!("detail-state"), t!("detail-status"), t!("detail-window")].iter().map(|s| s.chars().count()).max().unwrap_or(9) + 2;
    let label = |s: &str| label(s, width.max(15));
    let mut lines = vec![Line::from(
        [
            vec![
                label(t!("detail-state")),
                if a.enabled { Span::styled(t!("state-on"), t.ok) } else { Span::styled(t!("app-off-detail"), t.warn) },
            ],
            hint("e", if a.enabled { t!("hint-to-disable") } else { t!("hint-to-enable") }),
        ]
        .concat(),
    )];
    lines.push(match window {
        Some(w) if w.workspace.is_empty() => Line::from(vec![label(t!("detail-status")), status(true, t!("app-open"))]),
        Some(w) => Line::from(vec![
            label(t!("detail-status")),
            status(true, t!("app-open")),
            muted(format!("  ({})", t!("action-workspace", n = w.workspace.as_str()))),
        ]),
        None => Line::from(vec![label(t!("detail-status")), status(false, t!("app-not-open"))]),
    });
    lines.push(Line::from(vec![label(t!("detail-window")), muted(t!("detail-window-class", class = a.class.as_str()))]));

    // Raccourcis : une section, une ligne par raccourci, colonnes alignées.
    let heading = |text: &str| Span::styled(text.to_string(), t.title);
    lines.push(Line::from(""));
    let mine = app.app_shortcuts(i);
    if mine.is_empty() {
        lines.push(Line::from(heading(t!("tab-shortcuts"))));
        lines.push(Line::from(
            [vec![Span::raw("  "), Span::styled(t!("app-none-yet"), t.bad)], hint("Enter", t!("hint-to-add-one"))].concat(),
        ));
    } else {
        let mut head = [vec![heading(t!("tab-shortcuts")), muted(format!("  {} ", g().dot))], rich(t!("app-shortcuts-keys"))].concat();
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
    lines.push(Line::from(heading(t!("section-behavior"))));
    lines
        .push(Line::from(vec![label(t!("behavior-shortcut")), Span::styled(t!("behavior-brings-to-front", name = a.name.as_str()), t.ok)]));
    let again = match a.if_focused {
        config::IfFocused::Back => t!("behavior-back-to-game"),
        config::IfFocused::Stay => t!("behavior-stays"),
    };
    lines
        .push(Line::from([vec![label(t!("behavior-pressed-again")), Span::styled(again, t.ok)], hint("f", t!("hint-to-change"))].concat()));
    lines.push(match &a.launch {
        Some(cmd) => {
            // La commande d'abord : l'indication « l to change » n'est ajoutée que si elle tient
            // sur la ligne (la barre du bas a toujours « l change if closed »).
            let starts = t!("behavior-starts", command = cmd.as_str());
            let mut spans = vec![label(t!("behavior-if-closed")), Span::raw(starts.clone())];
            if 4 + 17 + starts.chars().count() + 15 <= area.width as usize {
                spans.extend(hint("l", t!("hint-to-change")));
            }
            Line::from(spans)
        }
        None => Line::from(
            [
                vec![label(t!("behavior-if-closed")), Span::styled(t!("behavior-nothing-happens"), t.warn)],
                hint("l", t!("hint-to-set-command")),
            ]
            .concat(),
        ),
    });
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(block(&a.name)), area);
}

fn settings(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let list = app.settings();
    let current = app.current_setting();
    let (list_area, detail_area) = list_and_detail(area, 15);

    // Liste : un titre par section, une ligne par réglage, la valeur mise en avant.
    let label_width = list.iter().map(|s| s.title().chars().count()).max().unwrap_or(0) + 3;
    let mut items: Vec<ListItem> = Vec::new();
    // Pour les clics : quel réglage est sur chaque ligne (les titres et les blancs : aucun).
    let mut item_setting: Vec<Option<usize>> = Vec::new();
    let mut selected_item = 0;
    // Mode modification : rangée, début et largeur de « ◀ valeur ▶ » (clics sur les flèches).
    let mut edit_arrows: Option<(usize, u16, u16)> = None;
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
        let arrows_x = 1 + spans_width(std::slice::from_ref(&marker)) + label_width;
        if selected && app.setting_edit {
            edit_arrows = Some((items.len(), arrows_x as u16, spans_width(std::slice::from_ref(&value)) as u16));
        }
        items.push(ListItem::new(Line::from(vec![Span::raw(" "), marker, label, value])));
        item_setting.push(list.iter().position(|x| *x == s));
    }
    let mut state = ListState::default().with_selected(Some(selected_item));
    f.render_stateful_widget(List::new(items).block(focus_block(t!("tab-settings"))), list_area, &mut state);
    let inner = focus_block("").inner(list_area);
    for (n, which) in item_setting.iter().enumerate().skip(state.offset()) {
        let y = inner.y + (n - state.offset()) as u16;
        if y >= inner.bottom() {
            break;
        }
        if let Some(i) = which {
            hit(row(inner, y), Click::Row(crate::widgets::List::Settings, *i));
        }
        // « ◀ » et « ▶ » : par-dessus la rangée (déclarés après, donc prioritaires).
        if let Some((_, x, w)) = edit_arrows.filter(|(item, _, _)| *item == n) {
            hit(Rect { x: inner.x + x, y, width: 3, height: 1 }, Click::Adjust(-1));
            hit(Rect { x: inner.x + x + w.saturating_sub(3), y, width: 3, height: 1 }, Click::Adjust(1));
        }
    }

    // Détail : titre, une phrase, puis chaque possibilité sur sa ligne.
    // Résumé coupé à l'avance : la position de chaque choix est connue (pour les clics).
    let mut lines = vec![Line::from(Span::styled(current.title(), t.title))];
    lines.extend(wrap_words(current.summary(), content_width(detail_area)).into_iter().map(Line::from));
    // Détails toujours affichés, en gris sous la phrase (ils sont courts).
    if let Some(more) = current.more() {
        lines.extend(wrap_words(more, content_width(detail_area)).into_iter().map(muted).map(Line::from));
    }
    lines.push(Line::from(""));
    let mut choice_lines: Vec<(usize, usize)> = Vec::new();
    let mut number_line: Option<(usize, u16)> = None;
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
            // Flèches toujours là : un clic ou la molette changent la valeur.
            let value = if app.setting_edit {
                Span::styled(format!(" ◀ {value} ▶ "), t.keycap)
            } else {
                Span::styled(format!(" ◀ {value} ▶ "), t.accent.add_modifier(Modifier::BOLD))
            };
            number_line = Some((lines.len(), spans_width(std::slice::from_ref(&value)) as u16));
            lines.push(Line::from(vec![
                value,
                muted(format!("     {}", t!("setting-range", min = unit.format(min), max = unit.format(max)))),
            ]));
        }
        Kind::Info => lines.extend(about_lines(app, content_width(detail_area))),
    }
    // About : outils, chacun avec sa touche et la commande qu'il exécute dans la console.
    let mut tool_lines: Vec<(usize, char)> = Vec::new();
    if current == Setting::About {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(format!(" {}", t!("about-tools")), t.title)));
        for tool in crate::app::about_tools() {
            tool_lines.push((lines.len(), tool.key));
            // Une rangée par outil (les clics en dépendent) : la commande est raccourcie si besoin.
            let room = content_width(detail_area).saturating_sub(tool.label.chars().count() + 7);
            let command = home_short(&tool.line);
            let command = if command.chars().count() > room {
                format!("{}{}", command.chars().take(room.saturating_sub(1)).collect::<String>(), g().ellipsis)
            } else {
                command
            };
            lines.push(Line::from(vec![
                Span::raw(" "),
                Span::styled(format!(" {} ", tool.key), t.keycap),
                Span::raw(format!(" {}  ", tool.label)),
                muted(command),
            ]));
        }
    }
    lines.push(Line::from(""));
    let mut hint = Vec::new();
    if app.setting_edit {
        hint.extend(rich(t!("setting-edit-keys")));
    } else if current.kind() != Kind::Info {
        hint.extend(rich(t!("setting-change-key")));
    }
    lines.push(Line::from(hint));
    let detail_block = block(current.section().title());
    let inner = detail_block.inner(detail_area);
    for (n, i) in choice_lines {
        let y = inner.y + n as u16;
        if y < inner.bottom() {
            hit(row(inner, y), Click::Choice(i));
        }
    }
    if let Some((n, w)) = number_line {
        let y = inner.y + n as u16;
        if y < inner.bottom() {
            hit(Rect { x: inner.x, y, width: 3, height: 1 }, Click::Adjust(-1));
            hit(Rect { x: inner.x + w.saturating_sub(3), y, width: 3, height: 1 }, Click::Adjust(1));
        }
    }
    if current.kind() != Kind::Info {
        wheel_zone(detail_area, Wheel::SettingValue);
    }
    for (n, key) in tool_lines {
        let y = inner.y + n as u16;
        if y < inner.bottom() {
            hit(row(inner, y), Click::Key(Key::Char(key)));
        }
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(detail_block), detail_area);
}

// ---- console ----------------------------------------------------------------------

/// Style d'un morceau de sortie de commande.
fn tone_style(tone: crate::output::Tone) -> Style {
    use crate::output::Tone;
    let t = th();
    match tone {
        Tone::Plain => Style::new(),
        Tone::Ok => t.ok,
        Tone::Warn => t.warn,
        Tone::Bad => t.bad,
        Tone::Dim => t.muted,
        // Titre : gras, couleur du texte. Jamais la couleur des commandes (avec le thème du
        // terminal, titres et accent sont la même couleur), comme en ligne de commande.
        Tone::Heading => Style::new().add_modifier(Modifier::BOLD),
        Tone::Command => t.accent.add_modifier(Modifier::BOLD),
        Tone::Required => t.warn.add_modifier(Modifier::BOLD),
        Tone::Optional => t.ok,
    }
}

/// Lignes à l'écran : les dernières qui tiennent dans `height` rangées de `width` colonnes
/// (une ligne longue en prend plusieurs), en remontant de `scroll` lignes.
pub fn visible_output(output: &[crate::output::Line], width: usize, height: usize, scroll: usize) -> &[crate::output::Line] {
    let end = output.len().saturating_sub(scroll);
    let mut start = end;
    let mut rows = 0;
    while start > 0 {
        let need = crate::console::rows_of(&output[start - 1], width);
        if rows + need > height {
            break;
        }
        rows += need;
        start -= 1;
    }
    &output[start..end]
}

/// Barre de défilement sur le bord droit d'un cadre (`positions` : nombre de positions,
/// `at` : position actuelle depuis le haut).
fn scrollbar(f: &mut Frame, area: Rect, positions: usize, at: usize) {
    let t = th();
    let mut state = ScrollbarState::new(positions).position(at);
    let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(Some(g().scroll_track))
        .thumb_symbol(g().scroll_thumb)
        .track_style(t.border)
        .thumb_style(t.accent);
    f.render_stateful_widget(bar, area.inner(ratatui::layout::Margin { vertical: 1, horizontal: 0 }), &mut state);
}

/// Ligne de commande : le texte, le curseur, puis en gris ce que Tab ajouterait (jamais
/// un exemple trompeur : le gris est exactement la proposition en surbrillance).
fn console_input_line(c: &crate::console::Console) -> Line<'static> {
    let t = th();
    let cursor = Style::new().add_modifier(Modifier::REVERSED);
    let mut spans = vec![Span::styled(format!("{} ", g().cursor), t.accent)];
    let ghost = c.ghost().unwrap_or_default();
    let before: String = c.input.text.chars().take(c.input.cursor).collect();
    let at: Option<String> = c.input.text.chars().nth(c.input.cursor).map(String::from);
    let after: String = c.input.text.chars().skip(c.input.cursor + 1).collect();
    spans.push(Span::raw(before));
    match at {
        Some(ch) => {
            spans.push(Span::styled(ch, cursor));
            spans.push(Span::raw(after));
        }
        None if ghost.is_empty() && c.input.text.is_empty() => {
            spans.push(Span::styled(" ", cursor));
            spans.push(muted(t!("console-placeholder")));
        }
        None => {
            // Curseur posé sur le premier caractère gris.
            let mut g = ghost.chars();
            let first = g.next().map(String::from).unwrap_or_else(|| " ".into());
            spans.push(Span::styled(first, cursor.patch(t.muted)));
            spans.push(muted(g.collect::<String>()));
        }
    }
    Line::from(spans)
}

/// Onglet Console : sortie des commandes, liste des commandes (filtrée en tapant) avec le
/// détail de celle en surbrillance, ligne de commande.
fn console(f: &mut Frame, app: &App, area: Rect) {
    let t = th();
    let c = &app.console;
    let show_list = c.job.is_none() && !c.entries.is_empty();
    // Liste : rangées utiles (titres de groupes quand rien n'est tapé) ; elle a la priorité,
    // la sortie garde au moins 4 lignes.
    let headings = c.input.text.is_empty();
    // Chaque groupe : son titre, et une ligne vide avant (sauf le premier).
    let groups = if headings { c.entries.iter().map(|e| e.group).collect::<std::collections::BTreeSet<_>>().len() } else { 0 };
    let row_count = if show_list { c.entries.len() + (2 * groups).saturating_sub(1) } else { 0 };
    // Un résultat à lire : la liste n'en prend que la moitié.
    let room = area.height.saturating_sub(3 + 4);
    let cap = if c.output.is_empty() { room } else { room / 2 };
    let list_h = if show_list { (row_count as u16 + 2).min(cap).max(4) } else { 0 };
    let [out_area, list_area, input_area] =
        Layout::vertical([Constraint::Min(3), Constraint::Length(list_h), Constraint::Length(3)]).areas(area);
    let with_detail = list_area.width >= 80;
    let [list_rect, detail_rect] = if with_detail {
        Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(list_area)
    } else {
        [list_area, Rect::default()]
    };
    let list_inner_w = list_rect.width.saturating_sub(2) as usize;
    let mut rows: Vec<(Option<usize>, Line)> = Vec::new();
    if show_list {
        // Colonne des formes : la plus longue, sans dépasser la moitié de la place.
        let width = (c.entries.iter().map(|e| e.form.chars().count()).max().unwrap_or(0) + 2).min(list_inner_w / 2).max(8);
        let mut group = None;
        for (i, e) in c.entries.iter().enumerate() {
            if headings && group != Some(e.group) {
                if group.is_some() {
                    rows.push((None, Line::default()));
                }
                group = Some(e.group);
                // Titre de groupe : gras, couleur du texte, suivi d'un trait discret jusqu'au bord.
                let title = format!(" {} ", e.group.title());
                let rule = g().rule.repeat(list_inner_w.saturating_sub(title.chars().count()));
                rows.push((None, Line::from(vec![Span::styled(title, tone_style(crate::output::Tone::Heading)), muted(rule)])));
            }
            // Sélection toujours visible (avec ou sans le focus, la molette la déplace aussi).
            let selected = i == c.sel;
            // Thème sans fond de sélection (couleurs du terminal) : barre inversée d'une seule
            // couleur, sinon la ligne choisie ne se distingue que par « ▶ ».
            let bar = selected && t.selected.bg.is_none();
            let style = if bar {
                Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
            } else if selected {
                t.selected
            } else {
                Style::new()
            };
            let tone_or_bar = |s: Style| if bar { style } else { s.patch(style) };
            let marker = if selected { format!("{} ", g().cursor) } else { "  ".to_string() };
            // Forme trop longue : coupée avec « … » (le détail la montre en entier).
            let form: String = if e.form.chars().count() > width.saturating_sub(1) {
                format!("{}{}", e.form.chars().take(width.saturating_sub(2)).collect::<String>(), g().ellipsis)
            } else {
                e.form.clone()
            };
            // Forme colorée : commande, <obligatoire>, [facultatif] ; complétée jusqu'à la colonne.
            let mut spans = vec![Span::raw(" "), Span::styled(marker, tone_or_bar(t.accent))];
            let used = form.chars().count();
            for (tone, text) in crate::console::form_spans(&form) {
                spans.push(Span::styled(text, tone_or_bar(tone_style(tone))));
            }
            spans.push(Span::styled(" ".repeat(width.saturating_sub(used)), style));
            // La barre va jusqu'au bord : description complétée par des espaces.
            let help_room = list_inner_w.saturating_sub(1 + 2 + width);
            let help = if bar { format!("{:<help_room$}", e.help) } else { e.help.clone() };
            spans.push(Span::styled(help, tone_or_bar(t.muted)));
            rows.push((Some(i), Line::from(spans)));
        }
    }

    // Sortie.
    let out_block = block(t!("tab-console"));
    let inner = out_block.inner(out_area);
    // Place notée pour borner le défilement ; jamais plus haut que le début.
    c.view.set((inner.width, inner.height));
    let scroll = c.scroll.min(crate::console::max_scroll(&c.output, inner.width as usize, inner.height as usize));
    let lines: Vec<Line> = if c.output.is_empty() {
        vec![Line::from(muted(t!("console-welcome")))]
    } else {
        visible_output(&c.output, inner.width as usize, inner.height as usize, scroll)
            .iter()
            .map(|l| Line::from(l.spans.iter().map(|(tone, text)| Span::styled(text.clone(), tone_style(*tone))).collect::<Vec<_>>()))
            .collect()
    };
    let out_block = if scroll > 0 { out_block.title_bottom(muted(format!(" {} ", t!("console-scrolled", n = scroll)))) } else { out_block };
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(out_block), out_area);
    wheel_zone(out_area, Wheel::Output);
    // Plus de lignes que de place : une barre montre où l'on est (PgUp/PgDn, molette).
    let shown = visible_output(&c.output, inner.width as usize, inner.height as usize, scroll).len();
    if c.output.len() > shown {
        let top = c.output.len().saturating_sub(scroll + shown);
        scrollbar(f, out_area, c.output.len().saturating_sub(shown) + 1, top);
    }

    // Liste et détail côte à côte (le détail disparaît si la place manque).
    if show_list {
        let title = if headings { t!("console-commands") } else { t!("console-suggestions") };
        // Légende des couleurs, sur le bord bas de la liste.
        let legend = Line::from(vec![
            Span::raw(" "),
            Span::styled(format!("<{}>", t!("console-detail-required")), tone_style(crate::output::Tone::Required)),
            Span::raw("  "),
            Span::styled(format!("[{}]", t!("console-detail-optional")), tone_style(crate::output::Tone::Optional)),
            Span::raw("  "),
            Span::styled("›", tone_style(crate::output::Tone::Command)),
            muted(format!(" {} ", t!("console-legend-more"))),
        ]);
        let list_block = block(title).title_bottom(legend);
        let inner = list_block.inner(list_rect);
        f.render_widget(list_block, list_rect);
        // Défilement : la rangée en surbrillance reste visible.
        let sel_row = rows.iter().position(|(i, _)| *i == Some(c.sel)).unwrap_or(0);
        let h = inner.height as usize;
        let offset = if sel_row >= h { sel_row + 1 - h } else { 0 };
        for (n, (idx, line)) in rows.iter().skip(offset).take(h).enumerate() {
            let r = Rect { y: inner.y + n as u16, height: 1, ..inner };
            if let Some(i) = idx {
                hit(r, Click::Suggestion(*i));
            }
            f.render_widget(Paragraph::new(line.clone()), r);
        }
        wheel_zone(list_rect, Wheel::List);
        if rows.len() > h {
            scrollbar(f, list_rect, rows.len().saturating_sub(h) + 1, offset);
        }
        if with_detail {
            if let Some(e) = c.selected() {
                let detail: Vec<Line> = crate::console::details(&e.path, &c.dynamic)
                    .iter()
                    .map(|l| {
                        Line::from(l.spans.iter().map(|(tone, text)| Span::styled(text.clone(), tone_style(*tone))).collect::<Vec<_>>())
                    })
                    .collect();
                let width = detail_rect.width.saturating_sub(2).max(1) as usize;
                let rows_needed: usize = detail.iter().map(|l| l.width().div_ceil(width).max(1)).sum();
                let max_scroll = rows_needed.saturating_sub(detail_rect.height.saturating_sub(2) as usize) as u16;
                c.detail_max.set(max_scroll);
                let scroll = c.detail_scroll.min(max_scroll);
                f.render_widget(
                    Paragraph::new(detail).wrap(Wrap { trim: false }).scroll((scroll, 0)).block(block(t!("console-details"))),
                    detail_rect,
                );
                wheel_zone(detail_rect, Wheel::Details);
                if max_scroll > 0 {
                    scrollbar(f, detail_rect, max_scroll as usize + 1, scroll as usize);
                }
            }
        }
    }

    // Ligne de commande ; pendant une commande, ce qui tourne et comment l'arrêter.
    let title = match &c.job {
        Some(job) => {
            let frames = g().spinner;
            let i = (job.started.elapsed().as_millis() / 100) as usize % frames.len();
            let how = if job.cancellable {
                t!("console-running-stop", command = job.line.as_str())
            } else {
                t!("console-running", command = job.line.as_str())
            };
            format!("{} {how}", frames[i])
        }
        None => t!("console-input-title").to_string(),
    };
    hit(input_area, Click::ConsoleInput);
    if c.focused {
        f.render_widget(Paragraph::new(console_input_line(c)).block(focus_block(&title)), input_area);
    } else {
        let hint = Line::from(vec![Span::styled(format!("{} ", g().cursor), t.muted), muted(t!("console-input-unfocused"))]);
        f.render_widget(Paragraph::new(hint).block(block(&title)), input_area);
    }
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
    let installed = if app.about.installed.is_empty() { t!("about-not-installed").to_string() } else { home_short(&app.about.installed) };
    let mut lines = vec![
        Line::from(vec![Span::styled(" Controller Desktop Switcher ", t.title), Span::styled(env!("CARGO_PKG_VERSION"), t.accent)]),
        Line::from(""),
    ];
    for (label, value) in [
        (t!("about-system"), app.about.system.clone()),
        (
            t!("about-terminal"),
            format!("{}{}", app.probe.terminal.as_deref().map(|t| format!("{t}, ")).unwrap_or_default(), app.terminal.describe()),
        ),
        (t!("about-installed"), installed),
        (t!("about-updates"), t!("about-updates-value", mode = Setting::Updates.value_text(&app.config))),
        (t!("about-settings-file"), home_short(&app.config_path.display().to_string())),
        (t!("about-user-guide"), app.about.guide.clone()),
        (t!("about-diagnostics"), "cds report -o report.txt".into()),
    ] {
        lines.extend(row(label, value));
    }
    lines
}

// ---- fenêtres surgissantes ----------------------------------------------------

fn gesture_line(g: GestureSpec) -> Line<'static> {
    let mut spans = vec![muted(format!("{}  ", t!("wizard-gesture")))];
    spans.extend(gesture_keys(g, true, true));
    spans.push(muted(format!("  {}", gesture_meaning(g))));
    Line::from(spans)
}

/// Pendant le choix d'un bouton : prévenir s'il n'y a aucune manette (ou si elle vient d'être débranchée).
fn no_controller_hint(app: &App, lines: &mut Vec<Line<'static>>) {
    if app.controllers.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(t!("wizard-no-controller"), th().warn)));
    }
}

fn wizard(f: &mut Frame, over: Rect, app: &App, w: &Wizard) {
    let t = th();
    let mut lines: Vec<Line> = Vec::new();
    // Liste de choix de l'étape : (première ligne, nombre), pour les clics.
    let mut list: Option<(usize, usize)> = None;
    match w {
        Wizard::Button => {
            lines.push(Line::from(Span::styled(t!("wizard-press-button"), t.title)));
            lines.push(Line::from(muted(t!("wizard-paused"))));
            no_controller_hint(app, &mut lines);
        }
        Wizard::Gesture { button, sel } => {
            lines.push(Line::from([vec![muted(format!("{}  ", t!("wizard-button")))], cap(*button)].concat()));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(t!("wizard-how-press"), t.title)));
            let gestures = crate::app::gesture_choices();
            list = Some((lines.len(), gestures.len()));
            lines.extend(choices(&owned(&gestures), *sel));
        }
        Wizard::Hold { button } => {
            lines.push(Line::from([vec![muted(format!("{} ", t!("wizard-combo-with")))], cap(*button)].concat()));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(t!("wizard-press-hold"), t.title)));
            lines.push(Line::from(muted(t!("wizard-hold-example"))));
            no_controller_hint(app, &mut lines);
        }
        Wizard::Emergency { first } => {
            match first {
                None => lines.push(Line::from(Span::styled(t!("wizard-emergency-first"), t.title))),
                Some(b) => {
                    lines.push(Line::from([vec![muted(format!("{}  ", t!("wizard-emergency-first-was")))], cap(*b)].concat()));
                    lines.push(Line::from(""));
                    lines.push(Line::from(Span::styled(t!("wizard-emergency-second"), t.title)));
                }
            }
            lines.push(Line::from(muted(t!("wizard-emergency-note"))));
            no_controller_hint(app, &mut lines);
        }
        Wizard::Action { gesture, sel } => {
            lines.push(gesture_line(*gesture));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(t!("wizard-what"), t.title)));
            let actions = app.action_choices();
            list = Some((lines.len(), actions.len()));
            lines.extend(choices(&owned(&actions), *sel));
        }
        Wizard::Number { gesture, digits } => {
            lines.push(gesture_line(*gesture));
            lines.push(Line::from(""));
            lines.push(Line::from(heading(t!("wizard-workspace-number"))));
            lines.push(text_input(&crate::app::TextInput::new(digits.clone()), "3"));
        }
        Wizard::App { gesture, sel } => {
            lines.push(gesture_line(*gesture));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(t!("wizard-which-app"), t.title)));
            let names: Vec<String> = app.config.apps.iter().map(|a| a.name.clone()).collect();
            list = Some((lines.len(), names.len()));
            lines.extend(choices(&names, *sel));
        }
    }
    let copy = lines.clone();
    let title = if matches!(w, Wizard::Emergency { .. }) { t!("wizard-emergency-title") } else { t!("wizard-title") };
    let inner = popup(f, over, title, t.focus, lines, 62);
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
            lines.push(Line::from(Span::styled(t!("form-pick-window"), t.title)));
            lines.push(Line::from(""));
            let labels: Vec<String> = list
                .iter()
                .filter_map(|&i| app.windows.get(i))
                .map(|w| format!("{:<24} {}", w.class, w.title.chars().take(34).collect::<String>()))
                .collect();
            rows_at = Some((lines.len(), labels.len()));
            lines.extend(choices(&labels, *sel));
            t!("form-add-app-title")
        }
        AppForm::Edit { index, field, input } => {
            let name = app.config.apps.get(*index).map(|a| a.name.clone()).unwrap_or_default();
            match field {
                Field::Name => lines.push(Line::from(Span::styled(t!("form-new-name", name = name.as_str()), t.title))),
                Field::Launch => {
                    lines.push(Line::from(Span::styled(t!("form-launch-command", name = name.as_str()), t.title)));
                    lines.push(Line::from(muted(t!("form-launch-empty"))));
                }
            }
            lines.push(Line::from(""));
            let example = match field {
                Field::Name => "Discord",
                Field::Launch => "discord",
            };
            lines.push(text_input(input, example));
            match field {
                Field::Name => t!("form-rename-title"),
                Field::Launch => t!("behavior-if-closed"),
            }
        }
        AppForm::Remove { app: index, items, sel, marked } => {
            let name = app.config.apps.get(*index).map(|a| a.name.clone()).unwrap_or_default();
            lines.push(Line::from(Span::styled(t!("form-remove-which", name = name.as_str()), t.title)));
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
                0 => muted(t!("form-remove-none-selected")),
                n => Span::styled(t!("form-remove-selected", n = n, total = marked.len(), name = name.as_str()), t.warn),
            }));
            t!("form-remove-title")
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
        Key::Esc => t!("key-esc").into(),
        Key::Enter => t!("key-enter").into(),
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
                ServiceState::Running | ServiceState::Starting => Line::from(muted(t!("quit-service-keeps-running"))),
                ServiceState::NotInstalled => Line::from(muted(t!("quit-service-not-installed"))),
                _ => Line::from(Span::styled(t!("quit-service-stopped"), t.warn)),
            });
            if app.dirty() && !app.autosave() {
                lines.push(Line::from(Span::styled(t!("quit-unsaved"), t.warn)));
            } else if app.dirty() {
                lines.push(Line::from(muted(t!("quit-saved-first"))));
            }
            // Titre : l'application ; la question dit « fermer » et le bouton « quitter » (pas
            // trois fois le même mot).
            ("Controller Desktop Switcher", t.focus)
        }
        Confirm::Reset => (t!("dialog-reset-title"), t.warn),
        Confirm::Command => (t!("dialog-run-title"), t.warn),
        Confirm::RemoveAppShortcuts(_) => (t!("dialog-remove-title"), t.warn),
        Confirm::DeleteShortcut(_) | Confirm::DeleteApp(_) => (t!("dialog-delete-title"), t.bad),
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
    let mut lines: Vec<Line> = vec![Line::from(Span::styled(t!("help-tab-title", tab = app.tab.title()), t.title)), Line::from("")];
    for (k, text) in app.help_lines() {
        if k.is_empty() {
            lines.push(Line::from(muted(text)));
        } else {
            lines.push(Line::from(vec![Span::styled(format!("{:<14}", crate::i18n::keys(k)), t.accent), Span::raw(text)]));
        }
    }
    let inner = popup(f, over, t!("help-title"), t.focus, lines, 96);
    modal(inner);
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod preview;
