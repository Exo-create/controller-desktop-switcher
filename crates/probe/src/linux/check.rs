//! `cds-probe passive-check` : vérifie que la lecture est partagée et non exclusive.
//!
//! Deux lecteurs indépendants ouvrent la même manette. Si les deux reçoivent
//! exactement les mêmes événements, aucun d'eux ne prive l'autre : c'est la
//! même situation que le jeu et le service lisant la manette en parallèle.

use input::codes::{EV_ABS, EV_KEY};
use input::linux::{monotonic_ms, wait_readable, DeviceInfo, PassiveDevice, RawEvent};

use super::monitor::{is_unplugged, open_checked};
use super::procfs;

type Ev = (u16, u16, i32);

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    NoEvents,
    Identical { count: usize, presses: usize },
    Different { first: usize, second: usize },
}

pub fn compare_streams(a: &[Ev], b: &[Ev]) -> Verdict {
    if a.is_empty() && b.is_empty() {
        return Verdict::NoEvents;
    }
    if a == b {
        let presses = a.iter().filter(|(t, _, v)| *t == EV_KEY && *v == 1).count();
        Verdict::Identical { count: a.len(), presses }
    } else {
        Verdict::Different { first: a.len(), second: b.len() }
    }
}

fn keep(events: Vec<RawEvent>, into: &mut Vec<Ev>) {
    into.extend(events.into_iter().filter(|e| e.type_ == EV_KEY || e.type_ == EV_ABS).map(|e| (e.type_, e.code, e.value)));
}

fn read_into(dev: &mut PassiveDevice, into: &mut Vec<Ev>) -> Result<(), String> {
    match dev.read_events() {
        Ok(evs) => {
            keep(evs, into);
            Ok(())
        }
        Err(e) if is_unplugged(&e) => Err("manette débranchée pendant la vérification.".into()),
        Err(e) => Err(format!("lecture impossible : {e}")),
    }
}

pub fn verdict_text(v: &Verdict) -> String {
    match v {
        Verdict::NoEvents => "AUCUN ÉVÉNEMENT reçu.\n\
            - Si tu n'as pas touché la manette : relance et appuie sur des boutons pendant le test.\n\
            - Si tu as appuyé : un autre programme capture peut-être la manette en exclusivité\n\
              (certains outils de remappage le font). Regarde la liste des programmes ci-dessous."
            .into(),
        Verdict::Identical { count, presses } => format!(
            "RÉUSSI : les deux lecteurs indépendants ont reçu les mêmes {count} événements ({presses} appuis).\n\
             La lecture est partagée : aucun lecteur ne prive l'autre des événements."
        ),
        Verdict::Different { first, second } => format!(
            "ÉCHEC : les deux lecteurs n'ont pas reçu les mêmes événements ({first} contre {second}).\n\
             Relance le test ; si l'écart persiste, envoie-moi le rapport (cds-probe report)."
        ),
    }
}

pub fn run(d: &DeviceInfo, seconds: u64) -> Result<(), String> {
    let seconds = seconds.clamp(3, 120);
    let mut a = open_checked(d)?;
    let mut b = open_checked(d)?;
    println!("Vérification de la lecture passive : {} ({})", d.display_name(), d.path.display());
    println!("  Lecteur 1 : lecture seule vérifiée par le noyau (fcntl) : oui");
    println!("  Lecteur 2 : lecture seule vérifiée par le noyau (fcntl) : oui");
    println!("  Capture exclusive : jamais utilisée (vérifié par un test automatique du code)\n");
    println!("Pendant {seconds} secondes, appuie sur plusieurs boutons (A, B, R3, L3, gâchettes)…");

    let (mut sa, mut sb) = (Vec::new(), Vec::new());
    let end = monotonic_ms() + seconds * 1000;
    loop {
        let now = monotonic_ms();
        if now >= end {
            break;
        }
        let ready = wait_readable(&[a.fd(), b.fd()], (end - now) as i32).map_err(|e| e.to_string())?;
        if ready[0] {
            read_into(&mut a, &mut sa)?;
        }
        if ready[1] {
            read_into(&mut b, &mut sb)?;
        }
    }
    // Vider ce qui est arrivé juste à la fin, pour comparer des flux complets.
    std::thread::sleep(std::time::Duration::from_millis(100));
    read_into(&mut a, &mut sa)?;
    read_into(&mut b, &mut sb)?;

    println!("\n{}", verdict_text(&compare_streams(&sa, &sb)));

    let holders = procfs::holders(&d.path);
    println!();
    if holders.is_empty() {
        println!("Autres programmes qui lisent cette manette : aucun visible.");
    } else {
        println!("Autres programmes qui ont aussi ouvert cette manette (ton jeu, Steam…) :");
        for h in holders {
            println!("  - {} (pid {})", h.command, h.pid);
        }
    }
    println!("\nPour le vérifier avec un outil indépendant : lance « evtest {} » dans un autre terminal pendant le test.", d.path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts() {
        assert_eq!(compare_streams(&[], &[]), Verdict::NoEvents);
        let s = [(EV_KEY, 0x13e, 1), (EV_KEY, 0x13e, 0), (EV_ABS, 5, 200)];
        assert_eq!(compare_streams(&s, &s), Verdict::Identical { count: 3, presses: 1 });
        assert_eq!(compare_streams(&s, &s[..2]), Verdict::Different { first: 3, second: 2 });
    }

    #[test]
    fn only_keys_and_axes_are_compared() {
        let mut v = Vec::new();
        keep(
            vec![
                RawEvent { sec: 0, usec: 0, type_: 0, code: 0, value: 0 },
                RawEvent { sec: 0, usec: 0, type_: EV_KEY, code: 0x130, value: 1 },
                RawEvent { sec: 0, usec: 0, type_: 4, code: 4, value: 589825 },
            ],
            &mut v,
        );
        assert_eq!(v, vec![(EV_KEY, 0x130, 1)]);
    }

    #[test]
    fn texts_are_french() {
        assert!(verdict_text(&Verdict::NoEvents).contains("AUCUN"));
        assert!(verdict_text(&Verdict::Identical { count: 4, presses: 2 }).starts_with("RÉUSSI"));
        assert!(verdict_text(&Verdict::Different { first: 1, second: 2 }).starts_with("ÉCHEC"));
    }
}
