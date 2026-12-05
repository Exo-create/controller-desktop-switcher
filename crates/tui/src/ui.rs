//! Affichage (ratatui). Aucune logique ici : tout vient de `App`.
//!
//! Couleurs : uniquement par `theme` (sens fixe : bleu = sélection et touches,
//! jaune plein = bouton de manette, vert = OK, rouge = problème, gris clair =
//! secondaire). Chaque couleur d'état est doublée d'un texte ou d'un symbole.

use std::cell::Cell as FlagCell;
use std::time::Instant;

use config::{GestureSpec, Target};
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Clear, List, ListItem, ListState, Padding, Paragraph, Row, Table, TableState, Wrap,
};
use ratatui::Frame;

use crate::app::{gesture_meaning, gesture_notation, short_name, App, AppForm, Confirm, Field, ServiceState, Tab, Wizard, GESTURE_CHOICES};
use crate::fonts::Shape;
use crate::notify::Level;
use crate::settings::{Kind, Setting};
use crate::theme::{self, Badge, Theme};

fn th() -> &'static Theme {
    theme::get()
}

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

thread_local! {
    /// Apparence arrondie (pastilles Nerd Font) pour l'image en cours de dessin.
    /// Par fil : le dessin se fait sur un seul fil, et les tests en parallèle ne se gênent pas.
    static ROUNDED: FlagCell<bool> = const { FlagCell::new(false) };
}

fn rounded() -> bool {
    ROUNDED.with(FlagCell::get)
}

/// Demi-cercles Powerline (Nerd Font) : U+E0B6 à gauche, U+E0B4 à droite.
const CAP_LEFT: &str = "\u{e0b6}";
const CAP_RIGHT: &str = "\u{e0b4}";

/// Pastille : texte sur fond coloré, bouts arrondis si la police le permet.
fn pill(text: impl Into<String>, style: Style) -> Vec<Span<'static>> {
    let text = text.into();
    match style.bg {
        Some(bg) if rounded() => {
            vec![Span::styled(CAP_LEFT, Style::new().fg(bg)), Span::styled(text, style), Span::styled(CAP_RIGHT, Style::new().fg(bg))]
        }
        _ => vec![Span::styled(format!(" {text} "), style)],
    }
}

fn border_type() -> BorderType {
    if rounded() {
        BorderType::Rounded
    } else {
        BorderType::Plain
    }
}

pub fn draw(f: &mut Frame, app: &App) {
    ROUNDED.with(|r| r.set(app.shape().0 == Shape::Rounded));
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

/// Bouton de manette affiché comme une touche arrondie : (R3).
fn cap(t: Target) -> Vec<Span<'static>> {
    pill(short_name(t), th().keycap)
}

/// Bouton dans une liste : texte ambre en gras, sans fond. Une pastille pleine
/// occupe toute la hauteur de la ligne : sur deux lignes voisines, elles se
/// toucheraient (un terminal ne sait pas faire d'interligne).
fn cap_outline(t: Target) -> Vec<Span<'static>> {
    vec![Span::styled(short_name(t), th().warn.add_modifier(ratatui::style::Modifier::BOLD))]
}

/// Touches d'un geste, partout la même notation : « R3 », « R3 ×2 », « View + R3 ».
/// `pills` : touches pleines (ligne isolée) ; sinon texte ambre (listes : deux pastilles
/// pleines sur deux lignes voisines se toucheraient). Inactif : grisé.
fn gesture_keys(g: GestureSpec, pills: bool, active: bool) -> Vec<Span<'static>> {
    let one = |t: Target| -> Vec<Span<'static>> {
        if !active {
            vec![Span::styled(short_name(t), off_style())]
        } else if pills {
            cap(t)
        } else {
            cap_outline(t)
        }
    };
    match g {
        GestureSpec::Single(t) => one(t),
        GestureSpec::Double(t) => [one(t), vec![muted(" ×2")]].concat(),
        GestureSpec::Combo { hold, button } => [one(hold), vec![muted(" + ")], one(button)].concat(),
    }
}

fn spans_width(spans: &[Span]) -> usize {
    spans.iter().map(Span::width).sum()
}

/// Un raccourci dans une liste : son geste, s'il agit, et ce qu'il fait (absent quand
/// la liste appartient déjà à une app).
struct ShortcutItem {
    gesture: GestureSpec,
    active: bool,
    action: Option<Vec<Span<'static>>>,
}

/// Liste de raccourcis en colonnes alignées : touches, geste, puis action. Un seul rendu
/// pour tous les écrans, quel que soit le nombre de raccourcis.
fn shortcut_rows(items: &[ShortcutItem]) -> Vec<Vec<Span<'static>>> {
    let keys: Vec<Vec<Span>> = items.iter().map(|i| gesture_keys(i.gesture, false, i.active)).collect();
    let keys_w = keys.iter().map(|k| spans_width(k)).max().unwrap_or(0);
    let meaning_w = items.iter().map(|i| gesture_meaning(i.gesture).chars().count()).max().unwrap_or(0);
    items
        .iter()
        .zip(keys)
        .map(|(item, mut row)| {
            row.push(Span::raw(" ".repeat(keys_w - spans_width(&row) + 3)));
            let meaning = gesture_meaning(item.gesture);
            match &item.action {
                Some(action) => {
                    row.push(muted(format!("{meaning:<meaning_w$}")));
                    row.push(muted("  →  "));
                    row.extend(action.iter().cloned());
                }
                None => row.push(muted(meaning)),
            }
            row
        })
        .collect()
}

/// Cadre arrondi, bordure discrète.
fn block(title: &str) -> Block<'static> {
    Block::bordered()
        .border_type(border_type())
        .border_style(th().border)
        .padding(Padding::horizontal(1))
        .title(Span::styled(format!(" {title} "), th().title))
}

/// Cadre principal de l'onglet (celui où l'on agit) : bordure bleue.
fn focus_block(title: &str) -> Block<'static> {
    block(title).border_style(th().focus)
}

fn muted(text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), th().muted)
}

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
        if *tab == app.tab {
            tabs.extend(pill(label, t.badge(Badge::Accent)));
        } else {
            tabs.push(muted(format!(" {label} ")));
        }
        tabs.push(Span::raw("  "));
    }
    f.render_widget(Paragraph::new(Line::from(tabs)), left);
    f.render_widget(Paragraph::new(badges).alignment(Alignment::Right), right);
}

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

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
            let i = (now.saturating_duration_since(n.at).as_millis() / 100) as usize % SPINNER.len();
            (t.warn, SPINNER[i].to_string())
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
    f.render_widget(Paragraph::new(vec![Line::from(Span::styled("▌", on(style))); 3]).style(on(Style::new())), area);
    let mut spans = vec![
        Span::styled("▌", on(style)),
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
    let bar = command_bar(&app.footer_keys(), &app.global_keys(), area.width as usize);
    f.render_widget(Paragraph::new(bar), keys_area);
}

/// Espace entre deux commandes, et écart minimal entre les deux zones de la barre.
const KEY_GAP: usize = 3;
const ZONE_GAP: usize = 4;

/// Description raccourcie quand la place manque.
fn short_label(label: &str) -> &str {
    match label {
        "stop service" => "stop",
        "restart service" => "restart",
        "start service" => "start",
        "add shortcut" => "shortcut",
        "add app" => "add",
        "remove shortcut" => "remove",
        "launch command" => "launch",
        "when pressed again" => "again",
        "delete app" => "delete",
        "hide details" => "hide",
        "reset all" => "reset",
        "save and quit" => "save",
        "quit without saving" => "don't save",
        "press a button" => "press",
        "close help" => "close",
        other => other,
    }
}

/// Barre de commandes sur une ligne : à gauche les commandes de l'écran (par ordre
/// d'importance), à droite les raccourcis globaux, toujours au même endroit et plus discrets.
/// Quand la place manque : descriptions raccourcies, puis commandes les moins importantes
/// cachées (« … » ; l'aide les liste toutes), puis raccourcis globaux réduits à leurs touches.
/// `Esc` n'est jamais caché : c'est la sortie. Les deux zones ne se chevauchent jamais.
pub(crate) fn command_bar(
    context: &[(&'static str, &'static str)],
    globals: &[(&'static str, &'static str, bool)],
    width: usize,
) -> Line<'static> {
    let t = th();
    let room = width.saturating_sub(2); // une colonne de marge de chaque côté
    let item_w = |k: &str, l: &str| k.chars().count() + if l.is_empty() { 0 } else { 1 + l.chars().count() };
    let row_w = |items: &[(&str, &str)]| items.iter().map(|(k, l)| item_w(k, l)).sum::<usize>() + KEY_GAP * items.len().saturating_sub(1);
    let global_items = |full: bool| globals.iter().map(|&(k, l, _)| (k, if full { l } else { "" })).collect::<Vec<_>>();

    // Ensembles de commandes de plus en plus petits : on retire la dernière qui n'est pas Esc.
    let mut subsets = vec![(0..context.len()).collect::<Vec<_>>()];
    while let Some(last) = subsets.last() {
        let Some(pos) = last.iter().rposition(|&i| context[i].0 != "Esc") else { break };
        let mut next = last.clone();
        next.remove(pos);
        subsets.push(next);
    }
    let mut choice = None;
    'search: for (full_globals, short, min_kept) in [(true, false, usize::MAX), (true, true, usize::MAX), (true, true, 2), (false, true, 0)]
    {
        let gw = row_w(&global_items(full_globals));
        for kept in &subsets {
            if min_kept != usize::MAX && kept.len() < min_kept.min(context.len()) {
                break;
            }
            if min_kept == usize::MAX && kept.len() < context.len() {
                break;
            }
            let items: Vec<(&str, &str)> =
                kept.iter().map(|&i| (context[i].0, if short { short_label(context[i].1) } else { context[i].1 })).collect();
            let hidden = kept.len() < context.len();
            let cw = row_w(&items)
                + match (hidden, items.is_empty()) {
                    (false, _) => 0,
                    (true, true) => 1,
                    (true, false) => KEY_GAP + 1,
                };
            let gap = if items.is_empty() && !hidden { 0 } else { ZONE_GAP };
            if cw + gap + gw <= room {
                choice = Some((items, hidden, full_globals, cw, gw));
                break 'search;
            }
        }
    }
    let mut spans = vec![Span::raw(" ")];
    let Some((items, hidden, full_globals, cw, gw)) = choice else {
        // Trop étroit même pour les touches globales seules : on coupe, sans déborder.
        let keys: String = globals.iter().map(|g| g.0).collect::<Vec<_>>().join(" ");
        spans.push(Span::styled(keys.chars().take(room).collect::<String>(), t.muted.add_modifier(ratatui::style::Modifier::BOLD)));
        return Line::from(spans);
    };
    for (n, (k, l)) in items.iter().enumerate() {
        if n > 0 {
            spans.push(Span::raw(" ".repeat(KEY_GAP)));
        }
        spans.push(Span::styled(k.to_string(), t.accent));
        spans.push(Span::raw(format!(" {l}")));
    }
    if hidden {
        if !items.is_empty() {
            spans.push(Span::raw(" ".repeat(KEY_GAP)));
        }
        spans.push(muted("…"));
    }
    spans.push(Span::raw(" ".repeat(room - cw - gw)));
    let off = t.muted.add_modifier(ratatui::style::Modifier::DIM);
    for (n, &(k, l, on)) in globals.iter().enumerate() {
        if n > 0 {
            spans.push(Span::raw(" ".repeat(KEY_GAP)));
        }
        let (key_style, label_style) = if on { (t.muted.add_modifier(ratatui::style::Modifier::BOLD), t.muted) } else { (off, off) };
        spans.push(Span::styled(k.to_string(), key_style));
        if full_globals {
            spans.push(Span::styled(format!(" {l}"), label_style));
        }
    }
    spans.push(Span::raw(" "));
    Line::from(spans)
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

/// État d'un élément : « on » en vert, « off » en gris.
fn state_cell(on: bool) -> Span<'static> {
    if on {
        Span::styled("on", th().ok)
    } else {
        muted("off")
    }
}

/// Texte d'un élément désactivé : gris et barré.
fn off_style() -> Style {
    th().muted.add_modifier(ratatui::style::Modifier::CROSSED_OUT)
}

fn header_row(cols: &[&'static str]) -> Row<'static> {
    Row::new(cols.iter().map(|c| Cell::from(Span::styled(*c, th().muted))).collect::<Vec<_>>()).bottom_margin(1)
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
        .highlight_symbol(Span::styled("▶ ", t.accent))
        .block(focus_block("Shortcuts"));
        let mut state = TableState::default().with_selected(Some(app.shortcut_sel));
        f.render_stateful_widget(table, list, &mut state);
    }

    let (e1, e2) = app.config.emergency;
    let label = |s: &str| muted(format!("{s:<11}"));
    let mut lines: Vec<Line> = Vec::new();
    if let Some(s) = app.config.shortcuts.get(app.shortcut_sel) {
        lines.push(Line::from(vec![
            label("State"),
            if s.enabled { Span::styled("on", t.ok) } else { Span::styled("off", t.warn) },
            muted(if s.enabled { "  · e to disable" } else { "  · e to enable" }),
        ]));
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
            .highlight_symbol(Span::styled("▶ ", t.accent))
            .block(focus_block("Your apps"));
        let mut state = TableState::default().with_selected(Some(app.app_sel.min(app.config.apps.len() - 1)));
        f.render_stateful_widget(table, list, &mut state);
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
    let label = |s: &str| muted(format!("{s:<15}"));
    let mut lines = vec![Line::from(vec![
        label("State"),
        if a.enabled { Span::styled("on", t.ok) } else { Span::styled("off: its shortcuts do nothing", t.warn) },
        muted(if a.enabled { "  · e to disable" } else { "  · e to enable" }),
    ])];
    lines.push(match window {
        Some(w) if w.workspace.is_empty() => Line::from(vec![label("Status"), Span::styled("● open", t.ok)]),
        Some(w) => Line::from(vec![label("Status"), Span::styled("● open", t.ok), muted(format!("  (workspace {})", w.workspace))]),
        None => Line::from(vec![label("Status"), Span::styled("○ not open", t.warn)]),
    });
    lines.push(Line::from(vec![label("Window"), muted(format!("class \"{}\"", a.class))]));

    // Raccourcis : une section, une ligne par raccourci, colonnes alignées.
    let heading = |text: &str| Span::styled(text.to_string(), t.title);
    let key = |k: &'static str| Span::styled(k, t.accent);
    lines.push(Line::from(""));
    let mine = app.app_shortcuts(i);
    if mine.is_empty() {
        lines.push(Line::from(heading("Shortcuts")));
        lines.push(Line::from(vec![Span::raw("  "), Span::styled("none yet", t.bad), muted("  · "), key("Enter"), muted(" to add one")]));
    } else {
        let mut head = vec![heading("Shortcuts"), muted("  · "), key("Enter"), muted(" to add, "), key("x"), muted(" to remove")];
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
    let label = |s: &str| muted(format!("  {s:<15}"));
    lines.push(Line::from(""));
    lines.push(Line::from(heading("Behavior")));
    lines.push(Line::from(vec![label("Shortcut"), Span::styled(format!("brings {} to the front", a.name), t.ok)]));
    let again = match a.if_focused {
        config::IfFocused::Back => "goes back to the game",
        config::IfFocused::Stay => "stays on the app",
    };
    lines.push(Line::from(vec![label("Pressed again"), Span::styled(again, t.ok), muted("  · "), key("f"), muted(" to change")]));
    lines.push(match &a.launch {
        Some(cmd) => {
            // La commande d'abord : l'indication « l to change » n'est ajoutée que si elle tient
            // sur la ligne (la barre du bas a toujours « l change if closed »).
            let mut spans = vec![label("If closed"), Span::raw(format!("starts {cmd}"))];
            if 4 + 17 + 7 + cmd.chars().count() + 15 <= area.width as usize {
                spans.extend([muted("  · "), key("l"), muted(" to change")]);
            }
            Line::from(spans)
        }
        None => Line::from(vec![
            label("If closed"),
            Span::styled("nothing happens", t.warn),
            muted("  · "),
            key("l"),
            muted(" to set a command"),
        ]),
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
    let mut selected_item = 0;
    let mut last_section = None;
    for &s in &list {
        if last_section != Some(s.section()) {
            if last_section.is_some() {
                items.push(ListItem::new(Line::from("")));
            }
            items.push(ListItem::new(Line::from(Span::styled(s.section().title(), t.title))));
            last_section = Some(s.section());
        }
        let selected = s == current;
        if selected {
            selected_item = items.len();
        }
        let marker = if selected { Span::styled(" ▶ ", t.accent) } else { Span::raw("   ") };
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
        items.push(ListItem::new(Line::from(vec![marker, label, value])));
    }
    let mut state = ListState::default().with_selected(Some(selected_item));
    f.render_stateful_widget(List::new(items).block(focus_block("Settings")), list_area, &mut state);

    // Détail : titre, une phrase, puis chaque possibilité sur sa ligne.
    let mut lines = vec![Line::from(Span::styled(current.title(), t.title)), Line::from(current.summary()), Line::from("")];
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
                    (Span::styled(" ● ", t.accent), Span::styled(label, t.accent.add_modifier(Modifier::BOLD)), Style::new())
                } else {
                    (muted(" ○ "), Span::raw(label), t.muted)
                };
                let mut rows = text.into_iter();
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
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(block(current.section().title())), detail_area);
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

fn popup_area(area: Rect, width: u16, height: u16) -> Rect {
    let [v] = Layout::vertical([Constraint::Length(height.min(area.height))]).flex(Flex::Center).areas(area);
    let [h] = Layout::horizontal([Constraint::Length(width.min(area.width))]).flex(Flex::Center).areas(v);
    h
}

fn popup(f: &mut Frame, over: Rect, title: &str, border: Style, lines: Vec<Line<'static>>, width: u16) {
    // Hauteur selon les lignes réellement affichées (une phrase longue passe à la ligne).
    let inner = width.min(over.width.saturating_sub(2)).saturating_sub(2).max(1) as usize;
    let rows: usize = lines.iter().map(|l| l.width().max(1).div_ceil(inner)).sum();
    let area = popup_area(over, width + 2, rows as u16 + 2);
    f.render_widget(Clear, area);
    f.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::bordered()
                .border_type(border_type())
                .padding(Padding::horizontal(1))
                .title(Span::styled(format!(" {title} "), border.add_modifier(ratatui::style::Modifier::BOLD)))
                .border_style(border),
        ),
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
            lines.extend(choices(&owned(app.action_choices()), *sel));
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
    popup(f, over, "Add a shortcut", t.accent, lines, 62);
}

fn app_form(f: &mut Frame, over: Rect, app: &App, form: &AppForm) {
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
            for (n, row) in shortcut_rows(&rows).into_iter().enumerate() {
                let here = n == *sel;
                let check = if marked.get(n).copied().unwrap_or(false) { Span::styled("[x] ", t.ok) } else { muted("[ ] ") };
                let pointer = if here { Span::styled("▶ ", t.accent) } else { Span::raw("  ") };
                let line = Line::from([vec![pointer, check], row].concat());
                lines.push(if here { line.style(t.selected) } else { line });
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
    popup(f, over, title, t.accent, lines, 72);
}

fn confirm(f: &mut Frame, over: Rect, app: &App, c: Confirm) {
    let t = th();
    let question = app.confirm_question();
    let (title, border, lines) = match c {
        Confirm::Quit => {
            // Fermer la fenêtre n'arrête pas le service : le dire clairement.
            let service = match app.service {
                ServiceState::Running | ServiceState::Starting => {
                    Line::from(muted("The background service keeps running: your controller shortcuts keep working."))
                }
                ServiceState::NotInstalled => Line::from(muted("The background service is not installed.")),
                _ => Line::from(Span::styled("The background service is stopped: shortcuts do nothing until you start it.", t.warn)),
            };
            let mut lines = vec![Line::from(Span::styled(question, t.title)), service];
            let keys: Vec<(&str, &str)> = if app.dirty() && !app.autosave() {
                lines.push(Line::from(Span::styled("You have unsaved changes.", t.warn)));
                vec![("s", " save and quit   "), ("q", " quit without saving   "), ("Esc", " cancel")]
            } else {
                if app.dirty() {
                    lines.push(Line::from(muted("Your last changes are saved first.")));
                }
                vec![("q", " quit   "), ("Esc", " cancel")]
            };
            lines.push(Line::from(""));
            lines.push(Line::from(
                keys.into_iter().flat_map(|(k, label)| [Span::styled(k, t.accent), Span::raw(label)]).collect::<Vec<_>>(),
            ));
            ("Quit", t.warn, lines)
        }
        Confirm::ResetAll => (
            "Reset",
            t.warn,
            vec![
                Line::from(Span::styled(question, t.title)),
                Line::from(""),
                Line::from(vec![Span::styled("y", t.accent), Span::raw(" yes   "), Span::styled("n", t.accent), Span::raw(" no")]),
            ],
        ),
        Confirm::RemoveAppShortcuts(_) => (
            "Remove shortcut",
            t.warn,
            vec![
                Line::from(Span::styled(question, t.title)),
                Line::from(""),
                Line::from(vec![Span::styled("y", t.accent), Span::raw(" yes   "), Span::styled("n", t.accent), Span::raw(" no")]),
            ],
        ),
        _ => (
            "Delete",
            t.bad,
            vec![
                Line::from(Span::styled(question, t.title)),
                Line::from(""),
                Line::from(vec![Span::styled("y", t.accent), Span::raw(" yes   "), Span::styled("n", t.accent), Span::raw(" no")]),
            ],
        ),
    };
    popup(f, over, title, border, lines, 66);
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
    popup(f, over, "Help", t.accent, lines, 96);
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
        assert!(s.contains("● Auto") && s.contains("○ Square"), "each choice on its own line, the current one marked\n{s}");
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
        assert!(s.contains("is stopped") && s.contains("unsaved changes") && s.contains("s save and quit"), "{s}");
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
        assert!(s.matches("q quit").count() >= 2, "{s}");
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
            let css = |c: Color, default: &str| match c {
                Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
                Color::Reset => default.to_string(),
                other => format!("{other:?}").to_lowercase(),
            };
            let mut html = String::from(
                "<pre style='background:#121212;color:#d0d0d0;font:14px monospace;line-height:1.25;padding:8px;margin:0 0 12px'>",
            );
            for y in 0..buf.area.height {
                for x in 0..buf.area.width {
                    let c = &buf[(x, y)];
                    let sym = c.symbol().replace('&', "&amp;").replace('<', "&lt;");
                    let bold = if c.modifier.contains(ratatui::style::Modifier::BOLD) { "font-weight:bold;" } else { "" };
                    html.push_str(&format!(
                        "<span style='color:{};background:{};{bold}'>{sym}</span>",
                        css(c.fg, "#d0d0d0"),
                        css(c.bg, "transparent")
                    ));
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
