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
    let bar =
        Scrollbar::new(ScrollbarOrientation::VerticalRight).begin_symbol(None).end_symbol(None).track_style(t.border).thumb_style(t.accent);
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
        for needle in
            ["General", "Controller", "Emergency switch", "View + Menu", "Behavior", "Linux (Hyprland)", "Double-click speed", "300 ms"]
        {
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
        assert!(s.contains("fetched with git"), "details always shown\n{s}");
        a.setting_sel = a.settings().len() - 1;
        a.about =
            crate::app::About { system: "Arch Linux".into(), installed: "0.11.0.r48.g820d2d1-1".into(), guide: "/usr/share/doc/x".into() };
        let s = screen(&a);
        for needle in ["Arch Linux", "0.11.0.r48.g820d2d1-1", "cds update --check", "cds report -o report.txt", "/usr/share/doc/x"] {
            assert!(s.contains(needle), "About misses {needle:?}\n{s}");
        }
        a.windows_mode = true;
        // Section Windows sélectionnée : la liste défile jusqu'à elle.
        a.setting_sel = a.settings().iter().position(|x| *x == Setting::FocusAssist).unwrap();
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
        ("l", "change if closed"),
        ("f", "change pressed again"),
        ("d", "delete app"),
        ("Esc", "cancel"),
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
        assert!(wide.contains("Enter add shortcut") && wide.contains("f change pressed again") && !wide.contains('…'), "{wide:?}");
        let medium = bar_text(&command_bar(&APPS, &GLOBALS, 150));
        assert!(
            medium.contains("x remove ") && medium.contains("f pressed again") && !medium.contains('…'),
            "shortened descriptions first: {medium:?}"
        );
        let usual = bar_text(&command_bar(&APPS, &GLOBALS, 110));
        assert!(
            usual.contains("x remove ") && usual.contains("Esc cancel") && usual.contains('…') && !usual.contains("d delete"),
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
        assert!(s.contains("Close the cds window?") && s.contains("keeps running") && s.contains("q quit"), "{s}");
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
    #[test]
    fn console_screen_suggestions_and_clicks() {
        let mut a = app();
        a.on_key(Key::Char('5'));
        let s = screen(&a);
        assert!(s.contains("5 Console") && s.contains("Press Enter (or click here) to type a command"), "no focus yet\n{s}");
        // Toutes les commandes dès le départ, groupées, avec leur forme et le détail.
        for needle in ["Commands", "Service", "Diagnostics", "logs [-f] [-n N]", "config ›", "action <action> [app|number]", "Details"] {
            assert!(s.contains(needle), "{needle}\n{s}");
        }
        click(&mut a, "Press Enter (or click here)", false);
        assert!(a.console.focused, "a click on the command line gives it the focus");
        for c in "conf".chars() {
            a.on_key(Key::Char(c));
        }
        let s = screen(&a);
        assert!(s.contains("conf") && s.contains("ig"), "the grey rest of the suggestion\n{s}");
        click(&mut a, "config ›", false);
        assert_eq!(a.console.input.text, "config ", "a click takes the suggestion");
        let s = screen(&a);
        assert!(s.contains("reset [-y]") && s.contains("channel"), "{s}");
        click(&mut a, "show", true);
        assert!(a.console.job.is_some() || a.console.output.iter().any(|l| l.text().contains("config show")), "double click runs it");
        a.console.shutdown();
        a.console.print((0..80).map(|i| crate::output::Line::plain(format!("line {i}"))));
        let s = screen(&a);
        assert!(s.contains("line 79") && !s.contains("line 0 "), "the end of the output is shown\n{s}");
        a.on_wheel(true, None);
        assert!(screen(&a).contains("lines below"), "scrolled up: says there is more below");
        click(&mut a, "1 Dashboard", false);
        assert_eq!(a.tab, Tab::Dashboard, "a click on a tab leaves the console");
    }

    #[test]
    fn about_shows_clickable_tools() {
        let mut a = app();
        a.on_key(Key::Char('4'));
        a.setting_sel = a.settings().len() - 1;
        let s = screen(&a);
        assert!(s.contains("Tools") && s.contains("Check the configuration") && s.contains("update --check"), "{s}");
        click(&mut a, "Show the configuration file", false);
        assert_eq!(a.tab, Tab::Console);
        assert_eq!(a.console.history.entries.last().map(String::as_str), Some("config show"));
        a.console.shutdown();
    }

    #[test]
    fn console_list_shows_the_choice_and_its_groups() {
        let mut a = app();
        a.on_key(Key::Char('5'));
        a.on_key(Key::Down);
        a.on_key(Key::Down);
        assert!(!a.console.focused, "arrows choose without giving the focus");
        let s = screen(&a);
        let rows: Vec<&str> = s.lines().collect();
        let chosen = rows.iter().find(|l| l.contains("▶ stop")).unwrap_or_else(|| panic!("the chosen command is marked\n{s}"));
        assert!(chosen.contains("Stop the background service"), "{chosen}");
        // Un groupe : ligne vide, puis son titre suivi d'un trait.
        let at = rows.iter().position(|l| l.contains(" Diagnostics ─")).unwrap_or_else(|| panic!("heading with a rule\n{s}"));
        assert!(
            rows[at - 1].split('│').nth(1).is_some_and(|cell| !cell.chars().any(char::is_alphanumeric)),
            "blank line before the group\n{s}"
        );
        // Titres et commandes : jamais le même style (avec le thème du terminal, titre = accent).
        let buf = render(&a);
        let find = |text: &str| {
            (0..buf.area.height)
                .find_map(|y| {
                    let line: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect();
                    line.find(text).map(|byte| (line[..byte].chars().count() as u16, y))
                })
                .unwrap()
        };
        let (hx, hy) = find(" Diagnostics ─");
        let (cx, cy) = find("check ");
        assert_ne!(buf[(hx + 1, hy)].fg, buf[(cx, cy)].fg, "a group title does not look like a command");
        a.on_key(Key::Enter);
        assert!(a.console.focused && a.console.selected().is_some_and(|e| e.form == "stop"), "Enter keeps the chosen command");
    }

    #[test]
    fn console_scrolls_where_the_mouse_is() {
        use crate::widgets::Wheel;
        let mut a = app();
        a.on_key(Key::Char(':'));
        a.console.print((0..80).map(|i| crate::output::Line::plain(format!("line {i}"))));
        let s = screen(&a);
        assert!(s.contains('█'), "a scrollbar shows there is more\n{s}");
        a.on_wheel(true, Some(Wheel::Output));
        assert_eq!(a.console.scroll, 3, "wheel over the results scrolls them");
        a.on_key(Key::PageUp);
        assert_eq!(a.console.scroll, 13, "PgUp too");
        a.on_key(Key::PageDown);
        a.on_key(Key::PageDown);
        assert_eq!(a.console.scroll, 0, "back to the end");
        // Remonter bien plus que nécessaire : on s'arrête au début, rien ne disparaît.
        for _ in 0..100 {
            a.on_wheel(true, Some(Wheel::Output));
        }
        let top = screen(&a);
        assert!(top.contains("line 0 ") || top.contains("line 0│") || top.contains("line 0\n"), "the first line is shown\n{top}");
        let stopped = a.console.scroll;
        a.on_wheel(true, Some(Wheel::Output));
        assert_eq!(a.console.scroll, stopped, "no more scrolling once the top is shown");
        assert_eq!(screen(&a), top, "and nothing disappears");
        a.on_key(Key::PageDown);
        assert!(a.console.scroll < stopped, "one PgDn goes back down at once");
        // Peu de lignes (tout tient) : rien à faire défiler.
        a.console.output.truncate(3);
        a.console.scroll = 0;
        screen(&a);
        a.on_wheel(true, Some(Wheel::Output));
        assert_eq!(a.console.scroll, 0);
        a.console.print((0..80).map(|i| crate::output::Line::plain(format!("line {i}"))));
        screen(&a);
        let sel = a.console.sel;
        a.on_wheel(false, Some(Wheel::List));
        assert_eq!(a.console.sel, sel + 1, "wheel over the list moves in it");
        a.on_wheel(false, Some(Wheel::Details));
        assert_eq!(a.console.detail_scroll, 0, "details that fit do not scroll");
        a.console.detail_max.set(3); // détail plus long que sa place
        a.on_wheel(false, Some(Wheel::Details));
        assert_eq!(a.console.detail_scroll, 2, "wheel over the details scrolls them");
        a.on_wheel(false, Some(Wheel::Details));
        assert_eq!(a.console.detail_scroll, 3, "up to their end, not further");
        a.on_wheel(false, Some(Wheel::List));
        assert_eq!(a.console.detail_scroll, 0, "another command: its details from the top");
    }

    #[test]
    fn console_fits_a_narrow_terminal() {
        let mut a = app();
        a.on_key(Key::Char(':'));
        let mut term = Terminal::new(TestBackend::new(40, 24)).unwrap();
        term.draw(|f| draw(f, &a)).unwrap();
        let buf = term.backend().buffer().clone();
        let text: String = (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n")
            .collect();
        assert!(
            text.contains("Command") && text.contains("▶ status") && text.contains("Commands"),
            "list and command line visible\n{text}"
        );
        assert!(text.contains("Show the") || text.contains("Sh"), "explanations still visible\n{text}");
    }

    #[test]
    fn long_output_lines_take_several_rows() {
        use crate::output::Line as L;
        let out = vec![L::plain("a"), L::plain("b".repeat(25)), L::plain("c")];
        assert_eq!(visible_output(&out, 10, 4, 0).len(), 2, "the long line needs 3 rows: only it and the last fit");
        assert_eq!(visible_output(&out, 10, 10, 0).len(), 3);
        assert_eq!(visible_output(&out, 10, 10, 1).last().unwrap().text(), "b".repeat(25), "scrolled by one line");
    }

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

    /// Clic sur chaque « ◀ » / « ▶ » visible : les zones de clic qui s'y trouvent.
    fn arrow_clicks(a: &App) -> Vec<crate::widgets::Click> {
        let buf = render(a);
        let hits = take_hits();
        let mut out = Vec::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                if matches!(buf[(x, y)].symbol(), "◀" | "▶") {
                    out.extend(hits.find(x, y));
                }
            }
        }
        out
    }

    #[test]
    fn settings_values_change_with_the_mouse() {
        use crate::settings::Setting;
        use crate::widgets::{Click, Wheel};
        let mut a = app();
        a.on_key(Key::Char('4'));
        a.setting_sel = a.settings().iter().position(|s| *s == Setting::RateLimit).unwrap();
        let before = Setting::RateLimit.number(&a.config);
        // Panneau de droite : flèches toujours cliquables.
        let clicks = arrow_clicks(&a);
        assert!(clicks.contains(&Click::Adjust(-1)) && clicks.contains(&Click::Adjust(1)), "{clicks:?}");
        a.on_click(Click::Adjust(1), false);
        assert!(Setting::RateLimit.number(&a.config) > before, "▶ raises the value");
        // Molette au-dessus du panneau de droite : change la valeur ; au-dessus de la liste : choisit.
        let now = Setting::RateLimit.number(&a.config);
        a.on_wheel(false, Some(Wheel::SettingValue));
        assert!(Setting::RateLimit.number(&a.config) < now, "wheel down lowers it");
        let sel = a.setting_sel;
        a.on_wheel(false, None);
        assert_ne!(a.setting_sel, sel, "over the list the wheel moves between settings");
        // Mode modification : les flèches de la liste aussi.
        a.setting_sel = sel;
        a.on_key(Key::Enter);
        assert!(a.setting_edit);
        let in_edit = arrow_clicks(&a);
        assert!(in_edit.iter().filter(|c| **c == Click::Adjust(1)).count() >= 2, "list and panel arrows: {in_edit:?}");
        // Un réglage à choix : la molette passe au choix suivant.
        a.on_key(Key::Enter);
        a.setting_sel = a.settings().iter().position(|s| *s == Setting::Mouse).unwrap();
        a.on_wheel(false, Some(Wheel::SettingValue));
        assert!(Config::defaults().mouse && !a.config.mouse, "the choice changed (on → off)");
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

    #[test]
    fn the_whole_interface_switches_to_french_at_once() {
        let mut a = app();
        let english = screen(&a);
        assert!(english.contains("Your shortcuts") && english.contains("Tab tabs"), "{english}");
        // Le réglage change : l'image suivante est en français, sans redémarrer.
        a.config.language = config::Language::French;
        let s = screen(&a);
        for needle in ["Tableau de bord", "Vos raccourcis", "Manettes", "Activité", "Tab onglets", "? aide", "q quitter", "double appui"] {
            assert!(s.contains(needle), "missing {needle:?}\n{s}");
        }
        a.on_key(Key::Char('4'));
        let s = screen(&a);
        assert!(s.contains("Réglages") && s.contains("Langue") && s.contains("Français"), "{s}");
        // Questions : touche o pour « oui », et Entrée / Échap traduits.
        a.on_key(Key::Char('2'));
        a.on_key(Key::Char('d'));
        let s = screen(&a);
        assert!(s.contains("o  Oui") && s.contains("n  Non") && s.contains("Entrée valider") && s.contains("Échap annuler"), "{s}");
        a.on_key(Key::Char('o'));
        assert_eq!(a.config.shortcuts.len(), 2, "o confirms in French");
        a.config.language = config::Language::English;
        assert!(screen(&a).contains("Your shortcuts") || screen(&a).contains("Shortcuts"), "and back to English");
        crate::i18n::set(crate::i18n::Lang::En);
    }

    #[test]
    fn french_never_overflows_the_bottom_bar_or_the_panels() {
        let mut a = app();
        a.config.language = config::Language::French;
        for width in [140u16, 100, 80, 60] {
            for tab in ['1', '2', '3', '4'] {
                a.on_key(Key::Char(tab));
                let mut term = Terminal::new(TestBackend::new(width, 40)).unwrap();
                term.draw(|f| draw(f, &a)).unwrap();
                let buf = term.backend().buffer().clone();
                let bar: String = (0..width).map(|x| buf[(x, 39)].symbol().to_string()).collect();
                assert!(bar.contains('q') && bar.contains("Échap") || !bar.contains("Esc"), "{width} {tab}: {bar:?}");
                assert!(bar.trim_end().chars().count() <= width as usize);
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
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
        a.on_key(Key::Char('4'));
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
        a.on_key(Key::Char('4'));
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
