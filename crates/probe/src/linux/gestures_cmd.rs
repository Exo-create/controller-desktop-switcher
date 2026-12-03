//! `cds-probe gestures` : mode test des gestes, sans aucune action.

use config::{GestureSpec, Target};
use gestures::EngineConfig;
use input::linux::{monotonic_ms, wait_readable, DeviceInfo};

use super::monitor::{is_unplugged, open_checked, wait_reconnect};
use super::session::{default_specs, describe, label, parse_options, Options, Session};

pub fn run(d: &DeviceInfo, args: &[String]) -> Result<(), String> {
    let Options { mut specs, emergency: emergency_arg, window_ms: window } = parse_options(args)?;
    let keys = &d.sysfs.keys;
    let abs = &d.sysfs.abs;

    let user_specs = !specs.is_empty();
    if !user_specs {
        specs = default_specs();
    }
    let (available, missing): (Vec<GestureSpec>, Vec<GestureSpec>) =
        specs.into_iter().partition(|s| s.targets().iter().all(|t| t.available(keys, abs)));

    let emergency = emergency_arg.or_else(|| {
        let (a, b) = (Target::Key(input::codes::BTN_SELECT), Target::Key(input::codes::BTN_START));
        (a.available(keys, abs) && b.available(keys, abs)).then_some((a, b))
    });
    if let Some((a, b)) = emergency {
        if !a.available(keys, abs) || !b.available(keys, abs) {
            return Err("the emergency combo uses a button this controller does not report.".into());
        }
    }

    let mut cfg = EngineConfig::default();
    if let Some(w) = window {
        cfg.double_click_window_ms = w;
    }
    cfg.validate().map_err(|e| e.to_string())?;

    println!("TEST MODE — {} ({})", d.display_name(), d.path.display());
    println!("Nothing is executed: recognised gestures are only displayed.");
    println!("Double-click delay: {} ms. Cooldown after an action: {} ms.\n", cfg.double_click_window_ms, cfg.cooldown_ms);
    println!("Reminder: the game also receives every button used here.\n");

    if available.is_empty() {
        return Err(
            "no usable shortcut: the controller reports none of the requested buttons. Run \"cds-probe identify\" to see its buttons."
                .into(),
        );
    }
    println!("Shortcuts under test:");
    for s in &available {
        println!("  - {}", describe(*s));
        for t in s.targets() {
            println!("      {}: {}", label(t), t.game_exposure());
        }
    }
    for s in &missing {
        let note = if user_specs { "IGNORED" } else { "not tested" };
        println!("  - {note}: {} (the controller does not report this button)", describe(*s));
    }
    match emergency {
        Some((a, b)) => {
            println!("\nEmergency: hold {} + {} for {} s to turn shortcuts off / on.", label(a), label(b), cfg.emergency_hold_ms / 1000)
        }
        None => println!("\nEmergency: none (View/Select and Menu/Start not reported). Use --emergency A+B."),
    }

    let t0 = monotonic_ms();
    let mut session = Session::new(cfg, available, emergency, &d.abs_info, t0);
    let issues = session.issues(emergency);
    if !issues.is_empty() {
        println!("\nWatch out:");
        for i in issues {
            println!("  - {i}");
        }
    }
    println!("\nYour turn: make your gestures. Ctrl+C to quit.\n");

    let mut info = d.clone();
    let mut dev = open_checked(&info)?;
    loop {
        let timeout = match session.next_deadline() {
            Some(deadline) => deadline.saturating_sub(monotonic_ms()).min(i32::MAX as u64) as i32,
            None => -1,
        };
        let ready = wait_readable(&[dev.fd()], timeout).map_err(|e| e.to_string())?;
        if ready[0] {
            match dev.read_events() {
                Ok(events) => {
                    for line in session.handle(&events, monotonic_ms()) {
                        println!("{line}");
                    }
                }
                Err(e) if is_unplugged(&e) => {
                    for line in session.disconnect(monotonic_ms()) {
                        println!("{line}");
                    }
                    println!("[!] Controller disconnected: gestures in progress cancelled. Waiting for it to come back...");
                    let identity = info.identity();
                    (info, dev) = wait_reconnect(&identity);
                    println!("[ok] Controller reconnected: {}", info.path.display());
                }
                Err(e) => return Err(format!("cannot read: {e}")),
            }
        }
        for line in session.tick(monotonic_ms()) {
            println!("{line}");
        }
    }
}
