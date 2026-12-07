// Tests de app.rs (module `tests`), compilés seulement pour les tests.
#![cfg(test)]

use super::*;
use config::Cycle;
use std::cell::RefCell;

/// Ouvre Settings et sélectionne un réglage (sans dépendre de l'ordre de la liste).
fn select(a: &mut App, s: Setting) {
    a.on_key(Key::Char('5'));
    a.setting_sel = a.settings().iter().position(|x| *x == s).expect("setting listed on this system");
}

#[derive(Default)]
struct FakeService {
    running: RefCell<bool>,
    calls: RefCell<Vec<&'static str>>,
}

impl Service for FakeService {
    fn state(&self) -> ServiceState {
        if *self.running.borrow() {
            ServiceState::Running
        } else {
            ServiceState::Stopped
        }
    }
    fn start(&self) -> Result<(), String> {
        self.calls.borrow_mut().push("start");
        *self.running.borrow_mut() = true;
        Ok(())
    }
    fn stop(&self) -> Result<(), String> {
        self.calls.borrow_mut().push("stop");
        *self.running.borrow_mut() = false;
        Ok(())
    }
    fn restart(&self) -> Result<(), String> {
        self.calls.borrow_mut().push("restart");
        *self.running.borrow_mut() = true;
        Ok(())
    }
}

fn app(name: &str) -> App {
    let dir = std::env::temp_dir().join(format!("cds-tui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    App::new(Config::defaults(), dir.join("config.toml"), None)
}

fn pad(a: &mut App, code: u16) {
    a.on_pad(Target::Key(code), true, "pad");
    a.on_pad(Target::Key(code), false, "pad");
}

#[test]
fn controller_does_nothing_in_cds_unless_enabled() {
    let mut a = app("nav-off");
    pad(&mut a, 0x137);
    assert_eq!(a.tab, Tab::Dashboard, "RB ignored when the setting is off");
    assert_eq!(a.pause_wanted(), None, "nothing paused for the service");
}

#[test]
fn controller_drives_cds_and_pauses_what_the_setting_says() {
    use platform::capture::Pause;
    let mut a = app("nav-on");
    a.config.controller_nav = config::ControllerNav::Buttons;
    pad(&mut a, 0x137);
    assert_eq!(a.tab, Tab::Shortcuts, "RB: next tab");
    pad(&mut a, 0x136);
    assert_eq!(a.tab, Tab::Dashboard, "LB: previous tab");
    assert_eq!(a.pause_wanted(), Some(Pause::Buttons(NAV_BUTTONS.to_vec())), "only its buttons");
    assert!(a.pause_wanted().unwrap().covers(&[0x220]) && !a.pause_wanted().unwrap().covers(&[0x13e]), "R3 shortcut keeps working");
    a.config.controller_nav = config::ControllerNav::All;
    assert_eq!(a.pause_wanted(), Some(Pause::All), "everything");

    a.on_focus(false);
    pad(&mut a, 0x137);
    assert_eq!(a.tab, Tab::Dashboard, "window in the background: the controller is the game's");
    assert_eq!(a.pause_wanted(), None, "and nothing is paused");
    a.on_focus(true);
    a.on_window_front(Some(false));
    assert_eq!(a.pause_wanted(), None, "desktop says another window is active (terminal without focus events)");
    a.on_focus(true);
    pad(&mut a, 0x137);
    assert_eq!(a.tab, Tab::Shortcuts, "back in front");
}

#[test]
fn held_dpad_repeats_until_released() {
    let mut a = app("nav-repeat");
    a.config.controller_nav = config::ControllerNav::Buttons;
    select(&mut a, Setting::Language);
    let start = a.setting_sel;
    a.on_pad(Target::Key(0x221), true, "pad");
    assert_eq!(a.setting_sel, start + 1, "D-pad down moves once");
    let t0 = Instant::now();
    a.nav_tick(t0);
    assert_eq!(a.setting_sel, start + 1, "no repeat before the first delay");
    a.nav_tick(t0 + NAV_REPEAT_FIRST);
    assert_eq!(a.setting_sel, start + 2, "repeats after the delay");
    a.nav_tick(t0 + NAV_REPEAT_FIRST + NAV_REPEAT_EVERY);
    assert_eq!(a.setting_sel, start + 3, "then at the interval");
    a.on_pad(Target::Key(0x221), false, "pad");
    a.nav_tick(t0 + Duration::from_secs(5));
    assert_eq!(a.setting_sel, start + 3, "stops on release");
}

#[test]
fn choosing_a_button_wins_over_navigation() {
    use platform::capture::Pause;
    let mut a = app("nav-capture");
    a.config.controller_nav = config::ControllerNav::Buttons;
    a.wizard = Some(Wizard::Button);
    assert_eq!(a.pause_wanted(), Some(Pause::All), "every shortcut paused while choosing");
    let tab = a.tab;
    a.on_pad(Target::Key(0x137), true, "pad");
    assert_eq!(a.tab, tab, "RB is the chosen button, not a tab change");
}

#[test]
fn controller_in_the_console() {
    let mut a = console_app("nav-console");
    a.config.controller_nav = config::ControllerNav::Buttons;
    a.open_console();
    type_line(&mut a, "stat");
    pad(&mut a, 0x133);
    assert_eq!(a.console.input.text.trim_end(), "status", "X takes the suggestion");
    pad(&mut a, 0x137);
    assert!(!a.console.focused, "RB leaves the command line");
    assert_eq!(a.tab, Tab::Settings, "and goes to the next tab");
}

/// Contexte des commandes de la console dans les tests : dossier temporaire, faux service.
fn test_ctx() -> Result<crate::commands::Ctx, String> {
    Ok(crate::commands::tests::ctx("console-app"))
}

/// Console prête : faux contexte, attend la fin de la commande lancée.
fn console_app(name: &str) -> App {
    let mut a = app(name);
    a.ctx_factory = test_ctx;
    a
}

fn type_line(a: &mut App, line: &str) {
    for c in line.chars() {
        a.on_key(Key::Char(c));
    }
}

fn wait_job(a: &mut App) {
    for _ in 0..300 {
        a.poll_console();
        if a.console.job.is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the command did not finish");
}

fn console_text(a: &App) -> String {
    a.console.output.iter().map(|l| l.text() + "\n").collect()
}

#[test]
fn console_runs_commands_like_the_command_line() {
    let mut a = console_app("consolerun");
    a.on_key(Key::Char('3'));
    a.on_key(Key::Char(':'));
    assert_eq!(a.tab, Tab::Console, ": opens the console from any tab");
    type_line(&mut a, "cds config path");
    assert_eq!(a.on_key(Key::Enter), Effect::None);
    wait_job(&mut a);
    let text = console_text(&a);
    assert!(text.contains("› cds config path") && text.contains("cds-commands-console-app"), "{text}");
    // Même résultat que la commande lancée directement par l'exécuteur commun (la CLI).
    let mut direct = crate::output::BufOut::default();
    crate::commands::run(&crate::cli::Cmd::Config { command: crate::cli::ConfigCmd::Path }, &test_ctx().unwrap(), &mut direct).unwrap();
    assert!(text.ends_with(&direct.text()), "console and CLI print the same lines\n{text}\n{}", direct.text());
    // La commande revient en tête de liste (récentes) ; Entrée la relance.
    let first = a.console.entries.first().unwrap();
    assert_eq!((first.insert.as_str(), first.group), ("cds config path", crate::console::Group::Recent));
    // q et les chiffres s'écrivent dans la ligne : ils ne quittent ni ne changent d'onglet.
    type_line(&mut a, "q1");
    assert!(!a.quit && a.tab == Tab::Console && a.console.input.text == "q1");
    a.on_key(Key::Esc);
    assert!(a.console.input.text.is_empty() && a.console.focused, "Esc empties the line first");
    a.on_key(Key::Esc);
    assert!(!a.console.focused, "then gives the focus back");
    a.on_key(Key::Char('3'));
    assert_eq!(a.tab, Tab::Apps, "and the digits switch tabs again");
}

#[test]
fn console_completion_help_and_confirmation() {
    let mut a = console_app("consolehelp");
    a.open_console();
    type_line(&mut a, "con");
    a.on_key(Key::Tab);
    assert_eq!(a.console.input.text, "config ");
    assert!(a.footer_keys().iter().any(|(k, _)| *k == "Tab"), "Tab shown while there are suggestions");
    a.on_key(Key::Char('?'));
    assert!(console_text(&a).contains("reset"), "? : help of the command being typed\n{}", console_text(&a));
    type_line(&mut a, "reset");
    a.on_key(Key::Enter);
    assert_eq!(a.confirm, Some(Confirm::Command), "destructive: asks first");
    assert!(a.confirm_question().contains("config reset"));
    a.on_key(Key::Char('n'));
    assert!(console_text(&a).contains("Not run") && a.console.job.is_none());
    type_line(&mut a, "config reset");
    a.on_key(Key::Enter);
    a.on_key(Key::Char('y'));
    wait_job(&mut a);
    assert!(console_text(&a).contains("Defaults written"), "{}", console_text(&a));
}

#[test]
fn console_sends_the_update_install_to_the_terminal() {
    let mut a = console_app("consoleupdate");
    a.open_console();
    type_line(&mut a, "update --dev");
    assert_eq!(a.on_key(Key::Enter), Effect::RunInTerminal);
    assert_eq!(a.pending_terminal, Some(crate::cli::Cmd::Update { check: false, yes: false, dev: true }));
    type_line(&mut a, "completions bash");
    a.on_key(Key::Enter);
    assert!(console_text(&a).contains("terminal"), "terminal-only commands are explained");
}

#[test]
fn about_tools_and_typed_commands_give_the_same_result() {
    let mut a = console_app("paritytool");
    select(&mut a, Setting::About);
    a.on_key(Key::Char('v'));
    assert_eq!(a.tab, Tab::Console, "the tool runs in the console");
    wait_job(&mut a);
    let by_button = console_text(&a);
    type_line(&mut a, "clear");
    a.on_key(Key::Enter);
    type_line(&mut a, "config show");
    a.on_key(Key::Enter);
    wait_job(&mut a);
    assert_eq!(console_text(&a), by_button, "button and typed command: same lines");
    assert!(by_button.starts_with("› config show\n") && by_button.contains("[gestures]"), "{by_button}");
    let tools = about_tools();
    assert!(tools.iter().all(|t| matches!(crate::console::parse(&t.line), crate::console::Parsed::Run(_))), "every tool is a real command");
    let keys: Vec<char> = tools.iter().map(|t| t.key).collect();
    assert_eq!(keys, ['c', 'u', 'i', 'd', 'l', 'v']);
}

#[test]
fn testing_a_shortcut_runs_its_command_line() {
    let mut a = console_app("paritytest");
    a.on_key(Key::Char('2'));
    assert!(a.footer_keys().contains(&("t", "test")));
    a.on_key(Key::Char('t'));
    assert_eq!(a.tab, Tab::Shortcuts, "the shortcut is tested where we are");
    assert_eq!(a.console.history.entries.last().map(String::as_str), Some("action next_workspace"));
    assert_eq!(
        crate::console::parse("action next_workspace"),
        crate::console::Parsed::Run(crate::cli::Cmd::Action { action: "next_workspace".into(), value: None })
    );
    wait_job(&mut a);
    // Pas de cds-daemon à côté du programme de test : l'erreur est annoncée, rien ne se fige.
    assert!(a.notice.as_ref().is_some_and(|n| !n.text.is_empty() && n.level == Level::Warning), "{:?}", a.notice);
    let mut cfg = Config::defaults();
    cfg.apps.push(config::AppSpec {
        name: "My App".into(),
        class: "x".into(),
        launch: None,
        if_focused: config::IfFocused::Back,
        enabled: true,
    });
    assert_eq!(action_line(&cfg, &Action::FocusApp(0)), "action focus_app \"My App\"");
    assert_eq!(action_line(&cfg, &Action::Workspace(3)), "action workspace 3");
    assert_eq!(action_line(&cfg, &Action::OpenCds), "action open_cds");
}

const R3: Target = Target::Key(0x13e);
const VIEW: Target = Target::Key(0x13a);
const A: Target = Target::Key(0x130);

#[test]
fn add_double_click_with_the_controller() {
    let mut a = app("add");
    a.on_key(Key::Char('2'));
    a.on_key(Key::Char('a'));
    assert_eq!(a.wizard, Some(Wizard::Button));
    a.on_press(A, "Xbox");
    assert_eq!(a.wizard, Some(Wizard::Gesture { button: A, sel: 0 }));
    a.on_key(Key::Enter); // double click
    a.on_key(Key::Down);
    a.on_key(Key::Down); // last workspace
    a.on_key(Key::Enter);
    assert_eq!(a.wizard, None);
    assert_eq!(
        a.config.shortcuts.last().unwrap(),
        &Shortcut { gesture: GestureSpec::Double(A), action: Action::LastWorkspace, enabled: true }
    );
    assert!(a.dirty());
    assert!(a.status().contains("game also receives A"), "{}", a.status());
}

#[test]
fn add_combo_with_workspace_number() {
    let mut a = app("combo");
    a.on_key(Key::Char('2'));
    a.on_key(Key::Char('a'));
    a.on_press(R3, "Xbox");
    a.on_key(Key::Down);
    a.on_key(Key::Down);
    a.on_key(Key::Enter); // combo
    assert_eq!(a.wizard, Some(Wizard::Hold { button: R3 }));
    a.on_press(R3, "Xbox");
    assert_eq!(a.wizard, Some(Wizard::Hold { button: R3 }), "same button refused");
    a.on_press(VIEW, "Xbox");
    for _ in 0..3 {
        a.on_key(Key::Down);
    }
    a.on_key(Key::Enter);
    a.on_key(Key::Char('4'));
    a.on_key(Key::Enter);
    assert_eq!(
        a.config.shortcuts.last().unwrap(),
        &Shortcut { gesture: GestureSpec::Combo { hold: VIEW, button: R3 }, action: Action::Workspace(4), enabled: true }
    );
}

#[test]
fn duplicates_and_emergency_combo_are_refused() {
    let mut a = app("dup");
    let before = a.config.shortcuts.len();
    assert!(a.add_shortcut(GestureSpec::Double(R3), Action::LastWorkspace).unwrap_err().contains("already used"));
    let menu = Target::Key(0x13b);
    assert!(a.add_shortcut(GestureSpec::Combo { hold: menu, button: VIEW }, Action::NextWorkspace).unwrap_err().contains("emergency"));
    assert_eq!(a.config.shortcuts.len(), before);
}

#[test]
fn escape_cancels_the_wizard_and_number_is_checked() {
    let mut a = app("esc");
    a.on_key(Key::Char('2'));
    a.on_key(Key::Char('a'));
    a.on_key(Key::Esc);
    assert_eq!(a.wizard, None);
    assert!(!a.quit, "Esc in the wizard does not quit");
    a.wizard = Some(Wizard::Number { gesture: GestureSpec::Single(A), digits: String::new() });
    a.on_key(Key::Char('0'));
    a.on_key(Key::Enter);
    assert!(a.status().contains("1 to 99"));
    assert!(a.wizard.is_some());
}

#[test]
fn delete_shortcut() {
    let mut a = app("del");
    a.on_key(Key::Char('2'));
    a.on_key(Key::Down);
    a.on_key(Key::Char('d'));
    assert_eq!(a.confirm, Some(Confirm::DeleteShortcut(1)));
    assert!(a.confirm_question().contains("\"L3 ×2 (double click)\""), "{}", a.confirm_question());
    a.on_key(Key::Char('n'));
    assert_eq!(a.config.shortcuts.len(), 3, "n keeps it");
    a.on_key(Key::Char('d'));
    a.on_key(Key::Char('x'));
    assert_eq!(a.config.shortcuts.len(), 3, "other keys do nothing");
    a.on_key(Key::Char('y'));
    assert_eq!(a.config.shortcuts.len(), 2);
    assert!(a.confirm.is_none());
    assert!(a.config.shortcuts.iter().all(|s| s.gesture != GestureSpec::Double(Target::Key(0x13d))));
}

#[test]
fn settings_stay_within_bounds() {
    let mut a = app("settings");
    select(&mut a, Setting::DoubleClick);
    a.on_key(Key::Enter);
    assert!(a.setting_edit);
    for _ in 0..50 {
        a.on_key(Key::Right);
    }
    assert_eq!(a.config.engine.double_click_window_ms, 600);
    for _ in 0..50 {
        a.on_key(Key::Left);
    }
    assert_eq!(a.config.engine.double_click_window_ms, 150);
    a.on_key(Key::Enter);
    assert!(!a.setting_edit);
    select(&mut a, Setting::Workspaces);
    a.on_key(Key::Char('+'));
    assert_eq!(a.config.cycle, Cycle::All, "+ works without edit mode");
    assert!(a.config.engine.validate().is_ok());
}

fn ms(n: u64) -> std::time::Duration {
    std::time::Duration::from_millis(n)
}

#[test]
fn save_is_announced_only_once_the_service_runs() {
    let mut a = app("save");
    let svc = FakeService::default();
    *svc.running.borrow_mut() = true;
    a.service = ServiceState::Running;
    select(&mut a, Setting::DoubleClick);
    a.on_key(Key::Char('+'));
    let effect = a.on_key(Key::Char('s'));
    assert_eq!(effect, Effect::Save);
    a.perform(effect, &svc);
    assert!(!a.dirty());
    assert_eq!(*svc.calls.borrow(), vec!["restart"]);
    assert_eq!(a.notice.as_ref().unwrap().level, Level::Pending);
    assert!(!a.status().contains("applied"), "not before it is seen: {}", a.status());
    let t0 = Instant::now();
    a.on_service_state(ServiceState::Running, t0);
    assert!(a.service_check.is_some());
    a.on_service_state(ServiceState::Running, t0 + ms(1600));
    assert!(a.service_check.is_none());
    assert!(a.status().contains("applied"), "{}", a.status());
    assert!(a.journal.iter().any(|l| l.starts_with("[cds OK]") && l.contains("applied")), "kept in the activity log");
    assert_eq!(config::load(&a.config_path).unwrap().config, a.config);
    let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
}

#[test]
fn save_reports_a_service_that_fails() {
    let mut a = app("savefail");
    let svc = FakeService::default();
    a.service = ServiceState::Running;
    a.config.cycle = Cycle::All;
    let e = a.on_key(Key::Char('s'));
    a.perform(e, &svc);
    a.on_service_state(ServiceState::Failed, Instant::now());
    let n = a.notice.clone().unwrap();
    assert_eq!(n.level, Level::Error);
    // L'erreur reste jusqu'à la prochaine touche, qui agit quand même.
    a.on_key(Key::Char('2'));
    assert!(a.notice.is_none());
    assert_eq!(a.tab, Tab::Shortcuts);
    let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
}

#[test]
fn save_without_service_says_so() {
    let mut a = app("nosvc");
    let svc = FakeService::default();
    a.service = ServiceState::NotInstalled;
    a.config.cycle = Cycle::All;
    let e = a.on_key(Key::Char('s'));
    a.perform(e, &svc);
    assert!(svc.calls.borrow().is_empty());
    assert!(a.service_check.is_none());
    assert!(a.status().contains("not installed") && !a.status().contains("applied"), "{}", a.status());
    let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
}

#[test]
fn quit_with_unsaved_changes_asks() {
    let mut a = app("quit");
    a.config.cycle = Cycle::All;
    a.on_key(Key::Char('q'));
    assert_eq!(a.confirm, Some(Confirm::Quit));
    assert!(!a.quit);
    a.on_key(Key::Esc);
    assert!(a.confirm.is_none() && !a.quit, "Esc stays");
    a.on_key(Key::Char('q'));
    a.on_key(Key::Char('q'));
    assert!(a.quit);

    let mut a = app("savequit");
    let svc = FakeService::default();
    a.service = ServiceState::Stopped;
    a.config.cycle = Cycle::All;
    a.on_key(Key::Char('q'));
    let e = a.on_key(Key::Char('s'));
    assert_eq!(e, Effect::SaveAndQuit);
    a.perform(e, &svc);
    assert!(a.quit && !a.dirty());
    let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
}

#[test]
fn arrows_switch_tabs_everywhere() {
    let mut a = app("arrows");
    a.on_key(Key::Char('5'));
    assert_eq!(a.tab, Tab::Settings, "Settings is the fifth tab, the last");
    a.on_key(Key::Left);
    assert_eq!(a.tab, Tab::Console, "no longer stuck in Settings; the console is the fourth tab");
    assert!(!a.console.focused, "reached with the arrows: the command line has no focus");
    a.on_key(Key::Right);
    a.on_key(Key::Right);
    assert_eq!(a.tab, Tab::Dashboard, "so the arrows keep switching tabs");
    a.on_key(Key::Char('4'));
    a.on_key(Key::Char('2'));
    assert_eq!(a.tab, Tab::Shortcuts, "and the digits too");
    a.on_key(Key::Char('4'));
    a.on_key(Key::Enter);
    assert!(a.console.focused, "Enter gives the command line the focus");
    a.on_key(Key::Right);
    a.on_key(Key::Char('2'));
    assert_eq!(a.tab, Tab::Console, "while typing, keys go to the line");
    a.on_key(Key::Esc);
    a.on_key(Key::Esc);
    assert!(!a.console.focused);
    a.on_key(Key::Tab);
    assert_eq!(a.tab, Tab::Settings, "Esc gave the focus back: Tab switches tabs again");
}

#[test]
fn help_opens_and_any_key_closes() {
    let mut a = app("help");
    a.on_key(Key::Char('?'));
    assert!(a.help);
    assert_eq!(a.footer_keys(), vec![("Esc", "close help")]);
    a.on_key(Key::Char('2'));
    assert!(!a.help);
    assert_eq!(a.tab, Tab::Dashboard, "the closing key does nothing else");
}

#[test]
fn typing_in_a_field_never_triggers_shortcuts() {
    let mut a = app("typing");
    a.windows = vec![win("discord", "Discord", None)];
    a.tab = Tab::Apps;
    a.add_app_from_window(0);
    a.on_key(Key::Char('l'));
    for c in "sq?d4".chars() {
        assert_eq!(a.on_key(Key::Char(c)), Effect::None);
    }
    assert!(!a.quit && !a.help && a.confirm.is_none() && a.tab == Tab::Apps);
    a.on_key(Key::Enter);
    assert_eq!(a.config.apps[0].launch.as_deref(), Some("sq?d4"));
}

#[test]
fn start_stop_waits_for_the_real_state() {
    let mut a = app("toggle");
    let svc = FakeService::default();
    a.service = ServiceState::Stopped;
    let e = a.on_key(Key::Char('t'));
    a.perform(e, &svc);
    assert_eq!(a.notice.as_ref().unwrap().level, Level::Pending);
    let t0 = Instant::now();
    a.on_service_state(svc.state(), t0);
    a.on_service_state(svc.state(), t0 + ms(1600));
    assert_eq!(a.status(), "Service started. (Console: start)");
    assert_eq!(a.service, ServiceState::Running);
    let e = a.on_key(Key::Char('t'));
    a.perform(e, &svc);
    a.on_service_state(svc.state(), Instant::now());
    assert_eq!(a.status(), "Service stopped. (Console: stop)");
    assert_eq!(*svc.calls.borrow(), vec!["start", "stop"]);
}

#[test]
fn friendly_names() {
    assert_eq!(friendly(R3), "R3 (BTN_THUMBR)");
    assert_eq!(friendly(Target::Axis(5)), "RT (ABS_RZ)");
    assert_eq!(friendly(Target::Key(0x2c4)), "BTN_TRIGGER_HAPPY5");
}

fn win(class: &str, title: &str, launch: Option<&str>) -> OpenWindow {
    OpenWindow { class: class.into(), title: title.into(), workspace: "1".into(), launch: launch.map(Into::into) }
}

fn with_windows(name: &str) -> App {
    let mut a = app(name);
    a.windows = vec![
        win("steam_app_42", "Game", None),
        win("discord", "Friends - Discord", Some("/opt/discord/Discord")),
        win("discord", "Popout", Some("/opt/discord/Discord")),
        win("firefox", "Mozilla Firefox", Some("/usr/lib/firefox/firefox")),
    ];
    a.tab = Tab::Apps;
    a
}

#[test]
fn add_app_from_open_window() {
    let mut a = with_windows("addapp");
    assert_eq!(a.pickable_windows(), vec![0, 1, 3], "one entry per class");
    a.on_key(Key::Char('a'));
    a.on_key(Key::Down);
    a.on_key(Key::Enter);
    let app = &a.config.apps[0];
    assert_eq!((app.name.as_str(), app.class.as_str(), app.launch.as_deref()), ("Discord", "discord", Some("/opt/discord/Discord")));
    assert_eq!(app.if_focused, IfFocused::Back);
    assert_eq!(a.pickable_windows(), vec![0, 3], "configured apps are not offered again");
    assert!(a.dirty());
}

#[test]
fn no_window_to_add() {
    let mut a = app("nowin");
    a.tab = Tab::Apps;
    a.on_key(Key::Char('a'));
    assert!(a.app_form.is_none());
    assert!(a.status().contains("open the app"), "{}", a.status());
}

#[test]
fn edit_name_launch_behaviour_and_delete() {
    let mut a = with_windows("editapp");
    a.add_app_from_window(1);
    a.add_app_from_window(3);
    a.app_sel = 1;
    // Renommer : « q » se tape dans le champ, il ne quitte pas.
    a.on_key(Key::Char('n'));
    for _ in 0.."Firefox".len() {
        a.on_key(Key::Backspace);
    }
    for c in "discord".chars() {
        a.on_key(Key::Char(c));
    }
    a.on_key(Key::Enter);
    assert!(a.status().contains("already used"), "names stay unique: {}", a.status());
    for _ in 0..7 {
        a.on_key(Key::Backspace);
    }
    for c in "Web q".chars() {
        a.on_key(Key::Char(c));
    }
    a.on_key(Key::Enter);
    assert!(!a.quit);
    assert_eq!(a.config.apps[1].name, "Web q");
    // Commande vide = jamais lancée.
    a.on_key(Key::Char('l'));
    for _ in 0..100 {
        a.on_key(Key::Backspace);
    }
    a.on_key(Key::Enter);
    assert_eq!(a.config.apps[1].launch, None);
    a.on_key(Key::Char('f'));
    assert_eq!(a.config.apps[1].if_focused, IfFocused::Stay);
    // Un raccourci vers l'application est retiré avec elle.
    a.add_shortcut(GestureSpec::Double(A), Action::FocusApp(1)).unwrap();
    a.tab = Tab::Apps;
    a.on_key(Key::Char('d'));
    assert_eq!(a.confirm_question(), "Delete Web q and its shortcut?");
    a.on_key(Key::Enter);
    assert_eq!(a.config.apps.len(), 1);
    assert!(a.status().contains("and its shortcut"), "{}", a.status());
    assert!(a.config.shortcuts.iter().all(|s| s.action != Action::FocusApp(1)));
}

#[test]
fn wizard_offers_apps_and_back_to_game() {
    let mut a = with_windows("wizapp");
    a.tab = Tab::Shortcuts;
    a.on_key(Key::Char('a'));
    a.on_press(A, "Xbox");
    a.on_key(Key::Enter); // double click
    for _ in 0..4 {
        a.on_key(Key::Down);
    }
    a.on_key(Key::Enter); // show an app...
    assert!(a.wizard.is_none() && a.status().contains("Apps tab"), "no app yet: {}", a.status());

    a.add_app_from_window(1);
    a.add_app_from_window(3);
    a.on_key(Key::Char('a'));
    a.on_press(A, "Xbox");
    a.on_key(Key::Enter);
    for _ in 0..4 {
        a.on_key(Key::Down);
    }
    a.on_key(Key::Enter);
    a.on_key(Key::Down);
    a.on_key(Key::Enter);
    assert_eq!(a.config.shortcuts.last().unwrap().action, Action::FocusApp(1));
    assert_eq!(a.config.describe_action(&Action::FocusApp(1)), "show Firefox");

    a.on_key(Key::Char('a'));
    a.on_press(R3, "Xbox");
    a.on_key(Key::Down);
    a.on_key(Key::Enter); // single click R3
    for _ in 0..5 {
        a.on_key(Key::Down);
    }
    a.on_key(Key::Enter);
    assert_eq!(
        a.config.shortcuts.last().unwrap(),
        &Shortcut { gesture: GestureSpec::Single(R3), action: Action::BackToGame, enabled: true }
    );

    // Dernier choix : ouvrir cds (aucun raccourci ne le fait par défaut).
    assert!(!Config::defaults().shortcuts.iter().any(|s| s.action == Action::OpenCds), "no default shortcut opens cds");
    a.on_key(Key::Char('a'));
    a.on_press(A, "Xbox");
    a.on_key(Key::Down);
    a.on_key(Key::Enter); // single click A
    for _ in 0..9 {
        a.on_key(Key::Down);
    }
    a.on_key(Key::Enter);
    assert_eq!(a.config.shortcuts.last().unwrap().action, Action::OpenCds);
    assert_eq!(action_text(&a.config, &Action::OpenCds), "open Controller Desktop Switcher");
}

#[test]
fn shortcut_from_the_apps_tab() {
    let mut a = with_windows("appshortcut");
    a.add_app_from_window(1);
    assert!(a.status().contains("Press Enter"), "{}", a.status());
    a.on_key(Key::Enter);
    assert_eq!(a.wizard, Some(Wizard::Button));
    a.on_press(A, "Xbox");
    a.on_key(Key::Enter); // double click : pas d'étape « action »
    assert!(a.wizard.is_none());
    assert_eq!(
        a.config.shortcuts.last().unwrap(),
        &Shortcut { gesture: GestureSpec::Double(A), action: Action::FocusApp(0), enabled: true }
    );
    assert_eq!(a.shortcuts_of_app(0), vec![GestureSpec::Double(A)]);
    assert_eq!(a.tab, Tab::Apps);
    // Combo depuis Apps, puis annulation : la prochaine fois depuis Shortcuts, l'action est redemandée.
    a.on_key(Key::Char('k'));
    a.on_press(A, "Xbox");
    a.on_key(Key::Down);
    a.on_key(Key::Down);
    a.on_key(Key::Enter);
    a.on_key(Key::Esc);
    assert!(a.wizard_preset.is_none());
    a.tab = Tab::Shortcuts;
    a.on_key(Key::Char('a'));
    a.on_press(A, "Xbox");
    a.on_key(Key::Enter);
    assert!(matches!(a.wizard, Some(Wizard::Action { .. })));
}

#[test]
fn disable_instead_of_delete() {
    let mut a = app("toggle-sc");
    a.tab = Tab::Shortcuts;
    let n = a.config.shortcuts.len();
    a.on_key(Key::Char('e'));
    assert!(!a.config.shortcuts[0].enabled);
    assert_eq!(a.config.shortcuts.len(), n, "kept");
    assert!(a.footer_keys().contains(&("e", "enable")));
    // Même geste ajouté pendant qu'il est désactivé : réactiver l'ancien est refusé.
    let g = a.config.shortcuts[0].gesture;
    a.add_shortcut(g, Action::Workspace(7)).unwrap();
    a.shortcut_sel = 0;
    a.on_key(Key::Char(' '));
    assert!(!a.config.shortcuts[0].enabled);
    assert!(a.status().contains("Can't enable") && a.status().contains("workspace 7"), "names the other shortcut: {}", a.status());
    // Après désactivation de l'autre, ça marche.
    a.toggle_shortcut(n);
    a.toggle_shortcut(0);
    assert!(a.config.shortcuts[0].enabled);
    assert!(a.dirty());
}

#[test]
fn disabled_app_blocks_its_shortcut_flow() {
    let mut a = with_windows("toggle-app");
    a.add_app_from_window(1);
    a.on_key(Key::Char('e'));
    assert!(!a.config.apps[0].enabled);
    assert!(!a.footer_keys().iter().any(|(k, _)| *k == "Enter"), "Enter is hidden while disabled");
    a.on_key(Key::Enter);
    assert!(a.wizard.is_none() && a.status().contains("disabled"), "{}", a.status());
    a.on_key(Key::Char('e'));
    assert!(a.config.apps[0].enabled);
}

#[test]
fn footer_only_lists_what_works_now() {
    let mut a = app("footer");
    a.service = ServiceState::Running;
    let keys = a.footer_keys();
    assert!(keys.contains(&("t", "stop service")) && keys.contains(&("r", "restart service")));
    assert!(!keys.iter().any(|(k, _)| *k == "s"), "nothing to save");
    a.service = ServiceState::Stopped;
    let keys = a.footer_keys();
    assert!(keys.contains(&("t", "start service")) && !keys.iter().any(|(k, _)| *k == "r"));
    assert_eq!(a.on_key(Key::Char('r')), Effect::None);
    a.service = ServiceState::NotInstalled;
    assert!(!a.footer_keys().iter().any(|(k, _)| *k == "t"));
    assert_eq!(a.on_key(Key::Char('t')), Effect::None);
    a.config.cycle = Cycle::All;
    assert!(a.footer_keys().contains(&("s", "save")));
    a.tab = Tab::Apps;
    assert!(!a.footer_keys().iter().any(|(k, _)| *k == "d"), "no app selected: no delete");
}

#[test]
fn windows_offers_only_app_actions() {
    let mut a = with_windows("winmode");
    a.windows_mode = true;
    a.add_app_from_window(1);
    a.tab = Tab::Shortcuts;
    a.on_key(Key::Char('a'));
    a.on_press(A, "XInput #1");
    a.on_key(Key::Enter);
    assert_eq!(a.action_choices(), vec!["show an app…", "back to the game", "open Controller Desktop Switcher"]);
    a.on_key(Key::Enter); // show an app...
    a.on_key(Key::Enter); // Discord
    assert_eq!(a.config.shortcuts.last().unwrap().action, Action::FocusApp(0));
    assert!(a.unavailable_here(&Action::NextWorkspace));
    assert!(!a.unavailable_here(&Action::BackToGame));
    assert!(!a.unavailable_here(&Action::OpenCds), "opening cds works on Windows too");
}

#[test]
fn names_from_window_classes() {
    assert_eq!(suggest_name("discord"), "Discord");
    assert_eq!(suggest_name("com.spotify.Client"), "Client");
    assert_eq!(suggest_name("Spotify"), "Spotify");
    assert_eq!(suggest_name(""), "App");
}

#[test]
fn reset_settings_only_or_everything() {
    let mut a = with_discord("reset");
    a.on_key(Key::Char('5'));
    a.config.engine.double_click_window_ms = 450;
    a.config.mouse = false;
    let (apps, shortcuts) = (a.config.apps.clone(), a.config.shortcuts.clone());
    assert!(!apps.is_empty());
    a.on_key(Key::Char('R'));
    assert_eq!(a.confirm, Some(Confirm::Reset));
    assert_eq!(a.confirm_buttons(), vec![(Key::Char('s'), "Settings only"), (Key::Char('a'), "Everything"), (Key::Esc, "Cancel")]);
    assert_eq!(a.footer_keys(), vec![("←/→", "choose"), ("Enter", "confirm"), ("Esc", "cancel")]);
    a.on_key(Key::Esc);
    assert_eq!(a.config.engine.double_click_window_ms, 450, "Esc keeps everything");
    // Entrée = premier bouton = réglages seuls.
    a.on_key(Key::Char('R'));
    a.on_key(Key::Enter);
    let d = Config::platform_defaults();
    assert_eq!((a.config.engine.double_click_window_ms, a.config.mouse), (d.engine.double_click_window_ms, d.mouse));
    assert_eq!((&a.config.apps, &a.config.shortcuts), (&apps, &shortcuts), "apps and shortcuts kept");
    assert!(a.notice.as_ref().is_some_and(|n| n.text.contains("Settings are back")), "{:?}", a.notice);
    a.on_key(Key::Char('R'));
    a.on_key(Key::Char('a'));
    assert_eq!(a.config, Config::platform_defaults());
    assert!(a.dirty() || a.saved == Config::platform_defaults(), "written only with s");
}

#[test]
fn emergency_settings_show_the_pair() {
    let mut a = app("emergencypair");
    a.config.emergency = (config::Target::Key(0x130), config::Target::Key(0x131));
    assert_eq!(a.setting_value(Setting::EmergencyButtons), "A + B", "a pair chosen on the controller shows as itself");
    a.config.emergency_enabled = false;
    assert!(
        a.add_shortcut(GestureSpec::Combo { hold: config::Target::Key(0x130), button: config::Target::Key(0x131) }, Action::NextWorkspace)
            .is_ok(),
        "the combo is free when the emergency switch is off"
    );
}

#[test]
fn other_emergency_buttons_are_pressed_on_the_controller() {
    let mut a = app("emergencypick");
    select(&mut a, Setting::EmergencyButtons);
    a.on_key(Key::Enter); // mode modification
    a.on_key(Key::Left); // de View + Menu vers « Autres boutons… »
    assert_eq!(a.wizard, Some(Wizard::Emergency { first: None }), "reachable with the keyboard, opens the choice");
    assert!(a.capturing(), "shortcuts paused while choosing");
    assert!(a.footer_keys().contains(&("Esc", "cancel")));
    a.on_press(Target::Key(0x130), "Xbox");
    assert_eq!(a.wizard, Some(Wizard::Emergency { first: Some(Target::Key(0x130)) }));
    a.on_press(Target::Key(0x130), "Xbox");
    assert!(a.wizard.is_some(), "the same button twice is refused");
    a.on_press(Target::Key(0x131), "Xbox");
    assert!(a.wizard.is_none());
    assert_eq!(a.config.emergency, (Target::Key(0x130), Target::Key(0x131)));
    assert_eq!(a.setting_value(Setting::EmergencyButtons), "A + B");
    assert!(a.notice.as_ref().is_some_and(|n| n.text.contains("A + B")));
    // Un clic sur « Autres boutons… » fait pareil ; Échap annule sans rien changer.
    a.pick_emergency_buttons();
    a.on_key(Key::Esc);
    assert!(a.wizard.is_none() && a.config.emergency == (Target::Key(0x130), Target::Key(0x131)));
}

#[test]
fn new_settings_toggle() {
    let mut a = app("newsettings");
    select(&mut a, Setting::Updates);
    a.on_key(Key::Char('+'));
    assert_eq!(a.config.updates, config::UpdateMode::Ask);
    assert_eq!(a.setting_value(Setting::Updates), "Ask");
    a.on_key(Key::Char('+'));
    assert_eq!(a.config.updates, config::UpdateMode::Auto);
    a.on_key(Key::Char('-'));
    a.on_key(Key::Char('-'));
    assert_eq!(a.config.updates, config::UpdateMode::Off);
    // Linux : pas de réglage Windows dans la liste ; Windows : pas de réglage Linux.
    assert!(!a.settings().contains(&Setting::FocusAssist));
    a.windows_mode = true;
    assert!(a.settings().contains(&Setting::ControllerInput) && !a.settings().contains(&Setting::Workspaces));
}

#[test]
fn details_are_always_shown_and_about_cannot_be_edited() {
    let mut a = app("details");
    select(&mut a, Setting::Updates);
    assert!(!a.footer_keys().iter().any(|(k, _)| *k == "i"), "no key needed for the details");
    select(&mut a, Setting::About);
    a.on_key(Key::Enter);
    assert!(!a.setting_edit, "About is information only");
    assert!(!a.footer_keys().iter().any(|(k, _)| *k == "Enter"));
}

#[test]
fn autosave_waits_then_saves_and_applies() {
    let mut a = app("autosave");
    let svc = FakeService::default();
    *svc.running.borrow_mut() = true;
    a.service = ServiceState::Running;
    select(&mut a, Setting::DoubleClick);
    a.on_key(Key::Char('+'));
    assert!(!a.autosave_tick(Instant::now() + ms(5000), &svc), "off by default: nothing saved");
    assert!(a.dirty());
    a.config.autosave = true;
    a.on_key(Key::Char('+'));
    assert!(!a.autosave_due(Instant::now()), "not right after a change");
    assert!(a.autosave_tick(Instant::now() + ms(1100), &svc));
    assert!(!a.dirty());
    assert_eq!(*svc.calls.borrow(), vec!["restart"], "one restart for several changes");
    assert_eq!(config::load(&a.config_path).unwrap().config, a.config);
    let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
}

#[test]
fn autosave_never_interrupts_and_q_saves() {
    let mut a = app("autosave2");
    a.config.autosave = true;
    a.saved.autosave = true;
    select(&mut a, Setting::DoubleClick);
    a.on_key(Key::Enter);
    a.on_key(Key::Right);
    assert!(a.setting_edit);
    assert!(!a.autosave_due(Instant::now() + ms(5000)), "value still being adjusted");
    a.on_key(Key::Enter);
    assert!(a.autosave_due(Instant::now() + ms(5000)));
    assert_eq!(a.on_key(Key::Char('q')), Effect::SaveAndQuit, "q quits at once, saving first");
    assert!(a.confirm.is_none(), "autosave: no save question");
    // Désactiver l'enregistrement automatique : ce choix est enregistré lui aussi.
    let mut b = app("autosave3");
    b.config.autosave = true;
    b.saved.autosave = true;
    b.config.autosave = false;
    assert!(b.autosave_due(Instant::now() + ms(5000)));
}

#[test]
fn technical_codes_become_usual_names() {
    assert_eq!(friendly_codes("double click BTN_THUMBR (Xbox) → next workspace"), "double click R3 (Xbox) → next workspace");
    assert_eq!(friendly_codes("hold BTN_SELECT + BTN_THUMBL"), "hold View + L3");
    assert_eq!(friendly_codes("BTN_TRIGGER_HAPPY1 pressed"), "BTN_TRIGGER_HAPPY1 pressed", "no usual name: unchanged");
    assert_eq!(describe_gesture(GestureSpec::Double(Target::Key(0x13e))), "R3 ×2 (double click)");
}

fn with_discord(name: &str) -> App {
    let mut a = app(name);
    a.config.apps =
        vec![AppSpec { name: "Discord".into(), class: "discord".into(), launch: None, if_focused: IfFocused::Back, enabled: true }];
    a.config.shortcuts.push(Shortcut { gesture: GestureSpec::Double(Target::Key(0x13d)), action: Action::FocusApp(0), enabled: true });
    a
}

#[test]
fn remove_an_apps_shortcut_but_keep_the_app() {
    let mut a = with_discord("removeshortcut");
    let others = a.config.shortcuts.len() - 1;
    a.on_key(Key::Char('3'));
    assert!(a.footer_keys().contains(&("x", "remove shortcut")));
    a.on_key(Key::Char('x'));
    assert_eq!(a.confirm, Some(Confirm::RemoveAppShortcuts(0)));
    assert!(a.confirm_question().contains("L3 ×2 (double click)") && a.confirm_question().contains("stays in your apps"));
    assert_eq!(a.confirm_buttons(), vec![(Key::Char('y'), "Yes"), (Key::Char('n'), "No")]);
    assert_eq!(a.footer_keys(), vec![("←/→", "choose"), ("Enter", "confirm"), ("Esc", "cancel")]);
    a.on_key(Key::Char('n'));
    assert_eq!(a.shortcuts_of_app(0).len(), 1, "Esc keeps it");
    a.on_key(Key::Char('x'));
    a.on_key(Key::Char('y'));
    assert!(a.shortcuts_of_app(0).is_empty());
    assert_eq!(a.config.apps.len(), 1, "the app stays");
    assert_eq!(a.config.shortcuts.len(), others, "other shortcuts untouched");
    assert!(!a.footer_keys().iter().any(|(k, _)| *k == "x"), "nothing left to remove");
}

#[test]
fn confirmations_are_yes_or_no() {
    let mut a = with_discord("confirmkeys");
    a.on_key(Key::Char('3'));
    a.on_key(Key::Char('d'));
    assert_eq!(a.confirm_buttons(), vec![(Key::Char('y'), "Yes"), (Key::Char('n'), "No")]);
    assert_eq!(a.footer_keys(), vec![("←/→", "choose"), ("Enter", "confirm"), ("Esc", "cancel")]);
    a.on_key(Key::Char('n'));
    assert_eq!(a.config.apps.len(), 1, "n: nothing deleted");
    a.on_key(Key::Char('d'));
    a.on_key(Key::Esc);
    assert_eq!(a.config.apps.len(), 1, "Esc also cancels");
}

#[test]
fn q_quits_at_once_from_anywhere_but_a_field() {
    // Écran principal, onglet secondaire, aide, fenêtre de confirmation, choix d'un bouton.
    type Setup = (&'static str, fn(&mut App));
    let setups: [Setup; 6] = [
        ("dashboard", |_| {}),
        ("settings tab", |a| a.tab = Tab::Settings),
        ("help", |a| a.help = true),
        ("delete question", |a| {
            a.tab = Tab::Shortcuts;
            a.on_key(Key::Char('d'));
        }),
        ("choosing a button", |a| {
            a.tab = Tab::Shortcuts;
            a.on_key(Key::Char('a'));
        }),
        ("value being changed", |a| {
            select(a, Setting::DoubleClick);
            a.on_key(Key::Enter);
            a.on_key(Key::Right);
        }),
    ];
    for (name, setup) in setups {
        let mut a = app(&format!("qnow{}", name.len()));
        setup(&mut a);
        assert_eq!(a.on_key(Key::Char('q')), Effect::None, "{name}");
        assert!(a.quit && a.confirm.is_none(), "{name}: q quits without a question");
        assert_eq!(a.config.shortcuts.len(), Config::defaults().shortcuts.len(), "{name}: nothing deleted");
    }
    let mut a = app("qupper");
    a.on_key(Key::Char('Q'));
    assert!(a.quit, "Shift+Q too");
}

#[test]
fn escape_on_the_dashboard_asks_and_q_confirms() {
    let mut a = app("escquit");
    a.on_key(Key::Esc);
    assert!(!a.quit, "Esc never quits by itself");
    assert_eq!(a.confirm_question(), "Close the cds window?");
    assert_eq!(a.confirm_buttons(), vec![(Key::Char('q'), "Quit"), (Key::Esc, "Cancel")]);
    assert_eq!(a.global_keys()[2], ("q", "quit", true));
    a.on_key(Key::Esc);
    assert!(a.confirm.is_none() && !a.quit, "Esc: back to the application");
    a.on_key(Key::Esc);
    a.on_key(Key::Char('q'));
    assert!(a.quit, "q in the question quits");
    let mut b = app("escenter");
    b.on_key(Key::Esc);
    b.on_key(Key::Enter);
    assert!(b.quit, "Enter also confirms");
}

#[test]
fn unsaved_changes_are_the_only_question_q_asks() {
    let mut b = app("quitdirty");
    b.config.cycle = Cycle::All;
    b.on_key(Key::Char('q'));
    assert!(!b.quit && b.confirm == Some(Confirm::Quit));
    assert_eq!(b.confirm_buttons(), vec![(Key::Char('s'), "Save and quit"), (Key::Char('q'), "Quit without saving"), (Key::Esc, "Cancel")]);
    assert_eq!(b.on_key(Key::Char('s')), Effect::SaveAndQuit);
    let mut c = app("quitdirty2");
    c.config.cycle = Cycle::All;
    c.on_key(Key::Char('q'));
    c.on_key(Key::Char('q'));
    assert!(c.quit && c.dirty(), "q q: quit without saving");
    let mut d = app("quitdirty3");
    d.config.cycle = Cycle::All;
    d.on_key(Key::Char('q'));
    assert_eq!(d.on_key(Key::Enter), Effect::SaveAndQuit, "Enter is the safe choice: nothing lost");
    let mut e = app("quitdirty4");
    e.config.cycle = Cycle::All;
    e.on_key(Key::Char('q'));
    e.on_key(Key::Esc);
    assert!(!e.quit && e.confirm.is_none() && e.dirty(), "Esc: stay, changes kept");
    // Un changement pas encore validé (Entrée) est annulé, il ne compte pas.
    let mut f = app("quitedit");
    select(&mut f, Setting::DoubleClick);
    f.on_key(Key::Enter);
    f.on_key(Key::Right);
    f.on_key(Key::Char('q'));
    assert!(f.quit && !f.dirty());
}

#[test]
fn global_keys_follow_what_has_the_keyboard() {
    let mut a = with_discord("globals");
    assert_eq!(a.global_keys(), [("Tab", "tabs", true), ("?", "help", true), ("q", "quit", true)]);
    assert!(!a.footer_keys().iter().any(|(k, _)| ["Tab", "?", "q", "←/→"].contains(k)), "no global key repeated on the left");
    a.on_key(Key::Char('3'));
    a.on_key(Key::Char('d'));
    assert_eq!(a.global_keys(), [("Tab", "tabs", false), ("?", "help", false), ("q", "quit", true)], "dialog");
    a.on_key(Key::Char('?'));
    assert!(!a.help, "? does nothing in a dialog");
    a.on_key(Key::Tab);
    assert_eq!(a.tab, Tab::Apps, "Tab does not switch behind a dialog");
    a.on_key(Key::Esc);
    a.on_key(Key::Char('n'));
    assert!(a.typing());
    assert_eq!(a.global_keys(), [("Tab", "tabs", false), ("?", "help", false), ("q", "quit", false)], "typing");
    a.on_key(Key::Char('?'));
    a.on_key(Key::Char('Q'));
    assert!(!a.quit && !a.help);
    match &a.app_form {
        Some(AppForm::Edit { input, .. }) => assert!(input.text.ends_with("?Q"), "typed: {}", input.text),
        other => panic!("{other:?}"),
    }
}

fn with_three(name: &str) -> App {
    let mut a = with_discord(name);
    // Même bouton, trois gestes différents : B, B ×2, View + B.
    let b = Target::Key(0x131);
    for gesture in [GestureSpec::Single(b), GestureSpec::Combo { hold: Target::Key(0x13a), button: b }] {
        a.config.shortcuts.push(Shortcut { gesture, action: Action::FocusApp(0), enabled: true });
    }
    a.saved = a.config.clone();
    a.tab = Tab::Apps;
    a
}

#[test]
fn remove_one_several_or_all_shortcuts_of_an_app() {
    // Un seul, celui qui est surligné (rien de coché).
    let mut a = with_three("removeone");
    assert!(a.footer_keys().contains(&("x", "remove shortcuts")));
    a.on_key(Key::Char('x'));
    assert!(matches!(a.app_form, Some(AppForm::Remove { .. })), "several: choose which");
    assert!(a.footer_keys().contains(&("Enter", "remove this one")));
    a.on_key(Key::Down);
    a.on_key(Key::Enter);
    let left: Vec<String> = a.shortcuts_of_app(0).into_iter().map(gesture_notation).collect();
    assert_eq!(left, vec!["L3 ×2".to_string(), "View + B".to_string()]);
    assert!(a.notice.as_ref().unwrap().text.contains("has 2 left"));
    assert_eq!(a.config.shortcuts.len(), Config::defaults().shortcuts.len() + 2, "other shortcuts untouched");

    // Plusieurs : Espace coche (et descend), Entrée retire les cochés.
    let mut a = with_three("removesome");
    a.on_key(Key::Char('x'));
    a.on_key(Key::Char(' '));
    a.on_key(Key::Down);
    a.on_key(Key::Char(' '));
    assert!(a.footer_keys().contains(&("Enter", "remove selected")));
    a.on_key(Key::Enter);
    assert_eq!(a.shortcuts_of_app(0).into_iter().map(gesture_notation).collect::<Vec<_>>(), vec!["B".to_string()]);

    // Tous : a coche tout (et décoche tout).
    let mut a = with_three("removeall");
    a.on_key(Key::Char('x'));
    a.on_key(Key::Char('a'));
    assert!(a.footer_keys().contains(&("a", "select none")));
    a.on_key(Key::Enter);
    assert!(a.shortcuts_of_app(0).is_empty() && a.config.apps.len() == 1, "all gone, the app stays");
    assert!(a.notice.as_ref().unwrap().text.contains("none now"));

    // Échap : rien ne change.
    let mut a = with_three("removecancel");
    a.on_key(Key::Char('x'));
    a.on_key(Key::Char('a'));
    a.on_key(Key::Esc);
    assert_eq!(a.shortcuts_of_app(0).len(), 3);
    assert!(!a.dirty());
}

#[test]
fn the_same_button_with_different_gestures_reads_differently() {
    let b = Target::Key(0x131);
    let notations: Vec<String> =
        [GestureSpec::Single(b), GestureSpec::Double(b), GestureSpec::Combo { hold: Target::Key(0x13a), button: b }]
            .map(gesture_notation)
            .to_vec();
    assert_eq!(notations, ["B", "B ×2", "View + B"]);
    assert_eq!(gesture_meaning(GestureSpec::Combo { hold: Target::Key(0x13a), button: b }), "combo (hold View)");
}

#[test]
fn a_shortcut_shows_only_its_own_conflicts_in_words() {
    let mut a = with_three("conflicts");
    a.config.shortcuts.push(Shortcut { gesture: GestureSpec::Double(Target::Key(0x131)), action: Action::FocusApp(0), enabled: true });
    let index = |g: &str| a.config.shortcuts.iter().position(|s| gesture_notation(s.gesture) == g).unwrap();
    assert!(a.conflicts_of(index("R3 ×2")).is_empty(), "R3 has nothing to do with B");
    let single = a.conflicts_of(index("B"));
    assert_eq!(single.len(), 1);
    assert!(single[0].contains("\"B ×2 → show Discord\"") && !single[0].contains('#'), "{single:?}");
    assert!(a.conflicts_of(index("B ×2"))[0].contains("\"B → show Discord\" waits"));
}

#[test]
fn a_failed_pause_is_announced() {
    let mut a = app("capturefail");
    a.on_key(Key::Char('2'));
    a.on_key(Key::Char('a'));
    a.capture_failed("cannot write /run/x");
    let n = a.notice.as_ref().unwrap();
    assert_eq!(n.level, Level::Warning);
    assert!(n.text.contains("could not be paused") && n.text.contains("/run/x"));
    assert!(a.capturing(), "the choice goes on: the user decides");
}

#[test]
fn text_input_edits_anywhere_and_accepts_pastes() {
    let mut i = TextInput::new("discrd");
    assert_eq!(i.cursor, 6);
    for k in [Key::Left, Key::Left] {
        i.key(k);
    }
    i.key(Key::Char('o'));
    assert_eq!((i.text.as_str(), i.cursor), ("discord", 5));
    i.key(Key::Home);
    i.key(Key::Delete);
    assert_eq!(i.text, "iscord");
    i.key(Key::End);
    i.key(Key::Backspace);
    assert_eq!(i.text, "iscor");
    assert!(!i.key(Key::Enter), "Enter is not for the field");
    let mut p = TextInput::new("");
    p.insert("flatpak run\ncom.discordapp.Discord\t");
    assert_eq!(p.text, "flatpak run com.discordapp.Discord ", "newlines and tabs become spaces");
    p.insert(&"x".repeat(500));
    assert_eq!(p.text.chars().count(), TextInput::MAX, "bounded");
    let mut e = TextInput::new("é");
    e.key(Key::Left);
    e.key(Key::Char('à'));
    assert_eq!(e.text, "àé", "multi-byte characters");
}

#[test]
fn paste_goes_into_the_field_only() {
    let mut a = with_discord("paste");
    a.on_paste("ignored");
    assert_eq!(a.config.apps[0].name, "Discord");
    a.on_key(Key::Char('3'));
    a.on_key(Key::Char('l'));
    a.on_paste("/opt/discord/Discord --start-minimized");
    a.on_key(Key::Enter);
    assert_eq!(a.config.apps[0].launch.as_deref(), Some("/opt/discord/Discord --start-minimized"));
}

#[test]
fn dialog_buttons_follow_arrows_and_enter() {
    let mut a = with_discord("buttons");
    a.on_key(Key::Char('3'));
    a.on_key(Key::Char('d'));
    assert_eq!(a.button_focus, 0, "Yes is active: Enter does what it always did");
    a.on_key(Key::Right);
    assert_eq!(a.button_focus, 1);
    a.on_key(Key::Right);
    assert_eq!(a.button_focus, 1, "stays on the last one");
    a.on_key(Key::Enter);
    assert!(a.confirm.is_none() && a.config.apps.len() == 1, "Enter on No keeps the app");
    a.on_key(Key::Char('d'));
    assert_eq!(a.button_focus, 0, "a new question starts on its first button");
    a.on_key(Key::Enter);
    assert!(a.config.apps.is_empty(), "Enter on Yes deletes");
    // Quitter : → puis Entrée = Cancel.
    let mut q = app("buttonsquit");
    q.on_key(Key::Esc);
    q.on_key(Key::Right);
    q.on_key(Key::Enter);
    assert!(q.confirm.is_none() && !q.quit);
    q.on_key(Key::Esc);
    q.on_key(Key::Enter);
    assert!(q.quit, "Quit is the first button");
}

#[test]
fn apps_commands_say_what_they_change() {
    let a = with_three("verbs");
    let keys = a.footer_keys();
    assert!(keys.contains(&("l", "change if closed")) && keys.contains(&("f", "change pressed again")), "{keys:?}");
    assert!(!keys.iter().any(|(k, _)| *k == "Esc"), "no Esc back hint");
}

#[test]
fn escape_goes_back_one_step_at_a_time() {
    let mut a = app("escape");
    select(&mut a, Setting::Updates);
    a.on_key(Key::Char('?'));
    a.on_key(Key::Esc);
    assert!(!a.help && a.tab == Tab::Settings, "1. the help closes");
    a.on_key(Key::Esc);
    assert_eq!(a.confirm, Some(Confirm::Quit), "2. nothing open: quit? (tabs are all at the same level)");
    assert_eq!(a.tab, Tab::Settings, "Esc does not jump to another tab");
    a.on_key(Key::Esc);
    assert!(a.confirm.is_none() && !a.quit);
    // Une erreur affichée : Échap la ferme seulement.
    a.notify(Level::Error, "boom");
    a.on_key(Key::Esc);
    assert!(a.notice.is_none() && a.confirm.is_none(), "Esc only dismisses the error");
}

#[test]
fn typing_q_or_escape_in_a_field_never_quits() {
    let mut a = with_discord("typingquit");
    a.on_key(Key::Char('3'));
    a.on_key(Key::Char('n'));
    a.on_key(Key::Char('q'));
    assert!(a.confirm.is_none() && !a.quit, "q is typed into the name");
    a.on_key(Key::Esc);
    assert!(a.app_form.is_none() && a.confirm.is_none() && a.tab == Tab::Apps, "Esc only closes the field");
}

#[test]
fn ctrl_c_quits_like_q_even_in_a_field() {
    let mut a = with_discord("ctrlc");
    a.saved = a.config.clone();
    a.on_key(Key::Char('2'));
    a.on_key(Key::Char('a'));
    assert!(a.capturing());
    a.on_key(Key::Interrupt);
    assert!(a.quit && a.wizard.is_none() && !a.capturing());
    let mut b = with_discord("ctrlcfield");
    b.saved = b.config.clone();
    b.on_key(Key::Char('3'));
    b.on_key(Key::Char('n'));
    b.on_key(Key::Interrupt);
    assert!(b.quit, "Ctrl+C is never text");
}

#[test]
fn escape_restores_a_value_being_changed() {
    let mut a = app("revert");
    select(&mut a, Setting::DoubleClick);
    a.on_key(Key::Enter);
    a.on_key(Key::Right);
    a.on_key(Key::Right);
    assert_eq!(a.config.engine.double_click_window_ms, 350);
    a.on_key(Key::Esc);
    assert_eq!(a.config.engine.double_click_window_ms, 300, "Esc cancels the change");
    assert!(!a.setting_edit && !a.dirty());
    a.on_key(Key::Enter);
    a.on_key(Key::Right);
    a.on_key(Key::Enter);
    assert_eq!(a.config.engine.double_click_window_ms, 325, "Enter keeps it");
}

#[test]
fn space_home_and_end() {
    let mut a = app("spacehome");
    select(&mut a, Setting::Autosave);
    a.on_key(Key::Char(' '));
    assert!(a.config.autosave, "Space changes a choice");
    a.on_key(Key::End);
    assert_eq!(a.current_setting(), Setting::About);
    a.on_key(Key::Home);
    assert_eq!(a.setting_sel, 0);
    let before = a.config.clone();
    select(&mut a, Setting::DoubleClick);
    a.on_key(Key::Char(' '));
    assert_eq!(a.config, before, "Space does not change a number by surprise");
}

#[test]
fn settings_changed_elsewhere_are_reloaded_or_announced() {
    let mut a = app("external");
    config::save(&a.config, &a.config_path).unwrap();
    a.file_stamp = None;
    // Autre fenêtre / cds config : le fichier change.
    let mut other = a.config.clone();
    other.autosave = true;
    config::save(&other, &a.config_path).unwrap();
    a.check_settings_file();
    assert!(a.config.autosave && !a.dirty(), "nothing pending here: reloaded");
    assert!(a.notice.as_ref().unwrap().text.contains("reloaded"));
    // Changement en cours ici : on prévient au lieu d'écraser.
    a.config.cycle = Cycle::All;
    other.autosave = false;
    std::thread::sleep(std::time::Duration::from_millis(20));
    config::save(&other, &a.config_path).unwrap();
    a.file_stamp = None;
    a.check_settings_file();
    assert_eq!(a.config.cycle, Cycle::All, "pending change kept");
    assert!(a.notice.as_ref().unwrap().text.contains("replaces those changes"));
    let _ = std::fs::remove_dir_all(a.config_path.parent().unwrap());
}

#[test]
fn autosave_says_editing_until_the_value_is_done() {
    let mut a = app("editingbadge");
    a.config.autosave = true;
    a.saved.autosave = true;
    select(&mut a, Setting::DoubleClick);
    a.on_key(Key::Enter);
    a.on_key(Key::Right);
    assert!(a.editing() && a.dirty());
    a.on_key(Key::Enter);
    assert!(!a.editing());
}
