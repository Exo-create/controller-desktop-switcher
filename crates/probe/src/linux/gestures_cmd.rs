//! `cds-probe gestures` : mode test des gestes, sans aucune action.

use gestures::EngineConfig;
use input::linux::{monotonic_ms, wait_readable, DeviceInfo};

use super::monitor::{is_unplugged, open_checked, wait_reconnect};
use super::session::{default_specs, parse_options, target_available, Options, Session, SpecKind, Target};

pub fn run(d: &DeviceInfo, args: &[String]) -> Result<(), String> {
    let Options { mut specs, emergency: emergency_arg, window_ms: window } = parse_options(args)?;
    let keys = &d.sysfs.keys;
    let abs = &d.sysfs.abs;

    let user_specs = !specs.is_empty();
    if !user_specs {
        specs = default_specs();
    }
    let (available, missing): (Vec<SpecKind>, Vec<SpecKind>) =
        specs.into_iter().partition(|s| s.targets().iter().all(|t| target_available(*t, keys, abs)));

    let emergency = emergency_arg.or_else(|| {
        let (a, b) = (Target::Key(input::codes::BTN_SELECT), Target::Key(input::codes::BTN_START));
        (target_available(a, keys, abs) && target_available(b, keys, abs)).then_some((a, b))
    });
    if let Some((a, b)) = emergency {
        if !target_available(a, keys, abs) || !target_available(b, keys, abs) {
            return Err("la combinaison d'urgence utilise un code que cette manette n'annonce pas.".into());
        }
    }

    let mut cfg = EngineConfig::default();
    if let Some(w) = window {
        cfg.double_click_window_ms = w;
    }
    cfg.validate().map_err(|e| e.to_string())?;

    println!("MODE TEST — {} ({})", d.display_name(), d.path.display());
    println!("Aucune action n'est exécutée : les gestes reconnus sont seulement affichés.");
    println!("Délai de double clic : {} ms. Repos après une action : {} ms.\n", cfg.double_click_window_ms, cfg.cooldown_ms);
    println!("Rappel : chaque bouton utilisé ici est aussi reçu par le jeu.\n");

    if available.is_empty() {
        return Err("aucun raccourci utilisable : la manette n'annonce aucun des codes demandés. Lance « cds-probe identify » pour connaître ses codes.".into());
    }
    println!("Raccourcis testés :");
    for s in &available {
        println!("  - {}", s.describe());
        for t in s.targets() {
            println!("      {} : {}", t.label(), t.game_exposure());
        }
    }
    for s in &missing {
        let note = if user_specs { "IGNORÉ" } else { "non testé" };
        println!("  - {note} : {} (la manette n'annonce pas ce code)", s.describe());
    }
    match emergency {
        Some((a, b)) => println!("\nUrgence : maintenir {} + {} pendant {} s active ou désactive les raccourcis.", a.label(), b.label(), cfg.emergency_hold_ms / 1000),
        None => println!("\nUrgence : aucune (View/Select et Menu/Start non annoncés). Utilise --urgence A+B."),
    }

    let t0 = monotonic_ms();
    let mut session = Session::new(cfg, available, emergency, &d.abs_info, t0);
    let issues = session.issues(emergency);
    if !issues.is_empty() {
        println!("\nPoints d'attention :");
        for i in issues {
            println!("  - {i}");
        }
    }
    println!("\nÀ toi : fais tes gestes. Ctrl+C pour quitter.\n");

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
                    println!("[!] Manette déconnectée : gestes en cours annulés. En attente de reconnexion…");
                    let identity = info.identity();
                    (info, dev) = wait_reconnect(&identity);
                    println!("[ok] Manette reconnectée : {}", info.path.display());
                }
                Err(e) => return Err(format!("lecture impossible : {e}")),
            }
        }
        for line in session.tick(monotonic_ms()) {
            println!("{line}");
        }
    }
}
