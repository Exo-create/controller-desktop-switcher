//! Point d'entrée Linux : analyse des arguments et sous-commandes.

#[path = "linux/check.rs"]
mod check;
#[path = "linux/describe.rs"]
mod describe;
#[path = "linux/gestures_cmd.rs"]
mod gestures_cmd;
#[path = "linux/identify.rs"]
mod identify;
#[path = "linux/monitor.rs"]
mod monitor;
#[path = "linux/procfs.rs"]
mod procfs;
#[path = "linux/report.rs"]
mod report;
#[path = "linux/session.rs"]
mod session;

use input::linux::{enumerate, inspect, resolve_device_arg, DeviceInfo};

const USAGE: &str = "\
cds-probe — diagnostic des manettes (lecture seule, aucune action exécutée)

UTILISATION
  cds-probe list [--tout]            Liste les manettes (--tout : tous les périphériques d'entrée)
  cds-probe info <manette>           Détails : nom, fabricant, VID/PID, pilote, connexion, boutons
  cds-probe monitor <manette>        Affiche les événements en direct (Ctrl+C pour quitter)
  cds-probe passive-check <manette> [--secondes N]
                                     Vérifie que la lecture est partagée et non exclusive
  cds-probe identify <manette> [--sortie fichier.toml]
                                     Assistant : appuie sur chaque bouton pour l'identifier
  cds-probe gestures <manette> [options]
                                     Mode test : reconnaît les gestes sans rien exécuter
  cds-probe report [--sortie fichier.txt]
                                     Rapport complet à me transmettre

<manette> : numéro (5), nom de nœud (event5) ou chemin (/dev/input/event5).

OPTIONS DE gestures
  --double CODE          double clic (ex. BTN_THUMBR, ABS_Z, 0x13e)
  --simple CODE          simple clic
  --combo MOD+CODE       MOD maintenu puis CODE (ex. BTN_SELECT+BTN_THUMBR)
  --urgence A+B          combinaison d'urgence (défaut : BTN_SELECT+BTN_START si présents)
  --delai MS             délai de double clic, 150 à 600 (défaut 300)
Sans --double/--simple/--combo, des raccourcis de test par défaut sont utilisés.
";

pub fn run(args: Vec<String>) -> i32 {
    let Some(cmd) = args.first().map(String::as_str) else {
        print!("{USAGE}");
        return 2;
    };
    let rest = &args[1..];
    let result = match cmd {
        "list" => {
            describe::print_list(&enumerate(), rest.iter().any(|a| a == "--tout"));
            Ok(())
        }
        "info" => device(rest).map(|d| describe::print_info(&d)),
        "monitor" => device(rest).and_then(|d| monitor::run(&d)),
        "passive-check" => device(rest).and_then(|d| {
            let secs = flag_value(rest, "--secondes").and_then(|v| v.parse().ok()).unwrap_or(15);
            check::run(&d, secs)
        }),
        "identify" => device(rest).and_then(|d| identify::run(&d, flag_value(rest, "--sortie"))),
        "gestures" => device(rest).and_then(|d| gestures_cmd::run(&d, rest)),
        "report" => report::run(flag_value(rest, "--sortie")),
        "-h" | "--help" | "help" | "aide" => {
            print!("{USAGE}");
            return 0;
        }
        other => Err(format!("commande inconnue « {other} ».\n\n{USAGE}")),
    };
    match result {
        Ok(()) => 0,
        Err(msg) => {
            eprintln!("Erreur : {msg}");
            1
        }
    }
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(String::as_str)
}

/// Premier argument qui n'est ni une option ni la valeur d'une option.
fn device(args: &[String]) -> Result<DeviceInfo, String> {
    let mut skip_next = false;
    let arg = args.iter().find(|a| {
        if skip_next {
            skip_next = false;
            return false;
        }
        if a.starts_with("--") {
            skip_next = a != &"--tout";
            return false;
        }
        true
    });
    let Some(arg) = arg else {
        return Err("indique la manette (voir « cds-probe list »).".into());
    };
    let path = resolve_device_arg(arg);
    if !path.exists() {
        return Err(format!("{} n'existe pas. Lance « cds-probe list » pour voir les manettes.", path.display()));
    }
    Ok(inspect(&path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn flag_values() {
        let a = s(&["5", "--secondes", "20"]);
        assert_eq!(flag_value(&a, "--secondes"), Some("20"));
        assert_eq!(flag_value(&a, "--sortie"), None);
    }

    #[test]
    fn device_argument_skips_option_values() {
        let a = s(&["--double", "BTN_THUMBR", "/dev/input/event_absent"]);
        let err = device(&a).unwrap_err();
        assert!(err.contains("event_absent"), "{err}");
        assert!(device(&s(&["--delai", "300"])).is_err());
    }

    #[test]
    fn unknown_command_is_an_error() {
        assert_eq!(run(s(&["nimporte"])), 1);
        assert_eq!(run(s(&["aide"])), 0);
        assert_eq!(run(vec![]), 2);
    }
}
