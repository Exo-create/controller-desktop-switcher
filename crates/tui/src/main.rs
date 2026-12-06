//! cds : interface en terminal de Controller Desktop Switcher.

#[macro_use]
mod i18n;
mod app;
#[cfg(any(target_os = "linux", windows))]
mod cli;
#[cfg(any(target_os = "linux", windows))]
mod commands;
#[cfg(any(target_os = "linux", windows))]
mod complete;
#[cfg(any(target_os = "linux", windows))]
mod console;
mod fonts;
mod notify;
#[cfg(any(target_os = "linux", windows))]
mod output;
#[cfg(target_os = "linux")]
mod pads;
#[cfg(windows)]
mod pads_win;
mod settings;
#[cfg(target_os = "linux")]
mod system;
#[cfg(windows)]
mod system_win;
mod theme;
mod ui;
mod widgets;

#[cfg(windows)]
use {pads_win as pads, system_win as system};

/// Attente maximale d'une touche : réactivité du clavier.
#[cfg(any(target_os = "linux", windows))]
const KEY_POLL: std::time::Duration = std::time::Duration::from_millis(50);
/// Deux clics au même endroit dans ce délai : un double clic.
const DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(400);
/// Sans événement, l'écran n'est redessiné que pour les compteurs (« 2 s ago ») et l'indicateur d'attente.
#[cfg(any(target_os = "linux", windows))]
const IDLE_REDRAW: std::time::Duration = std::time::Duration::from_millis(250);
/// Relecture de l'état du service, des manettes et des fenêtres.
#[cfg(any(target_os = "linux", windows))]
const REFRESH: std::time::Duration = std::time::Duration::from_secs(2);
/// Relecture rapide pendant une vérification (enregistrer, démarrer…).
#[cfg(any(target_os = "linux", windows))]
const CHECK_REFRESH: std::time::Duration = std::time::Duration::from_millis(250);

#[cfg(any(target_os = "linux", windows))]
fn run() -> Result<(), String> {
    use std::time::Instant;

    use app::{App, Key, Service};
    use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

    // Langue du système d'abord : elle sert même si le fichier de réglages est illisible.
    let system_lang = i18n::system();
    i18n::set(system_lang);
    let path = config::platform_path().ok_or_else(|| t!("error-no-config-folder").to_string())?;
    let (cfg, note) = match config::load(&path) {
        Ok(l) => (l.config, l.note),
        Err(e) => (config::Config::platform_defaults(), Some(t!("notice-settings-error", error = e))),
    };
    i18n::set(i18n::resolve(cfg.language, system_lang));

    cli::auto_update_before_ui(&cfg);

    let mut app = App::new(cfg, path, note);
    app.probe = fonts::probe();
    // Avant d'ouvrir l'interface : la question au terminal (fond clair ou sombre) passe par le clavier.
    app.terminal = theme::Terminal::detect();
    app.system_lang = system_lang;
    i18n::set(app.lang());
    app.about = about();
    app.windows_mode = cfg!(windows);
    let service = system::PlatformService::default();
    if app.notice.is_none() {
        match service.state() {
            app::ServiceState::Stopped => app.notify(notify::Level::Warning, t!("notice-startup-service-stopped")),
            app::ServiceState::NotInstalled => app.notify(notify::Level::Warning, t!("notice-startup-not-installed")),
            _ => {}
        }
    }
    let journal = system::Journal::follow();
    let mut pads = pads::Pads::open(&app.config);
    let mut last_refresh: Option<Instant> = None;
    let mut last_service = Instant::now();
    let mut last_draw: Option<Instant> = None;
    let mut changed = true;

    // En cas de plantage, le terminal doit retrouver son état : ce crochet est appelé par celui
    // de ratatui (installé juste après), une fois l'écran rendu.
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        leave_modes();
        previous_hook(info);
    }));
    let mut terminal = ratatui::init();
    enter_modes();
    let mut capture_signal: Option<Instant> = None;
    // Souris : capturée seulement si le réglage le veut (sinon le terminal garde sa sélection).
    let mut mouse_on = false;
    let mut hits = widgets::Hits::default();
    let mut last_click: Option<(Instant, u16, u16)> = None;
    let result = (|| -> Result<(), String> {
        while !app.quit {
            // Langue du moment (le réglage peut changer d'une touche à l'autre) : messages compris.
            i18n::set(app.lang());
            if app.service_check.is_some() && last_service.elapsed() >= CHECK_REFRESH {
                app.on_service_state(service.state(), Instant::now());
                last_service = Instant::now();
                changed = true;
            }
            if last_refresh.is_none_or(|t| t.elapsed() >= REFRESH) {
                app.on_service_state(service.state(), Instant::now());
                last_service = Instant::now();
                app.hyprland = system::summary();
                app.controllers = system::controller_rows(&app.config);
                if app.tab == app::Tab::Apps {
                    app.windows = system::open_windows();
                }
                app.check_settings_file();
                last_refresh = Some(Instant::now());
                changed = true;
            }
            // Pendant le choix d'un bouton, le service ignore les raccourcis (signal récrit chaque seconde).
            if app.capturing() {
                if capture_signal.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1)) {
                    let first = capture_signal.is_none();
                    if let Err(e) = platform::capture::set(true) {
                        // Une fois par choix : sans le signal, un appui peut aussi déclencher un raccourci.
                        if first {
                            app.capture_failed(&e);
                        }
                    }
                    capture_signal = Some(Instant::now());
                }
            } else if capture_signal.take().is_some() {
                // Échec sans conséquence : le signal expire seul en 3 s.
                let _ = platform::capture::set(false);
            }
            if app.poll_console() {
                changed = true;
            }
            for line in journal.drain() {
                app.push_journal(line);
                changed = true;
            }
            for (target, device) in pads.poll() {
                app.on_press(target, &device);
                changed = true;
            }
            if app.autosave_tick(Instant::now(), &service) {
                last_refresh = None;
                changed = true;
            }
            if app.config.mouse != mouse_on {
                mouse_on = app.config.mouse;
                let _ = if mouse_on {
                    ratatui::crossterm::execute!(std::io::stdout(), ratatui::crossterm::event::EnableMouseCapture)
                } else {
                    ratatui::crossterm::execute!(std::io::stdout(), ratatui::crossterm::event::DisableMouseCapture)
                };
            }
            if changed || last_draw.is_none_or(|t| t.elapsed() >= IDLE_REDRAW) {
                terminal.draw(|f| ui::draw(f, &app)).map_err(|e| e.to_string())?;
                hits = widgets::take_hits();
                last_draw = Some(Instant::now());
                changed = false;
            }

            if event::poll(KEY_POLL).map_err(|e| e.to_string())? {
                changed = true;
                let ev = event::read().map_err(|e| e.to_string())?;
                if let Event::Paste(text) = &ev {
                    app.on_paste(text);
                }
                let was_apps = app.tab == app::Tab::Apps;
                // Clic, molette ou touche : un effet, traité ensuite au même endroit.
                let effect = match ev {
                    Event::Mouse(m) => {
                        use ratatui::crossterm::event::{MouseButton, MouseEventKind};
                        match m.kind {
                            MouseEventKind::Down(MouseButton::Left) => {
                                let now = Instant::now();
                                let double = last_click
                                    .is_some_and(|(at, x, y)| x == m.column && y == m.row && now.duration_since(at) <= DOUBLE_CLICK);
                                // Un double clic ne compte qu'une fois (un triple clic n'en fait pas deux).
                                last_click = if double { None } else { Some((now, m.column, m.row)) };
                                hits.find(m.column, m.row).map(|click| app.on_click(click, double))
                            }
                            MouseEventKind::ScrollUp => Some(app.on_wheel(true, hits.wheel_at(m.column, m.row))),
                            MouseEventKind::ScrollDown => Some(app.on_wheel(false, hits.wheel_at(m.column, m.row))),
                            _ => None,
                        }
                    }
                    Event::Key(k) if k.kind == KeyEventKind::Press => {
                        let key = match k.code {
                            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => Some(Key::Interrupt),
                            KeyCode::Char(c) => Some(Key::Char(c)),
                            KeyCode::Up => Some(Key::Up),
                            KeyCode::Down => Some(Key::Down),
                            KeyCode::Left => Some(Key::Left),
                            KeyCode::Right => Some(Key::Right),
                            KeyCode::Enter => Some(Key::Enter),
                            KeyCode::Esc => Some(Key::Esc),
                            KeyCode::Tab => Some(Key::Tab),
                            KeyCode::BackTab => Some(Key::BackTab),
                            KeyCode::Delete => Some(Key::Delete),
                            KeyCode::Backspace => Some(Key::Backspace),
                            KeyCode::Home => Some(Key::Home),
                            KeyCode::End => Some(Key::End),
                            KeyCode::PageUp => Some(Key::PageUp),
                            KeyCode::PageDown => Some(Key::PageDown),
                            _ => None,
                        };
                        key.map(|k| app.on_key(k))
                    }
                    _ => None,
                };
                let Some(effect) = effect else { continue };
                if app.tab == app::Tab::Apps && !was_apps {
                    app.windows = system::open_windows();
                }
                // Commande qui a besoin du vrai terminal (installer une mise à jour) : cds se
                // met en pause, la commande s'exécute dans le terminal, puis cds revient.
                if effect == app::Effect::RunInTerminal {
                    if let Some(cmd) = app.pending_terminal.take() {
                        leave_modes();
                        ratatui::restore();
                        cli::run_in_terminal(cmd);
                        terminal = ratatui::init();
                        enter_modes();
                        mouse_on = false;
                        terminal.clear().map_err(|e| e.to_string())?;
                    }
                    last_refresh = None;
                    continue;
                }
                app.perform(effect, &service);
                if effect != app::Effect::None {
                    last_refresh = None;
                }
            }
        }
        Ok(())
    })();
    app.console.shutdown();
    leave_modes();
    ratatui::restore();
    if capture_signal.is_some() {
        let _ = platform::capture::set(false);
    }
    result
}

/// Informations de l'entrée About (lues une fois, sans réseau).
#[cfg(any(target_os = "linux", windows))]
fn about() -> app::About {
    use platform::update;
    let mut installed = update::installed().map(|(version, _)| version).unwrap_or_default();
    if let (false, Ok(dir)) = (installed.is_empty(), update::source_dir()) {
        installed = format!("{installed} · from {}", dir.display());
    }
    #[cfg(windows)]
    let (system, guide) = {
        let exe = std::env::current_exe().unwrap_or_default();
        let guide = exe.parent().map(|d| d.join("docs").join("USER_GUIDE.md")).unwrap_or_default();
        (platform::windows_version(), guide.display().to_string())
    };
    #[cfg(not(windows))]
    let (system, guide) = {
        let os = std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|t| t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|v| v.trim_matches('"').to_string())))
            .unwrap_or_else(|| "Linux".into());
        let packaged = "/usr/share/doc/controller-desktop-switcher/USER_GUIDE.md";
        let guide = if std::path::Path::new(packaged).exists() { packaged.to_string() } else { t!("about-guide-in-repo").into() };
        (os, guide)
    };
    app::About { system, installed, guide }
}

#[cfg(any(target_os = "linux", windows))]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Autocomplétion : appelée à chaque Tab par le shell, avant toute analyse.
    if args.get(1).map(String::as_str) == Some("__complete") {
        cli::set_language();
        print!("{}", complete::run(&args[2..]));
        return;
    }
    cli::set_language();
    let code = match cli::parse().command {
        None | Some(cli::Cmd::Ui) => run().map(|()| 0),
        Some(cmd) => cli::run(cmd),
    };
    match code {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("{} {e}", t!("cli-error-prefix"));
            std::process::exit(1);
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn main() {
    eprintln!("cds: this system is not supported (Linux with Hyprland, or Windows).");
    std::process::exit(1);
}

/// Titre de la fenêtre (barre des tâches, alt-tab ; l'action « ouvrir cds » reconnaît la
/// fenêtre ainsi) et collage « entre crochets » : un texte collé arrive d'un bloc dans le
/// champ de saisie, au lieu d'être tapé touche par touche. Linux : l'ancien titre est mis de
/// côté (pile de titres xterm, CSI 22 t) et rendu en sortant.
fn enter_modes() {
    if cfg!(not(windows)) {
        use std::io::Write;
        let _ = write!(std::io::stdout(), "\x1b[22;0t");
    }
    let _ = ratatui::crossterm::execute!(
        std::io::stdout(),
        ratatui::crossterm::terminal::SetTitle(wm::cds_window::TITLE),
        ratatui::crossterm::event::EnableBracketedPaste
    );
}

/// Rend au terminal les modes activés par cds (collage, souris). Sans danger si déjà fait.
fn leave_modes() {
    let _ = ratatui::crossterm::execute!(
        std::io::stdout(),
        ratatui::crossterm::event::DisableBracketedPaste,
        ratatui::crossterm::event::DisableMouseCapture
    );
    // Ancien titre rendu (Linux, voir plus haut) : la fenêtre ne passe plus pour celle de cds.
    if cfg!(not(windows)) {
        use std::io::Write;
        let mut out = std::io::stdout();
        let _ = write!(out, "\x1b[23;0t");
        let _ = out.flush();
    }
}
