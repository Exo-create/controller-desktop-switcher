//! Configuration de Controller Desktop Switcher.
//!
//! Le fichier est en TOML, avec des clés en français. Toute erreur est
//! signalée en français avec le numéro du raccourci concerné ; une
//! configuration invalide n'est jamais appliquée.

use std::fmt;
use std::path::{Path, PathBuf};

use gestures::evdev::{axis_button, key_button};
use gestures::{Binding, BindingId, ButtonId, EngineConfig, Gesture};
use input::codes::{abs_name, key_name, parse_abs_code, parse_key_code};
use serde::Deserialize;

/// Configuration créée au premier lancement.
pub const DEFAULT_TOML: &str = r#"# Controller Desktop Switcher — configuration
#
# mode = "test"  : les gestes sont reconnus et écrits dans le journal, RIEN n'est exécuté.
# mode = "actif" : les actions sont exécutées.
# Après une modification : systemctl --user restart cds-daemon (ou relance cds-daemon).
mode = "test"

[gestes]
delai_double_clic_ms = 300     # 150 à 600
duree_max_appui_ms = 250       # au-delà, c'est un maintien, jamais un clic
repos_ms = 800                 # pause minimale entre deux actions
anti_rebond_ms = 8
actions_max_par_minute = 20    # protection contre les boucles

[urgence]
# Maintenir ces deux boutons active ou désactive tous les raccourcis.
boutons = ["BTN_SELECT", "BTN_START"]   # View + Menu
maintien_ms = 3000

[bureaux]
# "ecran" : bureau suivant / précédent sans quitter l'écran courant.
# "tous"  : parcourt les bureaux ouverts de tous les écrans.
parcours = "ecran"

[manettes]
ignorer_virtuelles = true      # manettes créées par Steam Input & co : ignorées
# Limiter à certaines manettes (VID:PID, voir « cds-probe list »). Vide = toutes.
uniquement = []

# Raccourcis. geste = "simple_clic", "double_clic" ou "combinaison" (avec « maintenu »).
# action = "bureau_suivant", "bureau_precedent", "bureau_retour" ou "bureau" (avec « numero »).
# Codes des boutons : « cds-probe identify ». Tous ces boutons sont AUSSI reçus par le jeu.

[[raccourcis]]
geste = "double_clic"
bouton = "BTN_THUMBR"          # R3
action = "bureau_suivant"

[[raccourcis]]
geste = "double_clic"
bouton = "BTN_THUMBL"          # L3
action = "bureau_precedent"

[[raccourcis]]
geste = "simple_clic"
bouton = "KEY_RECORD"          # Share (Xbox Series ; absent sur la Mamba)
action = "bureau_retour"

# Exemples désactivés :
# [[raccourcis]]
# geste = "combinaison"
# maintenu = "BTN_SELECT"      # View maintenu…
# bouton = "BTN_THUMBR"        # …puis R3
# action = "bureau"
# numero = 1
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

fn err<T>(msg: impl Into<String>) -> Result<T, ConfigError> {
    Err(ConfigError(msg.into()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Reconnaître et journaliser, sans rien exécuter.
    Test,
    /// Exécuter les actions.
    Actif,
}

/// Comment « bureau suivant / précédent » parcourt les bureaux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cycle {
    /// Bureaux ouverts de l'écran courant (Hyprland `m+1`).
    #[default]
    Ecran,
    /// Bureaux ouverts de tous les écrans (Hyprland `e+1`).
    Tous,
}

impl Cycle {
    pub fn describe(self) -> &'static str {
        match self {
            Cycle::Ecran => "écran courant seulement",
            Cycle::Tous => "tous les écrans",
        }
    }
}

/// Action sur les bureaux virtuels (étape 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    BureauSuivant,
    BureauPrecedent,
    /// Retour au bureau précédemment affiché.
    BureauRetour,
    Bureau(u32),
}

impl Action {
    pub fn describe(&self) -> String {
        match self {
            Action::BureauSuivant => "bureau suivant".into(),
            Action::BureauPrecedent => "bureau précédent".into(),
            Action::BureauRetour => "retour au bureau précédent".into(),
            Action::Bureau(n) => format!("bureau {n}"),
        }
    }
}

/// Bouton (EV_KEY) ou gâchette (EV_ABS, utilisée avec un seuil).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Key(u16),
    Axis(u16),
}

impl Target {
    /// `BTN_THUMBR`, `KEY_RECORD`, `0x13e`, `ABS_Z`…
    pub fn parse(s: &str) -> Option<Target> {
        let t = s.trim();
        if t.to_ascii_uppercase().starts_with("ABS_") {
            return parse_abs_code(t).map(Target::Axis);
        }
        parse_key_code(t).map(Target::Key)
    }

    pub fn button_id(self) -> ButtonId {
        match self {
            Target::Key(c) => key_button(c),
            Target::Axis(c) => axis_button(c),
        }
    }

    pub fn name(self) -> String {
        match self {
            Target::Key(c) => key_name(c),
            Target::Axis(c) => abs_name(c),
        }
    }

    /// Ce que le jeu reçoit : la pression arrive toujours au jeu (lecture passive),
    /// mais certains boutons sont rarement utilisés en jeu.
    pub fn game_exposure(self) -> &'static str {
        match self {
            Target::Key(167) | Target::Key(0x13c) => {
                "rarement utilisé par les jeux (Steam ou la Game Bar peuvent l'utiliser)"
            }
            Target::Key(c) if (0x2c0..=0x2e7).contains(&c) => {
                "bouton supplémentaire : souvent ignoré par les jeux, à vérifier dans le tien"
            }
            _ => "utilisé par la plupart des jeux : le jeu recevra AUSSI cette pression",
        }
    }

    /// Le périphérique annonce-t-il ce code ?
    pub fn available(self, keys: &[u16], abs: &[u16]) -> bool {
        match self {
            Target::Key(c) => keys.contains(&c),
            Target::Axis(c) => abs.contains(&c),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureSpec {
    Simple(Target),
    Double(Target),
    Combo { maintenu: Target, bouton: Target },
}

impl GestureSpec {
    pub fn targets(self) -> Vec<Target> {
        match self {
            GestureSpec::Simple(t) | GestureSpec::Double(t) => vec![t],
            GestureSpec::Combo { maintenu, bouton } => vec![maintenu, bouton],
        }
    }

    pub fn gesture(self) -> Gesture {
        match self {
            GestureSpec::Simple(t) => Gesture::SingleClick(t.button_id()),
            GestureSpec::Double(t) => Gesture::DoubleClick(t.button_id()),
            GestureSpec::Combo { maintenu, bouton } => {
                Gesture::HoldCombo { modifier: maintenu.button_id(), button: bouton.button_id() }
            }
        }
    }

    pub fn describe(self) -> String {
        match self {
            GestureSpec::Simple(t) => format!("simple clic {}", t.name()),
            GestureSpec::Double(t) => format!("double clic {}", t.name()),
            GestureSpec::Combo { maintenu, bouton } => format!("{} maintenu + {}", maintenu.name(), bouton.name()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub gesture: GestureSpec,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub mode: Mode,
    pub engine: EngineConfig,
    pub emergency: (Target, Target),
    pub cycle: Cycle,
    pub ignore_virtual: bool,
    /// Manettes autorisées (VID, PID). Vide = toutes.
    pub only: Vec<(u16, u16)>,
    pub shortcuts: Vec<Shortcut>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawGestes {
    delai_double_clic_ms: Option<u64>,
    duree_max_appui_ms: Option<u64>,
    repos_ms: Option<u64>,
    anti_rebond_ms: Option<u64>,
    actions_max_par_minute: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawUrgence {
    boutons: Option<Vec<String>>,
    maintien_ms: Option<u64>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawBureaux {
    parcours: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawManettes {
    ignorer_virtuelles: Option<bool>,
    #[serde(default)]
    uniquement: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawShortcut {
    geste: String,
    bouton: String,
    maintenu: Option<String>,
    action: String,
    numero: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    mode: Option<String>,
    #[serde(default)]
    gestes: RawGestes,
    #[serde(default)]
    urgence: RawUrgence,
    #[serde(default)]
    bureaux: RawBureaux,
    #[serde(default)]
    manettes: RawManettes,
    #[serde(default)]
    raccourcis: Vec<RawShortcut>,
}

fn parse_target(s: &str, ctx: &str) -> Result<Target, ConfigError> {
    Target::parse(s).ok_or_else(|| {
        ConfigError(format!("{ctx} : bouton inconnu « {s} ». Utilise un code donné par « cds-probe identify » (ex. BTN_THUMBR, ABS_Z)."))
    })
}

fn parse_vid_pid(s: &str) -> Option<(u16, u16)> {
    let (v, p) = s.trim().split_once(':')?;
    Some((u16::from_str_radix(v, 16).ok()?, u16::from_str_radix(p, 16).ok()?))
}

impl Config {
    pub fn from_toml(text: &str) -> Result<Config, ConfigError> {
        let raw: RawConfig = toml::from_str(text).map_err(|e| ConfigError(format!("fichier de configuration illisible : {e}")))?;

        let mode = match raw.mode.as_deref().unwrap_or("test") {
            "test" => Mode::Test,
            "actif" => Mode::Actif,
            other => return err(format!("mode « {other} » inconnu : choisis \"test\" ou \"actif\".")),
        };

        let d = EngineConfig::default();
        let g = raw.gestes;
        let mut engine = EngineConfig {
            double_click_window_ms: g.delai_double_clic_ms.unwrap_or(d.double_click_window_ms),
            max_press_ms: g.duree_max_appui_ms.unwrap_or(d.max_press_ms),
            cooldown_ms: g.repos_ms.unwrap_or(d.cooldown_ms),
            debounce_ms: g.anti_rebond_ms.unwrap_or(d.debounce_ms),
            emergency_hold_ms: d.emergency_hold_ms,
            max_actions_per_minute: g.actions_max_par_minute.unwrap_or(d.max_actions_per_minute),
        };
        if let Some(hold) = raw.urgence.maintien_ms {
            engine.emergency_hold_ms = hold;
        }
        engine.validate().map_err(|e| ConfigError(format!("[gestes] / [urgence] : {e}")))?;

        let urgence = raw.urgence.boutons.unwrap_or_else(|| vec!["BTN_SELECT".into(), "BTN_START".into()]);
        let emergency = match urgence.as_slice() {
            [a, b] => (parse_target(a, "[urgence]")?, parse_target(b, "[urgence]")?),
            _ => return err("[urgence] : « boutons » doit contenir exactement deux boutons."),
        };
        if emergency.0 == emergency.1 {
            return err("[urgence] : les deux boutons doivent être différents.");
        }

        let cycle = match raw.bureaux.parcours.as_deref() {
            None | Some("ecran") => Cycle::Ecran,
            Some("tous") => Cycle::Tous,
            Some(other) => return err(format!("[bureaux] : parcours « {other} » inconnu : choisis \"ecran\" ou \"tous\".")),
        };

        let mut only = Vec::new();
        for s in &raw.manettes.uniquement {
            only.push(parse_vid_pid(s).ok_or_else(|| ConfigError(format!("[manettes] : « {s} » n'est pas un VID:PID (ex. 045e:0b12)."))
            )?);
        }

        let mut shortcuts = Vec::new();
        for (i, r) in raw.raccourcis.iter().enumerate() {
            let ctx = format!("raccourci n°{}", i + 1);
            let bouton = parse_target(&r.bouton, &ctx)?;
            let gesture = match r.geste.as_str() {
                "simple_clic" => GestureSpec::Simple(bouton),
                "double_clic" => GestureSpec::Double(bouton),
                "combinaison" => {
                    let Some(m) = &r.maintenu else {
                        return err(format!("{ctx} : une combinaison demande « maintenu = \"…\" »."));
                    };
                    let maintenu = parse_target(m, &ctx)?;
                    if maintenu == bouton {
                        return err(format!("{ctx} : « maintenu » et « bouton » doivent être différents."));
                    }
                    GestureSpec::Combo { maintenu, bouton }
                }
                other => {
                    return err(format!("{ctx} : geste « {other} » inconnu (simple_clic, double_clic ou combinaison)."))
                }
            };
            if r.maintenu.is_some() && !matches!(gesture, GestureSpec::Combo { .. }) {
                return err(format!("{ctx} : « maintenu » ne sert qu'avec geste = \"combinaison\"."));
            }
            let action = match (r.action.as_str(), r.numero) {
                ("bureau_suivant", None) => Action::BureauSuivant,
                ("bureau_precedent", None) => Action::BureauPrecedent,
                ("bureau_retour", None) => Action::BureauRetour,
                ("bureau", Some(n)) if (1..=99).contains(&n) => Action::Bureau(n),
                ("bureau", Some(n)) => return err(format!("{ctx} : numéro de bureau {n} hors limites (1 à 99).")),
                ("bureau", None) => return err(format!("{ctx} : l'action « bureau » demande « numero = N »."))
                ,
                (a @ ("bureau_suivant" | "bureau_precedent" | "bureau_retour"), Some(_)) => {
                    return err(format!("{ctx} : « numero » ne sert pas avec l'action « {a} »."))
                }
                (other, _) => return err(format!(
                    "{ctx} : action « {other} » inconnue (bureau_suivant, bureau_precedent, bureau_retour, bureau)."
                )),
            };
            shortcuts.push(Shortcut { gesture, action });
        }

        Ok(Config {
            mode,
            engine,
            emergency,
            cycle,
            ignore_virtual: raw.manettes.ignorer_virtuelles.unwrap_or(true),
            only,
            shortcuts,
        })
    }

    /// Raccourcis pour le moteur ; l'identifiant est l'indice dans `shortcuts`.
    pub fn bindings(&self) -> Vec<Binding> {
        self.shortcuts
            .iter()
            .enumerate()
            .map(|(i, s)| Binding { id: BindingId(i as u32), gesture: s.gesture.gesture() })
            .collect()
    }

    pub fn emergency_ids(&self) -> (ButtonId, ButtonId) {
        (self.emergency.0.button_id(), self.emergency.1.button_id())
    }

    /// Gâchettes analogiques utilisées par un raccourci ou par l'urgence.
    pub fn trigger_axes(&self) -> Vec<u16> {
        let mut axes: Vec<u16> = self
            .shortcuts
            .iter()
            .flat_map(|s| s.gesture.targets())
            .chain([self.emergency.0, self.emergency.1])
            .filter_map(|t| match t {
                Target::Axis(c) => Some(c),
                Target::Key(_) => None,
            })
            .collect();
        axes.sort_unstable();
        axes.dedup();
        axes
    }

    pub fn allows_device(&self, vendor: u16, product: u16, is_virtual: bool) -> bool {
        if is_virtual && self.ignore_virtual {
            return false;
        }
        self.only.is_empty() || self.only.contains(&(vendor, product))
    }
}

/// `$XDG_CONFIG_HOME/controller-desktop-switcher/config.toml`, sinon `~/.config/…`.
pub fn default_path(xdg_config_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    let base = match xdg_config_home.filter(|p| p.is_absolute()) {
        Some(p) => p.to_path_buf(),
        None => home?.join(".config"),
    };
    Some(base.join("controller-desktop-switcher").join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_is_valid_and_safe() {
        let c = Config::from_toml(DEFAULT_TOML).unwrap();
        assert_eq!(c.mode, Mode::Test, "le mode par défaut ne doit rien exécuter");
        assert_eq!(c.engine, EngineConfig::default());
        assert_eq!(c.emergency, (Target::Key(0x13a), Target::Key(0x13b)));
        assert!(c.ignore_virtual);
        assert_eq!(c.cycle, Cycle::Ecran, "par défaut : rester sur l'écran courant");
        assert_eq!(
            c.shortcuts,
            vec![
                Shortcut { gesture: GestureSpec::Double(Target::Key(0x13e)), action: Action::BureauSuivant },
                Shortcut { gesture: GestureSpec::Double(Target::Key(0x13d)), action: Action::BureauPrecedent },
                Shortcut { gesture: GestureSpec::Simple(Target::Key(167)), action: Action::BureauRetour },
            ]
        );
        let issues = gestures::find_issues(&c.bindings(), Some(c.emergency_ids()));
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn empty_file_gives_test_mode_and_no_shortcut() {
        let c = Config::from_toml("").unwrap();
        assert_eq!(c.mode, Mode::Test);
        assert!(c.shortcuts.is_empty());
    }

    #[test]
    fn combo_number_and_trigger() {
        let c = Config::from_toml(
            r#"
            mode = "actif"
            [[raccourcis]]
            geste = "combinaison"
            maintenu = "BTN_SELECT"
            bouton = "BTN_THUMBR"
            action = "bureau"
            numero = 3
            [[raccourcis]]
            geste = "double_clic"
            bouton = "ABS_RZ"
            action = "bureau_retour"
            "#,
        )
        .unwrap();
        assert_eq!(c.mode, Mode::Actif);
        assert_eq!(c.shortcuts[0].gesture, GestureSpec::Combo { maintenu: Target::Key(0x13a), bouton: Target::Key(0x13e) });
        assert_eq!(c.shortcuts[0].action, Action::Bureau(3));
        assert_eq!(c.trigger_axes(), vec![5]);
        assert_eq!(c.bindings()[1].id, BindingId(1));
    }

    fn error_of(text: &str) -> String {
        Config::from_toml(text).unwrap_err().to_string()
    }

    #[test]
    fn unknown_button_is_rejected_with_index() {
        let e = error_of("[[raccourcis]]\ngeste = \"double_clic\"\nbouton = \"BTN_THUMBR\"\naction = \"bureau_suivant\"\n[[raccourcis]]\ngeste = \"double_clic\"\nbouton = \"R3\"\naction = \"bureau_suivant\"\n");
        assert!(e.contains("raccourci n°2") && e.contains("« R3 »"), "{e}");
    }

    #[test]
    fn invalid_values_are_rejected_in_french() {
        assert!(error_of("mode = \"turbo\"").contains("mode « turbo »"));
        assert!(error_of("[gestes]\ndelai_double_clic_ms = 2000").contains("hors limites"));
        assert!(error_of("[urgence]\nboutons = [\"BTN_SELECT\"]").contains("exactement deux"));
        assert!(error_of("[urgence]\nboutons = [\"BTN_SELECT\", \"BTN_SELECT\"]").contains("différents"));
        assert!(error_of("[manettes]\nuniquement = [\"xbox\"]").contains("VID:PID"));
        assert!(error_of("[[raccourcis]]\ngeste = \"triple\"\nbouton = \"BTN_A\"\naction = \"bureau_suivant\"").contains("geste « triple »"));
        assert!(error_of("[[raccourcis]]\ngeste = \"combinaison\"\nbouton = \"BTN_A\"\naction = \"bureau_suivant\"").contains("maintenu"));
        assert!(error_of("[[raccourcis]]\ngeste = \"double_clic\"\nbouton = \"BTN_A\"\naction = \"bureau\"").contains("numero"));
        assert!(error_of("[[raccourcis]]\ngeste = \"double_clic\"\nbouton = \"BTN_A\"\naction = \"bureau\"\nnumero = 0").contains("hors limites"));
        assert!(error_of("[[raccourcis]]\ngeste = \"double_clic\"\nbouton = \"BTN_A\"\naction = \"voler\"").contains("action « voler »"));
        assert!(error_of("faute = 1").contains("illisible"));
        assert!(error_of("[gestes]\ndelai = 300").contains("illisible"));
    }

    #[test]
    fn device_filtering() {
        let mut c = Config::from_toml("").unwrap();
        assert!(c.allows_device(0x045e, 0x0b12, false));
        assert!(!c.allows_device(0x045e, 0x0b12, true), "manette virtuelle ignorée");
        c.only = vec![(0x045e, 0x0b12)];
        assert!(!c.allows_device(0x045e, 0x028e, false));
        let c = Config::from_toml("[manettes]\nuniquement = [\"045e:028e\"]\nignorer_virtuelles = false").unwrap();
        assert_eq!(c.only, vec![(0x045e, 0x028e)]);
        assert!(c.allows_device(0x045e, 0x028e, true));
    }

    #[test]
    fn cycle_setting() {
        assert_eq!(Config::from_toml("").unwrap().cycle, Cycle::Ecran);
        assert_eq!(Config::from_toml("[bureaux]\nparcours = \"tous\"").unwrap().cycle, Cycle::Tous);
        assert!(error_of("[bureaux]\nparcours = \"partout\"").contains("parcours « partout »"));
    }

    #[test]
    fn game_exposure_messages() {
        assert!(Target::Key(0x13e).game_exposure().contains("AUSSI"));
        assert!(Target::Key(167).game_exposure().contains("rarement"));
        assert!(Target::Key(0x2c4).game_exposure().contains("supplémentaire"));
    }

    #[test]
    fn config_path() {
        assert_eq!(
            default_path(None, Some(Path::new("/home/a"))),
            Some(PathBuf::from("/home/a/.config/controller-desktop-switcher/config.toml"))
        );
        assert_eq!(
            default_path(Some(Path::new("/x")), Some(Path::new("/home/a"))),
            Some(PathBuf::from("/x/controller-desktop-switcher/config.toml"))
        );
        assert_eq!(
            default_path(Some(Path::new("relatif")), Some(Path::new("/home/a"))),
            Some(PathBuf::from("/home/a/.config/controller-desktop-switcher/config.toml"))
        );
        assert_eq!(default_path(None, None), None);
    }
}
