//! cds-daemon : service Controller Desktop Switcher.

#[cfg(target_os = "linux")]
mod check;
#[cfg(target_os = "linux")]
mod devices;
mod queue;
#[cfg(target_os = "linux")]
mod service;

use std::path::{Path, PathBuf};

use config::{Action, Config, DEFAULT_TOML};

const USAGE: &str = "\
cds-daemon — changer de bureau avec la manette (Hyprland)

UTILISATION
  cds-daemon                         Lance le service (mode test par défaut : rien n'est exécuté)
  cds-daemon check                   Vérifie configuration, Hyprland et manettes, sans rien exécuter
  cds-daemon action <action> [N]     Exécute UNE action maintenant, pour tester Hyprland
                                     actions : bureau_suivant, bureau_precedent, bureau_retour, bureau N
  cds-daemon init-config [--force]   Crée le fichier de configuration par défaut

OPTION
  --config FICHIER                   Autre fichier de configuration
";

fn config_path(args: &[String]) -> Result<PathBuf, String> {
    if let Some(i) = args.iter().position(|a| a == "--config") {
        return args.get(i + 1).map(PathBuf::from).ok_or_else(|| "chemin manquant après --config".into());
    }
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    config::default_path(var("XDG_CONFIG_HOME").as_deref(), var("HOME").as_deref())
        .ok_or_else(|| "impossible de trouver le dossier de configuration (HOME absent).".into())
}

/// Lit la configuration ; la crée (en mode test) si elle n'existe pas.
fn load_or_create(path: &Path) -> Result<Config, String> {
    if !path.exists() {
        write_default(path, false)?;
        println!("Configuration créée : {} (mode test).", path.display());
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("lecture de {} impossible : {e}", path.display()))?;
    Config::from_toml(&text).map_err(|e| format!("{} : {e}\nLa configuration n'est pas appliquée.", path.display()))
}

fn write_default(path: &Path, force: bool) -> Result<(), String> {
    if path.exists() {
        if !force {
            return Err(format!("{} existe déjà. Utilise --force pour le remplacer (une copie .bak sera gardée).", path.display()));
        }
        let backup = path.with_extension("toml.bak");
        std::fs::copy(path, &backup).map_err(|e| format!("copie de sauvegarde impossible : {e}"))?;
        println!("Ancienne configuration sauvegardée : {}", backup.display());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("création de {} impossible : {e}", dir.display()))?;
    }
    std::fs::write(path, DEFAULT_TOML).map_err(|e| format!("écriture de {} impossible : {e}", path.display()))
}

pub fn parse_action(args: &[String]) -> Result<Action, String> {
    match args {
        [a] if a == "bureau_suivant" => Ok(Action::BureauSuivant),
        [a] if a == "bureau_precedent" => Ok(Action::BureauPrecedent),
        [a] if a == "bureau_retour" => Ok(Action::BureauRetour),
        [a, n] if a == "bureau" => match n.parse::<u32>() {
            Ok(n) if (1..=99).contains(&n) => Ok(Action::Bureau(n)),
            _ => Err(format!("numéro de bureau invalide « {n} » (1 à 99)")),
        },
        _ => Err("action attendue : bureau_suivant, bureau_precedent, bureau_retour ou « bureau N ».".into()),
    }
}

#[cfg(target_os = "linux")]
fn run_action(action: Action, cfg: &Config) -> Result<(), String> {
    let env = wm::SessionEnv::from_process();
    let client = wm::HyprlandClient::discover(&env).map_err(|e| e.to_string())?.with_cycle(cfg.cycle);
    let before = client.active_workspace().map_err(|e| e.to_string())?;
    println!("Bureau actif avant : {}", before.id);
    let syntax = client.execute(&action).map_err(|e| e.to_string())?;
    let after = client.active_workspace().map_err(|e| e.to_string())?;
    println!("Action « {} » : OK (syntaxe {})", action.describe(), syntax.name());
    println!("Bureau actif après : {}", after.id);
    if before.id == after.id {
        println!("Remarque : le bureau n'a pas changé (par exemple « bureau suivant » avec un seul bureau occupé).");
    }
    Ok(())
}

fn real_main(args: Vec<String>) -> Result<(), String> {
    let positional: Vec<String> = {
        let mut out = Vec::new();
        let mut skip = false;
        for a in &args {
            if skip {
                skip = false;
            } else if a == "--config" {
                skip = true;
            } else if a != "--force" {
                out.push(a.clone());
            }
        }
        out
    };
    let path = config_path(&args)?;
    match positional.first().map(String::as_str) {
        Some("-h" | "--help" | "aide" | "help") => {
            print!("{USAGE}");
            Ok(())
        }
        Some("init-config") => {
            write_default(&path, args.iter().any(|a| a == "--force"))?;
            println!("Configuration écrite : {} (mode test).", path.display());
            Ok(())
        }
        #[cfg(target_os = "linux")]
        Some("check") => {
            let cfg = load_or_create(&path)?;
            print!("{}", check::report(&cfg, &path));
            Ok(())
        }
        #[cfg(target_os = "linux")]
        Some("action") => {
            let action = parse_action(&positional[1..])?;
            run_action(action, &load_or_create(&path)?)
        }
        #[cfg(target_os = "linux")]
        None => {
            let cfg = load_or_create(&path)?;
            service::run(cfg, &path)
        }
        #[cfg(not(target_os = "linux"))]
        Some("check" | "action") | None => Err("la version Windows est prévue après la version Linux.".into()),
        Some(other) => Err(format!("commande inconnue « {other} ».\n\n{USAGE}")),
    }
}

fn main() {
    if let Err(e) = real_main(std::env::args().skip(1).collect()) {
        eprintln!("Erreur : {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn actions_from_cli() {
        assert_eq!(parse_action(&s(&["bureau_suivant"])), Ok(Action::BureauSuivant));
        assert_eq!(parse_action(&s(&["bureau", "4"])), Ok(Action::Bureau(4)));
        assert!(parse_action(&s(&["bureau", "0"])).is_err());
        assert!(parse_action(&s(&["bureau"])).is_err());
        assert!(parse_action(&s(&["voler"])).is_err());
    }

    #[test]
    fn default_config_created_once_and_backed_up_on_force() {
        let dir = std::env::temp_dir().join(format!("cds-daemon-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("sub/config.toml");
        let cfg = load_or_create(&path).unwrap();
        assert_eq!(cfg.mode, config::Mode::Test);
        assert!(write_default(&path, false).unwrap_err().contains("existe déjà"));
        std::fs::write(&path, "mode = \"actif\"").unwrap();
        write_default(&path, true).unwrap();
        assert_eq!(std::fs::read_to_string(path.with_extension("toml.bak")).unwrap(), "mode = \"actif\"");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DEFAULT_TOML);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_config_is_refused_with_path() {
        let dir = std::env::temp_dir().join(format!("cds-daemon-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "mode = \"turbo\"").unwrap();
        let err = load_or_create(&path).unwrap_err();
        assert!(err.contains("turbo") && err.contains("n'est pas appliquée"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_option_overrides_path() {
        assert_eq!(config_path(&s(&["check", "--config", "/tmp/x.toml"])).unwrap(), PathBuf::from("/tmp/x.toml"));
        assert!(config_path(&s(&["--config"])).is_err());
    }
}
