// Tests de ui.rs (module `tests`), compilés seulement pour les tests.
#![cfg(test)]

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
    a.on_key(Key::Char('5'));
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
        (0..buf.area.height).find(|&y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>().contains(needle))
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
    a.on_key(Key::Char('5'));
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
    a.on_key(Key::Char('5'));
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
    let text: String =
        (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect();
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
    assert!(usual.contains("x remove ") && usual.contains("Esc cancel") && usual.contains('…') && !usual.contains("d delete"), "{usual:?}");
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
    for tab in ['1', '2', '3', '4', '5'] {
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
    a.on_key(Key::Char('4'));
    let s = screen(&a);
    assert!(s.contains("4 Console") && s.contains("Press Enter (or click here) to type a command"), "no focus yet\n{s}");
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
    a.on_key(Key::Char('5'));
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
    a.on_key(Key::Char('4'));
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
    let text: String =
        (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect();
    assert!(text.contains("Command") && text.contains("▶ status") && text.contains("Commands"), "list and command line visible\n{text}");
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
    a.on_key(Key::Char('5'));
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
    click(&mut a, "5 Settings", false);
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
    a.on_key(Key::Char('5'));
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
