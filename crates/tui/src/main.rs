//! cds : interface en terminal de Controller Desktop Switcher.

mod app;
mod fonts;
mod notify;
mod theme;
#[cfg(target_os = "linux")]
mod pads;
#[cfg(windows)]
mod pads_win;
#[cfg(target_os = "linux")]
mod system;
#[cfg(windows)]
mod system_win;
mod ui;

#[cfg(windows)]
use {pads_win as pads, system_win as system};

#[cfg(any(target_os = "linux", windows))]
fn run() -> Result<(), String> {
    use std::time::{Duration, Instant};

    use app::{App, Key, Service};
    use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

    let path = config::platform_path().ok_or("cannot find the configuration folder (HOME or APPDATA is not set)")?;
    let (cfg, note) = match config::load(&path) {
        Ok(l) => (l.config, l.note),
        Err(e) => (config::Config::platform_defaults(), Some(format!("Your configuration file has an error, showing defaults: {e}"))),
    };

    let mut app = App::new(cfg, path, note);
    app.probe = fonts::probe();
    app.windows_mode = cfg!(windows);
    let service = system::PlatformService::default();
    let journal = system::Journal::follow();
    let mut pads = pads::Pads::new();
    let mut last_refresh: Option<Instant> = None;
    let mut last_service = Instant::now();

    let mut terminal = ratatui::init();
    let result = (|| -> Result<(), String> {
        while !app.quit {
            // Pendant une vérification (enregistrer, démarrer…), l'état du service est relu toutes les 250 ms.
            let every = if app.service_check.is_some() { Duration::from_millis(250) } else { Duration::from_secs(2) };
            if app.service_check.is_some() && last_service.elapsed() >= every {
                app.on_service_state(service.state(), Instant::now());
                last_service = Instant::now();
            }
            if last_refresh.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) {
                app.on_service_state(service.state(), Instant::now());
                last_service = Instant::now();
                app.hyprland = system::summary();
                app.controllers = system::controller_rows(&app.config);
                if app.tab == app::Tab::Apps {
                    app.windows = system::open_windows();
                }
                last_refresh = Some(Instant::now());
            }
            for line in journal.drain() {
                app.push_journal(line);
            }
            for (target, device) in pads.poll() {
                app.on_press(target, &device);
            }
            terminal.draw(|f| ui::draw(f, &app)).map_err(|e| e.to_string())?;

            if event::poll(Duration::from_millis(50)).map_err(|e| e.to_string())? {
                if let Event::Key(k) = event::read().map_err(|e| e.to_string())? {
                    if k.kind != KeyEventKind::Press {
                        continue;
                    }
                    if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                        break;
                    }
                    let key = match k.code {
                        KeyCode::Char(c) => Key::Char(c),
                        KeyCode::Up => Key::Up,
                        KeyCode::Down => Key::Down,
                        KeyCode::Left => Key::Left,
                        KeyCode::Right => Key::Right,
                        KeyCode::Enter => Key::Enter,
                        KeyCode::Esc => Key::Esc,
                        KeyCode::Tab => Key::Tab,
                        KeyCode::BackTab => Key::BackTab,
                        KeyCode::Delete => Key::Delete,
                        KeyCode::Backspace => Key::Backspace,
                        _ => continue,
                    };
                    let was_apps = app.tab == app::Tab::Apps;
                    let effect = app.on_key(key);
                    if app.tab == app::Tab::Apps && !was_apps {
                        app.windows = system::open_windows();
                    }
                    app.perform(effect, &service);
                    if effect != app::Effect::None {
                        last_refresh = None;
                    }
                }
            }
        }
        Ok(())
    })();
    ratatui::restore();
    result
}

#[cfg(any(target_os = "linux", windows))]
fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn main() {
    eprintln!("cds: this system is not supported (Linux with Hyprland, or Windows).");
    std::process::exit(1);
}
