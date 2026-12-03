//! `cds-probe identify` : assistant d'identification des boutons.
//!
//! Pour chaque bouton demandé, on attend le premier événement significatif :
//! un appui (EV_KEY), une gâchette enfoncée à plus de 60 % de sa course, ou
//! une croix directionnelle (axe HAT). Entrée = bouton absent.

use std::collections::HashMap;
use std::io::{self, BufRead, Write};

use input::codes::{abs_name, key_name, EV_ABS, EV_KEY};
use input::linux::{wait_readable, AbsInfo, DeviceInfo, PassiveDevice, RawEvent};

use super::describe::key_label;
use super::monitor::{is_unplugged, open_checked};

/// Ce qu'a produit un bouton physique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Detected {
    Key(u16),
    /// Axe et sens (+1 ou -1) du mouvement.
    Axis(u16, i8),
}

impl Detected {
    pub fn code_text(self) -> String {
        match self {
            Detected::Key(c) => key_name(c),
            Detected::Axis(c, d) => format!("{}{}", abs_name(c), if d > 0 { "+" } else { "-" }),
        }
    }
    pub fn label(self) -> String {
        match self {
            Detected::Key(c) => key_label(c),
            Detected::Axis(c, d) => format!("{} sens {}", abs_name(c), if d > 0 { "+" } else { "-" }),
        }
    }
}

pub const PROMPTS: &[&str] = &[
    "A (bouton du bas)",
    "B (bouton de droite)",
    "X (bouton de gauche)",
    "Y (bouton du haut)",
    "LB (bouton de tranche gauche)",
    "RB (bouton de tranche droit)",
    "LT (gâchette gauche, enfonce-la à fond)",
    "RT (gâchette droite, enfonce-la à fond)",
    "View / Select (petit bouton à gauche)",
    "Menu / Start (petit bouton à droite)",
    "Xbox / Guide (bouton central)",
    "Share (sous le bouton central, s'il existe)",
    "L3 (enfonce le joystick gauche)",
    "R3 (enfonce le joystick droit)",
    "Croix : haut",
    "Croix : bas",
    "Croix : gauche",
    "Croix : droite",
];

const MAX_EXTRA: usize = 10;

fn is_hat(code: u16) -> bool {
    (0x10..=0x17).contains(&code)
}

/// Détecteur : connaît la position de repos de chaque axe.
pub struct Detector {
    rest: HashMap<u16, i32>,
    ranges: HashMap<u16, (i32, i32)>,
}

impl Detector {
    pub fn new(ranges: &[AbsInfo]) -> Self {
        Self {
            rest: ranges.iter().map(|r| (r.code, r.value)).collect(),
            ranges: ranges.iter().map(|r| (r.code, (r.min, r.max))).collect(),
        }
    }

    fn deviation(&self, code: u16, value: i32) -> Option<(f64, i8)> {
        let &(min, max) = self.ranges.get(&code)?;
        if max <= min {
            return None;
        }
        let rest = *self.rest.get(&code).unwrap_or(&min);
        let delta = f64::from(value) - f64::from(rest);
        Some((delta.abs() / (f64::from(max) - f64::from(min)), if delta >= 0.0 { 1 } else { -1 }))
    }

    /// Premier événement significatif. Un joystick poussé au bord (50 % de la course
    /// depuis le centre) ne suffit pas : seul un axe qui part d'une extrémité (gâchette) passe 60 %.
    pub fn detect(&self, e: &RawEvent) -> Option<Detected> {
        match e.type_ {
            EV_KEY if e.value == 1 => Some(Detected::Key(e.code)),
            EV_ABS if is_hat(e.code) && e.value != 0 => Some(Detected::Axis(e.code, if e.value > 0 { 1 } else { -1 })),
            EV_ABS if !is_hat(e.code) => {
                let (dev, dir) = self.deviation(e.code, e.value)?;
                (dev >= 0.6).then_some(Detected::Axis(e.code, dir))
            }
            _ => None,
        }
    }

    /// Le bouton détecté est-il revenu au repos ?
    pub fn released(&self, d: Detected, e: &RawEvent) -> bool {
        match d {
            Detected::Key(c) => e.type_ == EV_KEY && e.code == c && e.value == 0,
            Detected::Axis(c, _) if is_hat(c) => e.type_ == EV_ABS && e.code == c && e.value == 0,
            Detected::Axis(c, _) => {
                e.type_ == EV_ABS && e.code == c && self.deviation(c, e.value).is_some_and(|(dev, _)| dev < 0.4)
            }
        }
    }
}

/// Résultat de l'assistant.
#[derive(Debug, Default)]
pub struct Mapping {
    pub entries: Vec<(String, Option<Detected>)>,
}

impl Mapping {
    /// Nom du bouton déjà associé à ce code, s'il y en a un.
    pub fn already_used(&self, d: Detected) -> Option<&str> {
        self.entries.iter().find(|(_, v)| *v == Some(d)).map(|(k, _)| k.as_str())
    }

    pub fn to_toml(&self, info: &DeviceInfo) -> String {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let mut out = String::from("# Généré par « cds-probe identify ». Aucune supposition : seuls les boutons pressés figurent ici.\n");
        out.push_str("[manette]\n");
        out.push_str(&format!("nom = \"{}\"\n", esc(&info.display_name())));
        out.push_str(&format!("vid_pid = \"{:04x}:{:04x}\"\n", info.sysfs.vendor, info.sysfs.product));
        out.push_str(&format!("pilote = \"{}\"\n", esc(info.sysfs.driver.as_deref().unwrap_or("inconnu"))));
        out.push_str("\n[boutons]\n");
        for (name, d) in &self.entries {
            match d {
                Some(d) => out.push_str(&format!("\"{}\" = \"{}\"\n", esc(name), d.code_text())),
                None => out.push_str(&format!("# \"{}\" : absent ou ignoré\n", esc(name))),
            }
        }
        out
    }

    /// Codes annoncés par le pilote mais jamais pressés pendant l'assistant.
    pub fn unclaimed_keys(&self, announced: &[u16]) -> Vec<u16> {
        announced
            .iter()
            .copied()
            .filter(|&k| !self.entries.iter().any(|(_, d)| *d == Some(Detected::Key(k))))
            .collect()
    }
}

enum Step {
    /// Bouton détecté ; `true` s'il a déjà été relâché dans la même lecture.
    Got(Detected, bool),
    Skip,
    Quit,
}

fn wait_input(dev: &mut PassiveDevice, det: &Detector) -> Result<Step, String> {
    let stdin_fd = 0;
    loop {
        let ready = wait_readable(&[dev.fd(), stdin_fd], -1).map_err(|e| e.to_string())?;
        if ready[1] {
            let mut line = String::new();
            io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
            return Ok(if line.trim().eq_ignore_ascii_case("q") { Step::Quit } else { Step::Skip });
        }
        if ready[0] {
            let events = dev.read_events().map_err(|e| {
                if is_unplugged(&e) {
                    "manette débranchée pendant l'identification.".to_string()
                } else {
                    format!("lecture impossible : {e}")
                }
            })?;
            if let Some(i) = events.iter().position(|e| det.detect(e).is_some()) {
                let found = det.detect(&events[i]).expect("position vérifiée");
                let released = events[i + 1..].iter().any(|e| det.released(found, e));
                return Ok(Step::Got(found, released));
            }
        }
    }
}

fn wait_release(dev: &mut PassiveDevice, det: &Detector, d: Detected) -> Result<(), String> {
    let deadline = input::linux::monotonic_ms() + 5_000;
    loop {
        let now = input::linux::monotonic_ms();
        if now >= deadline {
            return Ok(());
        }
        let ready = wait_readable(&[dev.fd()], (deadline - now) as i32).map_err(|e| e.to_string())?;
        if ready[0] {
            let events = dev.read_events().map_err(|e| e.to_string())?;
            if events.iter().any(|e| det.released(d, e)) {
                std::thread::sleep(std::time::Duration::from_millis(150));
                let _ = dev.read_events();
                return Ok(());
            }
        }
    }
}

fn record(mapping: &mut Mapping, name: String, d: Detected) {
    if let Some(other) = mapping.already_used(d) {
        println!("   [!] Même code que « {other} » : la manette ne distingue pas ces deux boutons.");
        println!("       (Fréquent pour les palettes réattribuées dans la manette elle-même.)");
    }
    println!("   -> {}", d.label());
    mapping.entries.push((name, Some(d)));
}

pub fn run(d: &DeviceInfo, output: Option<&str>) -> Result<(), String> {
    let mut dev = open_checked(d)?;
    let ranges: Vec<AbsInfo> = d.sysfs.abs.iter().filter_map(|&c| dev.abs_info(c).ok()).collect();
    let det = Detector::new(&ranges);
    let mut mapping = Mapping::default();

    println!("Assistant d'identification — {} ({})", d.display_name(), d.path.display());
    println!("Lecture seule : rien n'est envoyé à la manette.");
    println!("Pour chaque bouton : appuie dessus puis relâche. Entrée = bouton absent, q puis Entrée = terminer.");
    println!("Ne touche pas aux joysticks (sauf pour L3/R3, en les enfonçant).");
    println!("Si un bouton ne produit rien, c'est qu'il n'envoie aucun événement au système dans ce mode :");
    println!("appuie alors sur Entrée, ne le remplace pas par un autre bouton.\n");

    let mut quit = false;
    for prompt in PROMPTS {
        print!("{prompt} ? ");
        io::stdout().flush().ok();
        match wait_input(&mut dev, &det)? {
            Step::Got(found, released) => {
                println!();
                record(&mut mapping, (*prompt).to_string(), found);
                if !released {
                    wait_release(&mut dev, &det, found)?;
                }
            }
            Step::Skip => mapping.entries.push(((*prompt).to_string(), None)),
            Step::Quit => {
                quit = true;
                break;
            }
        }
    }

    if !quit {
        println!("\nBoutons supplémentaires (palettes arrière, boutons M1/M2, Turbo…).");
        println!("Appuie sur chacun, ou Entrée quand il n'y en a plus.");
        for i in 1..=MAX_EXTRA {
            print!("Supplémentaire {i} ? ");
            io::stdout().flush().ok();
            match wait_input(&mut dev, &det)? {
                Step::Got(found, released) => {
                    println!();
                    record(&mut mapping, format!("Supplémentaire {i}"), found);
                    if !released {
                        wait_release(&mut dev, &det, found)?;
                    }
                }
                Step::Skip | Step::Quit => break,
            }
        }
    }

    println!("\nRésumé :");
    for (name, found) in &mapping.entries {
        match found {
            Some(f) => println!("  {:<46} {}", name, f.code_text()),
            None => println!("  {:<46} (absent)", name),
        }
    }
    let unclaimed = mapping.unclaimed_keys(&d.sysfs.keys);
    if !unclaimed.is_empty() {
        let names: Vec<String> = unclaimed.iter().map(|&k| key_name(k)).collect();
        println!("\nCodes annoncés par le pilote mais jamais reçus : {}", names.join(", "));
        println!("Ils ne correspondent pas forcément à un bouton physique : beaucoup de pilotes annoncent plus de codes que la manette n'en a.");
    }

    let toml = mapping.to_toml(d);
    match output {
        Some(path) => {
            std::fs::write(path, &toml).map_err(|e| format!("écriture de {path} impossible : {e}"))?;
            println!("\nCorrespondance enregistrée dans {path}.");
        }
        None => println!("\n{toml}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(type_: u16, code: u16, value: i32) -> RawEvent {
        RawEvent { sec: 0, usec: 0, type_, code, value }
    }
    fn range(code: u16, value: i32, min: i32, max: i32) -> AbsInfo {
        AbsInfo { code, value, min, max, fuzz: 0, flat: 0, resolution: 0 }
    }

    fn detector() -> Detector {
        Detector::new(&[
            range(0, 0, -32768, 32767),  // joystick gauche, au centre
            range(5, 0, 0, 1023),        // gâchette RT au repos
            range(0x10, 0, -1, 1),       // croix
        ])
    }

    #[test]
    fn keys_detected_on_press_only() {
        let d = detector();
        assert_eq!(d.detect(&ev(EV_KEY, 0x13e, 1)), Some(Detected::Key(0x13e)));
        assert_eq!(d.detect(&ev(EV_KEY, 0x13e, 0)), None);
        assert_eq!(d.detect(&ev(EV_KEY, 0x13e, 2)), None);
    }

    #[test]
    fn stick_pushed_to_edge_is_not_a_button() {
        let d = detector();
        assert_eq!(d.detect(&ev(EV_ABS, 0, 32767)), None);
        assert_eq!(d.detect(&ev(EV_ABS, 0, -32768)), None);
    }

    #[test]
    fn trigger_detected_past_sixty_percent_and_released_under_forty() {
        let d = detector();
        assert_eq!(d.detect(&ev(EV_ABS, 5, 500)), None);
        assert_eq!(d.detect(&ev(EV_ABS, 5, 700)), Some(Detected::Axis(5, 1)));
        let found = Detected::Axis(5, 1);
        assert!(!d.released(found, &ev(EV_ABS, 5, 500)));
        assert!(d.released(found, &ev(EV_ABS, 5, 300)));
    }

    #[test]
    fn dpad_hat_detected_with_direction() {
        let d = detector();
        assert_eq!(d.detect(&ev(EV_ABS, 0x10, -1)), Some(Detected::Axis(0x10, -1)));
        assert_eq!(d.detect(&ev(EV_ABS, 0x10, 0)), None);
        assert!(d.released(Detected::Axis(0x10, -1), &ev(EV_ABS, 0x10, 0)));
    }

    #[test]
    fn unknown_axis_is_ignored() {
        assert_eq!(detector().detect(&ev(EV_ABS, 0x28, 99)), None);
    }

    #[test]
    fn duplicate_codes_are_reported() {
        let mut m = Mapping::default();
        m.entries.push(("A".into(), Some(Detected::Key(0x130))));
        assert_eq!(m.already_used(Detected::Key(0x130)), Some("A"));
        assert_eq!(m.already_used(Detected::Key(0x131)), None);
    }

    #[test]
    fn unclaimed_keys_listed() {
        let mut m = Mapping::default();
        m.entries.push(("A".into(), Some(Detected::Key(0x130))));
        m.entries.push(("Share".into(), None));
        assert_eq!(m.unclaimed_keys(&[0x130, 0x2c0]), vec![0x2c0]);
    }

    #[test]
    fn code_texts() {
        assert_eq!(Detected::Axis(2, 1).code_text(), "ABS_Z+");
        assert_eq!(Detected::Axis(0x11, -1).code_text(), "ABS_HAT0Y-");
        assert_eq!(Detected::Key(0x2c4).code_text(), "BTN_TRIGGER_HAPPY5");
    }
}
