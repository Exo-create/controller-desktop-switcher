//! Composants d'interface communs : même apparence et mêmes conventions partout.
//!
//! Les pages (`ui.rs`) assemblent ces composants ; elles ne choisissent jamais une couleur
//! ou un symbole elles-mêmes. Tout vient du style de l'image en cours ([`theme::current`]).

use config::{GestureSpec, Target};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Cell, Clear, Padding, Paragraph, Row, Wrap};
use ratatui::Frame;

use crate::app::{gesture_meaning, short_name, Key, TextInput};
use crate::fonts::Shape;
use crate::theme::{self, Glyphs, Theme};

// ---- zones cliquables (souris) ---------------------------------------------------

/// Ce que fait un clic : toujours une action qui existe aussi au clavier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// Comme appuyer sur cette touche (onglets, barre de commandes, boutons).
    Key(Key),
    /// Choisir cette ligne d'une liste (double clic : comme Entrée).
    Row(List, usize),
    /// Settings : prendre directement ce choix du réglage affiché.
    Choice(usize),
    /// Case à cocher d'une liste (retrait de raccourcis).
    Check(usize),
    /// Onglet (la console garde les chiffres pour la saisie : un clic n'est pas une touche).
    Tab(crate::app::Tab),
    /// Console : prendre cette proposition (double clic : l'exécuter).
    Suggestion(usize),
    /// Console : donner le focus à la ligne de commande.
    ConsoleInput,
    /// Réglage sélectionné : valeur précédente (-1) ou suivante (+1), flèches ◀ ▶.
    Adjust(i64),
}

/// Zone de la console que fait défiler la molette (ailleurs elle fait ↑ / ↓).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wheel {
    /// Résultats des commandes.
    Output,
    /// Liste des commandes.
    List,
    /// Panneau Détail.
    Details,
    /// Réglages : panneau de droite (la molette change la valeur du réglage choisi).
    SettingValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Shortcuts,
    Apps,
    Settings,
    /// Liste de la fenêtre ouverte (assistant, choix d'une fenêtre…).
    Popup,
}

/// Zones cliquables de la dernière image.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hits {
    regions: Vec<(Rect, Click)>,
    /// Toujours cliquables, même avec une fenêtre ouverte (barre du bas).
    always: Vec<(Rect, Click)>,
    /// Fenêtre ouverte : un clic à côté ne fait rien.
    modal: Option<Rect>,
    /// Zones qui défilent à la molette.
    wheel: Vec<(Rect, Wheel)>,
}

impl Hits {
    /// Zone sous le pointeur ; la dernière dessinée est au-dessus. Hors de la fenêtre
    /// ouverte : rien (un clic à côté ne ferme ni ne valide quoi que ce soit).
    pub fn find(&self, x: u16, y: u16) -> Option<Click> {
        let inside = |r: &Rect| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
        if let Some((_, c)) = self.always.iter().find(|(r, _)| inside(r)) {
            return Some(*c);
        }
        if self.modal.is_some_and(|m| !inside(&m)) {
            return None;
        }
        self.regions.iter().rev().find(|(r, _)| inside(r)).map(|(_, c)| *c)
    }

    /// Zone à faire défiler sous le pointeur (aucune avec une fenêtre ouverte).
    pub fn wheel_at(&self, x: u16, y: u16) -> Option<Wheel> {
        let inside = |r: &Rect| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
        if self.modal.is_some() {
            return None;
        }
        self.wheel.iter().find(|(r, _)| inside(r)).map(|(_, w)| *w)
    }
}

/// Déclare une zone qui défile à la molette.
pub fn wheel_zone(area: Rect, wheel: Wheel) {
    if area.width > 0 && area.height > 0 {
        HITS.with(|h| h.borrow_mut().wheel.push((area, wheel)));
    }
}

thread_local! {
    static HITS: std::cell::RefCell<Hits> = std::cell::RefCell::new(Hits::default());
}

/// Début d'une image : on repart de zéro.
pub fn clear_hits() {
    HITS.with(|h| *h.borrow_mut() = Hits::default());
}

/// Zones de l'image qui vient d'être dessinée.
pub fn take_hits() -> Hits {
    HITS.with(|h| std::mem::take(&mut *h.borrow_mut()))
}

/// Déclare une zone cliquable (ignorée si vide).
pub fn hit(area: Rect, click: Click) {
    if area.width > 0 && area.height > 0 {
        HITS.with(|h| h.borrow_mut().regions.push((area, click)));
    }
}

/// Déclare la fenêtre ouverte : seuls ses éléments répondent aux clics.
pub fn modal(area: Rect) {
    HITS.with(|h| {
        let mut h = h.borrow_mut();
        h.modal = Some(area);
        // Ce qui était dessiné dessous ne répond plus.
        h.regions.clear();
    });
}

/// Ligne (y) de la ligne n° `index` d'une fenêtre, en comptant les passages à la ligne
/// comme le fait le calcul de sa hauteur.
pub fn line_y(inner: Rect, lines: &[Line], index: usize) -> u16 {
    let w = (inner.width as usize).max(1);
    inner.y + lines.iter().take(index).map(|l| l.width().max(1).div_ceil(w) as u16).sum::<u16>()
}

/// Une ligne d'une zone (pour les listes).
pub fn row(area: Rect, y: u16) -> Rect {
    Rect { x: area.x, y, width: area.width, height: 1 }
}

/// Touche d'une indication de la barre du bas, si on peut la « cliquer ».
pub fn key_of_hint(label: &str) -> Option<Key> {
    Some(match label {
        "Enter" => Key::Enter,
        "Esc" => Key::Esc,
        "Tab" => Key::Tab,
        "Space" => Key::Char(' '),
        k if k.chars().count() == 1 => Key::Char(k.chars().next()?),
        _ => return None,
    })
}

// ---- style de l'image en cours ----------------------------------------------

pub fn th() -> Theme {
    theme::current().theme
}

pub fn g() -> Glyphs {
    theme::current().glyphs
}

pub fn rounded() -> bool {
    theme::current().shape == Shape::Rounded
}

pub fn border_type() -> BorderType {
    if rounded() {
        BorderType::Rounded
    } else {
        BorderType::Plain
    }
}

// ---- texte ---------------------------------------------------------------------

pub fn muted(text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), th().muted)
}

/// Texte d'un élément désactivé ou indisponible ici.
pub fn off_style() -> Style {
    th().off
}

/// Titre de section dans un panneau.
pub fn heading(text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), th().title)
}

/// Libellé d'une ligne « libellé  valeur », à largeur fixe pour aligner les valeurs.
pub fn label(text: &str, width: usize) -> Span<'static> {
    muted(format!("{text:<width$}"))
}

/// Texte avec des touches : les passages entre accents graves (`a`) sont affichés comme
/// des touches. Les traductions gardent ainsi la phrase entière, dans l'ordre de leur langue.
pub fn rich(text: &str) -> Vec<Span<'static>> {
    text.split('`')
        .enumerate()
        .filter(|(_, part)| !part.is_empty())
        .map(|(i, part)| if i % 2 == 1 { Span::styled(crate::i18n::keys(part), th().accent) } else { Span::raw(part.to_string()) })
        .collect()
}

/// Indication discrète en fin de ligne : « · e to disable ».
pub fn hint(key: &'static str, text: &str) -> Vec<Span<'static>> {
    vec![muted(format!("  {} ", g().dot)), Span::styled(crate::i18n::keys(key), th().accent), muted(format!(" {text}"))]
}

/// État marche / arrêt : symbole et mot, jamais la couleur seule.
pub fn state_cell(on: bool) -> Span<'static> {
    if on {
        Span::styled(t!("state-on"), th().ok)
    } else {
        muted(t!("state-off"))
    }
}

/// Point d'état : ● (vert) ou ○ (ambre), suivi du texte.
pub fn status(on: bool, text: impl Into<String>) -> Span<'static> {
    let (dot, style) = if on { (g().on, th().ok) } else { (g().off, th().warn) };
    Span::styled(format!("{dot} {}", text.into()), style)
}

pub fn spans_width(spans: &[Span]) -> usize {
    spans.iter().map(Span::width).sum()
}

// ---- boutons de manette ------------------------------------------------------

/// Demi-cercles Powerline (Nerd Font) : U+E0B6 à gauche, U+E0B4 à droite.
pub const CAP_LEFT: &str = "\u{e0b6}";
pub const CAP_RIGHT: &str = "\u{e0b4}";

/// Pastille : texte sur fond coloré, bouts arrondis si la police le permet.
pub fn pill(text: impl Into<String>, style: Style) -> Vec<Span<'static>> {
    let text = text.into();
    match style.bg {
        Some(bg) if rounded() => {
            vec![Span::styled(CAP_LEFT, Style::new().fg(bg)), Span::styled(text, style), Span::styled(CAP_RIGHT, Style::new().fg(bg))]
        }
        _ => vec![Span::styled(format!(" {text} "), style)],
    }
}

/// Bouton de manette affiché comme une touche : (R3).
pub fn cap(t: Target) -> Vec<Span<'static>> {
    pill(short_name(t), th().keycap)
}

/// Bouton dans une liste : texte ambre en gras, sans fond. Une pastille pleine occupe
/// toute la hauteur de la ligne : sur deux lignes voisines, elles se toucheraient.
pub fn cap_outline(t: Target) -> Vec<Span<'static>> {
    vec![Span::styled(short_name(t), th().button)]
}

/// Touches d'un geste, partout la même notation : « R3 », « R3 ×2 », « View + R3 ».
/// `pills` : touches pleines (ligne isolée) ; sinon texte ambre (listes). Inactif : grisé.
pub fn gesture_keys(g: GestureSpec, pills: bool, active: bool) -> Vec<Span<'static>> {
    let one = |t: Target| -> Vec<Span<'static>> {
        if !active {
            vec![Span::styled(short_name(t), off_style())]
        } else if pills {
            cap(t)
        } else {
            cap_outline(t)
        }
    };
    let times = self::g().times;
    match g {
        GestureSpec::Single(t) => one(t),
        GestureSpec::Double(t) => [one(t), vec![muted(format!(" {times}2"))]].concat(),
        GestureSpec::Combo { hold, button } => [one(hold), vec![muted(" + ")], one(button)].concat(),
    }
}

/// Un raccourci dans une liste : son geste, s'il agit, et ce qu'il fait (absent quand la
/// liste appartient déjà à une app).
pub struct ShortcutItem {
    pub gesture: GestureSpec,
    pub active: bool,
    pub action: Option<Vec<Span<'static>>>,
}

/// Liste de raccourcis en colonnes alignées : touches, geste, puis action. Un seul rendu
/// pour tous les écrans, quel que soit le nombre de raccourcis.
pub fn shortcut_rows(items: &[ShortcutItem]) -> Vec<Vec<Span<'static>>> {
    let keys: Vec<Vec<Span>> = items.iter().map(|i| gesture_keys(i.gesture, false, i.active)).collect();
    let keys_w = keys.iter().map(|k| spans_width(k)).max().unwrap_or(0);
    let meaning_w = items.iter().map(|i| gesture_meaning(i.gesture).chars().count()).max().unwrap_or(0);
    let arrow = g().arrow;
    items
        .iter()
        .zip(keys)
        .map(|(item, mut row)| {
            row.push(Span::raw(" ".repeat(keys_w - spans_width(&row) + 3)));
            let meaning = gesture_meaning(item.gesture);
            match &item.action {
                Some(action) => {
                    row.push(muted(format!("{meaning:<meaning_w$}")));
                    row.push(muted(format!("  {arrow}  ")));
                    row.extend(action.iter().cloned());
                }
                None => row.push(muted(meaning)),
            }
            row
        })
        .collect()
}

// ---- cadres et listes -----------------------------------------------------------

/// Cadre discret, titre de section.
pub fn block(title: &str) -> Block<'static> {
    Block::bordered()
        .border_type(border_type())
        .border_style(th().border)
        .padding(Padding::horizontal(1))
        .title(Span::styled(format!(" {title} "), th().title))
}

/// Cadre principal de l'onglet (celui où l'on agit).
pub fn focus_block(title: &str) -> Block<'static> {
    block(title).border_style(th().focus)
}

pub fn header_row(cols: &[&'static str]) -> Row<'static> {
    Row::new(cols.iter().map(|c| Cell::from(Span::styled(*c, th().muted))).collect::<Vec<_>>()).bottom_margin(1)
}

/// Curseur devant l'élément choisi d'une liste (« › »), ou l'espace équivalent.
pub fn cursor(here: bool) -> Span<'static> {
    let c = g().cursor;
    if here {
        Span::styled(format!("{c} "), th().accent)
    } else {
        Span::raw(" ".repeat(c.chars().count() + 1))
    }
}

/// Symbole de sélection de table (même curseur que les listes).
pub fn highlight_symbol() -> Span<'static> {
    cursor(true)
}

/// Case à cocher, comme Gum : ✓ coché, • non coché.
pub fn checkbox(checked: bool) -> Span<'static> {
    if checked {
        Span::styled(format!("{} ", g().checked), th().ok)
    } else {
        muted(format!("{} ", g().unchecked))
    }
}

/// Liste de choix : curseur et texte d'accent sur l'élément choisi, rien d'autre.
pub fn choices(options: &[String], sel: usize) -> Vec<Line<'static>> {
    options
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let here = i == sel;
            let text = if here { Span::styled(o.clone(), th().accent) } else { Span::raw(o.clone()) };
            Line::from(vec![cursor(here), text])
        })
        .collect()
}

pub fn owned(options: &[&str]) -> Vec<String> {
    options.iter().map(|s| s.to_string()).collect()
}

// ---- fenêtres ------------------------------------------------------------------

pub fn popup_area(area: Rect, width: u16, height: u16) -> Rect {
    let [v] = Layout::vertical([Constraint::Length(height.min(area.height))]).flex(Flex::Center).areas(area);
    let [h] = Layout::horizontal([Constraint::Length(width.min(area.width))]).flex(Flex::Center).areas(v);
    h
}

/// Fenêtre centrée, à la hauteur des lignes réellement affichées. Renvoie sa zone intérieure.
pub fn popup(f: &mut Frame, over: Rect, title: &str, border: Style, lines: Vec<Line<'static>>, width: u16) -> Rect {
    let inner = width.min(over.width.saturating_sub(2)).saturating_sub(2).max(1) as usize;
    let rows: usize = lines.iter().map(|l| l.width().max(1).div_ceil(inner)).sum();
    let area = popup_area(over, width + 2, rows as u16 + 2);
    let block = Block::bordered()
        .border_type(border_type())
        .padding(Padding::horizontal(1))
        .title(Span::styled(format!(" {title} "), border.add_modifier(Modifier::BOLD)))
        .border_style(border);
    let inside = block.inner(area);
    f.render_widget(Clear, area);
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(block), area);
    inside
}

/// Boutons d'une question : pastilles « y  Yes », le bouton actif en couleur d'accent.
/// Renvoie aussi la position (colonne de début, largeur) de chacun, pour les clics.
pub fn buttons(items: &[(&str, &str)], focus: usize) -> (Line<'static>, Vec<(u16, u16)>) {
    let t = th();
    let mut spans = Vec::new();
    let mut places = Vec::new();
    let mut x = 0u16;
    for (i, (key, text)) in items.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
            x += 2;
        }
        let style = if i == focus { t.button_on } else { t.button_idle };
        let pill = pill(format!("{key}  {text}"), style);
        let w = spans_width(&pill) as u16;
        places.push((x, w));
        x += w;
        spans.extend(pill);
    }
    (Line::from(spans), places)
}

/// Champ de saisie : invite « › », texte, curseur en vidéo inverse, exemple grisé si vide.
pub fn text_input(input: &TextInput, placeholder: &str) -> Line<'static> {
    let t = th();
    let mut spans = vec![Span::styled(format!("{} ", g().cursor), t.accent)];
    let cursor_style = Style::new().add_modifier(Modifier::REVERSED);
    if input.text.is_empty() {
        let mut chars = placeholder.chars();
        let first = chars.next().map(String::from).unwrap_or_else(|| " ".into());
        spans.push(Span::styled(first, cursor_style.patch(t.muted)));
        spans.push(muted(chars.collect::<String>()));
        return Line::from(spans);
    }
    let before: String = input.text.chars().take(input.cursor).collect();
    let at: String = input.text.chars().nth(input.cursor).map(String::from).unwrap_or_else(|| " ".into());
    let after: String = input.text.chars().skip(input.cursor + 1).collect();
    spans.push(Span::raw(before));
    spans.push(Span::styled(at, cursor_style));
    spans.push(Span::raw(after));
    Line::from(spans)
}

// ---- ASCII ---------------------------------------------------------------------

/// Équivalent ASCII d'un caractère de dessin ou d'un symbole (une case pour une case).
fn ascii(c: char) -> Option<char> {
    Some(match c {
        '─' | '━' | '═' | '╌' | '┄' => '-',
        '│' | '┃' | '║' | '▌' | '▐' | '┆' => '|',
        '┌' | '┐' | '└' | '┘' | '├' | '┤' | '┬' | '┴' | '┼' | '╭' | '╮' | '╯' | '╰' | '╔' | '╗' | '╚' | '╝' => {
            '+'
        }
        '▶' | '►' | '›' | '→' => '>',
        '◀' | '◄' | '‹' | '←' => '<',
        '«' | '»' => '"',
        '↑' => '^',
        '↓' => 'v',
        '●' | '◉' => '*',
        '○' | '◯' => 'o',
        '✓' | '✔' => 'v',
        '✗' | '✘' => 'x',
        '×' => 'x',
        '…' => '.',
        '·' | '•' => '-',
        '±' => '+',
        '\u{e0b4}' | '\u{e0b6}' => ' ',
        // Lettres accentuées (interface française) : la lettre de base reste lisible.
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => 'a',
        'À' | 'Â' | 'Ä' | 'Á' => 'A',
        'ç' => 'c',
        'Ç' => 'C',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'î' | 'ï' | 'í' | 'ì' => 'i',
        'Î' | 'Ï' => 'I',
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' | 'œ' => 'o',
        'Ô' | 'Ö' | 'Œ' => 'O',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'Ù' | 'Û' | 'Ü' => 'U',
        'ÿ' => 'y',
        '’' | '‘' => '\'',
        '“' | '”' => '"',
        '\u{2800}'..='\u{28ff}' => '*',
        _ => return None,
    })
}

/// Remplace dans l'image tout caractère de dessin restant par son équivalent ASCII :
/// aucune case ne peut montrer un symbole que le terminal ne sait pas afficher.
pub fn ascii_pass(buf: &mut Buffer) {
    let area = buf.area;
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buf[(x, y)];
            let mut chars = cell.symbol().chars();
            if let (Some(c), None) = (chars.next(), chars.next()) {
                if let Some(a) = ascii(c) {
                    cell.set_char(a);
                }
            }
        }
    }
}

// ---- barre de commandes -----------------------------------------------------------

/// Espace entre deux commandes, et écart minimal entre les deux zones de la barre.
const KEY_GAP: usize = 3;
const ZONE_GAP: usize = 4;

/// Description raccourcie quand la place manque (attribut `.short` de la traduction).
pub fn short_label(label: &'static str) -> &'static str {
    crate::i18n::short(label)
}

/// Barre de commandes sur une ligne : à gauche les commandes de l'écran (par ordre
/// d'importance), à droite les raccourcis globaux, toujours au même endroit et plus discrets.
/// Quand la place manque : descriptions raccourcies, puis commandes les moins importantes
/// cachées (« … » ; l'aide les liste toutes), puis raccourcis globaux réduits à leurs touches.
/// `Esc` n'est jamais caché : c'est la sortie. Les deux zones ne se chevauchent jamais.
#[cfg(test)]
pub fn command_bar(
    context: &[(&'static str, &'static str)],
    globals: &[(&'static str, &'static str, bool)],
    width: usize,
) -> Line<'static> {
    build_command_bar(context, globals, width).0
}

/// Barre de commandes dessinée dans `area` : chaque commande disponible se clique.
pub fn command_bar_at(
    context: &[(&'static str, &'static str)],
    globals: &[(&'static str, &'static str, bool)],
    area: Rect,
) -> Line<'static> {
    let (line, places) = build_command_bar(context, globals, area.width as usize);
    for (x, w, key) in places {
        if let Some(k) = key_of_hint(key) {
            let r = Rect { x: area.x + x, y: area.y, width: w, height: 1 };
            HITS.with(|h| h.borrow_mut().always.push((r, Click::Key(k))));
        }
    }
    line
}

/// Ligne de la barre, et pour chaque commande disponible : (colonne, largeur, touche).
fn build_command_bar(
    context: &[(&'static str, &'static str)],
    globals: &[(&'static str, &'static str, bool)],
    width: usize,
) -> (Line<'static>, Vec<(u16, u16, &'static str)>) {
    let t = th();
    let room = width.saturating_sub(2); // une colonne de marge de chaque côté
    let item_w = |k: &str, l: &str| crate::i18n::keys(k).chars().count() + if l.is_empty() { 0 } else { 1 + l.chars().count() };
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
    // Paliers : tout ; descriptions courtes ; moins de commandes ; touches globales seules ;
    // enfin les touches de l'écran sans description (Esc reste toujours visible).
    let stages = [
        (true, false, usize::MAX, false),
        (true, true, usize::MAX, false),
        (true, true, 2, false),
        (false, true, 0, false),
        (false, true, 0, true),
    ];
    'search: for (full_globals, short, min_kept, keys_only) in stages {
        let gw = row_w(&global_items(full_globals));
        for kept in &subsets {
            if min_kept != usize::MAX && kept.len() < min_kept.min(context.len()) {
                break;
            }
            if min_kept == usize::MAX && kept.len() < context.len() {
                break;
            }
            let label = |l: &'static str| {
                if keys_only {
                    ""
                } else if short {
                    short_label(l)
                } else {
                    l
                }
            };
            let items: Vec<(&str, &str)> = kept.iter().map(|&i| (context[i].0, label(context[i].1))).collect();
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
        let keys: String = globals.iter().map(|g| crate::i18n::keys(g.0)).collect::<Vec<_>>().join(" ");
        spans.push(Span::styled(keys.chars().take(room).collect::<String>(), t.muted.add_modifier(ratatui::style::Modifier::BOLD)));
        return (Line::from(spans), Vec::new());
    };
    let mut places = Vec::new();
    let mut place = |spans: &Vec<Span>, key: &'static str, len: usize| {
        places.push((spans_width(spans) as u16, len as u16, key));
    };
    for (n, (k, l)) in items.iter().enumerate() {
        if n > 0 {
            spans.push(Span::raw(" ".repeat(KEY_GAP)));
        }
        place(&spans, k, crate::i18n::keys(k).chars().count() + if l.is_empty() { 0 } else { 1 + l.chars().count() });
        spans.push(Span::styled(crate::i18n::keys(k), t.accent));
        if !l.is_empty() {
            spans.push(Span::raw(format!(" {l}")));
        }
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
        if on {
            place(&spans, k, crate::i18n::keys(k).chars().count() + if full_globals { 1 + l.chars().count() } else { 0 });
        }
        spans.push(Span::styled(crate::i18n::keys(k), key_style));
        if full_globals {
            spans.push(Span::styled(format!(" {l}"), label_style));
        }
    }
    spans.push(Span::raw(" "));
    (Line::from(spans), places)
}
