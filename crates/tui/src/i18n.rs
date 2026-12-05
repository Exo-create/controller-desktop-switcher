//! Traduction de l'interface (Fluent).
//!
//! - Les textes sont dans `locales/en.ftl` et `locales/fr.ftl`, intégrés au programme à la
//!   compilation : rien à installer, rien à lire au démarrage.
//! - L'anglais est la référence : toute clé existe en anglais (un test le vérifie, ainsi que
//!   la présence de chaque clé en français) ; une clé absente d'une langue s'affiche en
//!   anglais, jamais sous forme de clé brute.
//! - Langue « Auto » : celle du système (Linux : règles de gettext ; Windows : langue
//!   d'affichage préférée de l'utilisateur), anglais si elle n'est pas disponible.
//! - La langue est choisie par fil, comme le thème : l'interface change de langue à l'image
//!   suivante, et les tests en parallèle ne se gênent pas.
//! - Un texte sans paramètre est mis en forme une fois par langue puis gardé (`&'static str`) :
//!   la mémoire utilisée est bornée par le nombre de clés, et l'affichage ne refait rien.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};

/// Langues disponibles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Fr,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Fr];

    fn source(self) -> &'static str {
        match self {
            Lang::En => include_str!("../locales/en.ftl"),
            Lang::Fr => include_str!("../locales/fr.ftl"),
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Fr => "fr",
        }
    }

    fn index(self) -> usize {
        match self {
            Lang::En => 0,
            Lang::Fr => 1,
        }
    }
}

// ---- détection ---------------------------------------------------------------------

/// Langue d'une étiquette de langue (« fr_CH.UTF-8 », « fr-FR », « en », « de@euro ») ;
/// `None` si elle n'est pas disponible (ou « C » / « POSIX »).
pub fn lang_of(tag: &str) -> Option<Lang> {
    let base = tag.trim().split(['.', '@']).next().unwrap_or("");
    let language = base.split(['_', '-']).next().unwrap_or("").to_ascii_lowercase();
    match language.as_str() {
        "fr" => Some(Lang::Fr),
        "en" => Some(Lang::En),
        _ => None,
    }
}

/// Première langue disponible dans l'ordre de préférence, anglais sinon.
pub fn pick(preferences: &[String]) -> Lang {
    preferences.iter().find_map(|p| lang_of(p)).unwrap_or(Lang::En)
}

/// Préférences de langue sous Linux, dans l'ordre où gettext les applique :
/// la langue du système est `LC_ALL`, sinon `LC_MESSAGES`, sinon `LANG` ; `LANGUAGE`
/// (liste séparée par « : ») passe avant, sauf si la langue du système est « C » / « POSIX ».
/// Sans aucune de ces variables (service systemd, par exemple) : `/etc/locale.conf`.
#[cfg(any(not(windows), test))]
pub fn linux_preferences(get: &dyn Fn(&str) -> Option<String>, locale_conf: Option<&str>) -> Vec<String> {
    let from_env = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| get(k).filter(|v| !v.is_empty()));
    let locale = from_env.or_else(|| {
        let conf = locale_conf?;
        let value = |key: &str| {
            conf.lines()
                .filter_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))
                .map(|v| v.trim().trim_matches('"').to_string())
                .find(|v| !v.is_empty())
        };
        value("LC_MESSAGES").or_else(|| value("LANG"))
    });
    let mut out = Vec::new();
    let c_locale = locale.as_deref().is_some_and(|l| l == "C" || l == "POSIX" || l.starts_with("C."));
    if !c_locale {
        if let Some(list) = get("LANGUAGE") {
            out.extend(list.split(':').filter(|s| !s.is_empty()).map(String::from));
        }
    }
    out.extend(locale);
    out
}

/// Langue du système, détectée une fois.
pub fn system() -> Lang {
    #[cfg(windows)]
    {
        // Langues d'affichage préférées de l'utilisateur (GetUserPreferredUILanguages).
        let list: Vec<String> = sys_locale::get_locales().collect();
        pick(&list)
    }
    #[cfg(not(windows))]
    {
        let get = |k: &str| std::env::var(k).ok();
        let conf = std::fs::read_to_string("/etc/locale.conf").ok();
        pick(&linux_preferences(&get, conf.as_deref()))
    }
}

/// Réglage → langue utilisée.
pub fn resolve(setting: config::Language, system: Lang) -> Lang {
    match setting {
        config::Language::Auto => system,
        config::Language::English => Lang::En,
        config::Language::French => Lang::Fr,
    }
}

// ---- langue courante -------------------------------------------------------------

thread_local! {
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::En) };
}

pub fn set(lang: Lang) {
    CURRENT.with(|c| c.set(lang));
}

pub fn current() -> Lang {
    CURRENT.with(Cell::get)
}

// ---- textes ----------------------------------------------------------------------

fn bundles() -> &'static [FluentBundle<FluentResource>; 2] {
    static BUNDLES: OnceLock<[FluentBundle<FluentResource>; 2]> = OnceLock::new();
    BUNDLES.get_or_init(|| {
        Lang::ALL.map(|lang| {
            // Erreur de syntaxe : la partie lisible est gardée (les tests interdisent l'erreur).
            let resource = FluentResource::try_new(lang.source().to_string()).unwrap_or_else(|(partial, _)| partial);
            let tag = lang.tag().parse().unwrap_or_default();
            let mut bundle = FluentBundle::new_concurrent(vec![tag]);
            // Pas de caractères d'isolation Unicode autour des valeurs : invisibles, ils
            // décaleraient les colonnes dans un terminal.
            bundle.set_use_isolating(false);
            let _ = bundle.add_resource(resource);
            bundle
        })
    })
}

/// Met en forme un message (ou un attribut) dans une langue ; `None` s'il n'y existe pas.
fn lookup(lang: Lang, id: &str, attribute: Option<&str>, args: Option<&FluentArgs>) -> Option<String> {
    let bundle = &bundles()[lang.index()];
    let message = bundle.get_message(id)?;
    let pattern = match attribute {
        Some(a) => message.get_attribute(a)?.value(),
        None => message.value()?,
    };
    let mut errors = Vec::new();
    let text = bundle.format_pattern(pattern, args, &mut errors).into_owned();
    debug_assert!(errors.is_empty(), "{id}: {errors:?}");
    Some(text)
}

/// Texte dans la langue courante, ou en anglais s'il n'y est pas.
fn resolve_text(id: &str, attribute: Option<&str>, args: Option<&FluentArgs>) -> Option<String> {
    lookup(current(), id, attribute, args).or_else(|| lookup(Lang::En, id, attribute, args))
}

/// Texte sans paramètre (mis en forme une fois par langue, puis gardé).
pub fn text(id: &'static str) -> &'static str {
    static CACHE: OnceLock<Mutex<HashMap<(Lang, &'static str), &'static str>>> = OnceLock::new();
    let lang = current();
    let cache = CACHE.get_or_init(Default::default);
    let mut cache = cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let &mut text = cache.entry((lang, id)).or_insert_with(|| {
        let text = resolve_text(id, None, None).unwrap_or_else(|| {
            // Impossible si les tests passent (chaque clé utilisée existe en anglais).
            debug_assert!(false, "missing translation key {id}");
            String::new()
        });
        Box::leak(text.into_boxed_str())
    });
    text
}

/// Texte avec paramètres (`{ $name }` dans le fichier).
pub fn format(id: &str, args: &[(&str, FluentValue)]) -> String {
    let mut fluent = FluentArgs::new();
    for (k, v) in args {
        fluent.set(*k, v.clone());
    }
    resolve_text(id, None, Some(&fluent)).unwrap_or_else(|| {
        debug_assert!(false, "missing translation key {id}");
        String::new()
    })
}

/// Forme courte d'un libellé de la barre du bas (attribut `.short` du message dont le texte
/// est `label` dans la langue courante) ; `label` lui-même s'il n'en a pas.
pub fn short(label: &'static str) -> &'static str {
    static SHORTS: OnceLock<[HashMap<String, &'static str>; 2]> = OnceLock::new();
    let maps = SHORTS.get_or_init(|| {
        Lang::ALL.map(|lang| {
            let mut map = HashMap::new();
            let bundle = &bundles()[lang.index()];
            for id in message_ids(lang.source()) {
                // Seulement les libellés qui ont une forme courte (jamais de paramètre).
                if bundle.get_message(&id).and_then(|m| m.get_attribute("short")).is_none() {
                    continue;
                }
                if let (Some(full), Some(short)) = (lookup(lang, &id, None, None), lookup(lang, &id, Some("short"), None)) {
                    map.insert(full, &*Box::leak(short.into_boxed_str()));
                }
            }
            map
        })
    });
    maps[current().index()].get(label).copied().unwrap_or(label)
}

/// Nombre décimal écrit comme dans la langue courante : « 3.5 » en anglais, « 3,5 » en français.
pub fn decimal(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    match current() {
        Lang::Fr => text.replace('.', ","),
        Lang::En => text,
    }
}

/// Noms des touches tels qu'écrits dans la langue courante : « Enter » → « Entrée »,
/// « e / Space » → « e / Espace ». Les lettres et les symboles ne changent pas.
pub fn keys(label: &str) -> String {
    label
        .split(' ')
        .map(|word| match word {
            "Enter" => text("key-enter"),
            "Esc" => text("key-esc"),
            "Space" => text("key-space"),
            "Tab" => text("key-tab"),
            "controller" => text("key-controller"),
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Identifiants des messages d'un fichier `.ftl` (lignes `id = …` en début de ligne).
pub fn message_ids(source: &str) -> Vec<String> {
    source
        .lines()
        .filter(|l| l.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
        .filter_map(|l| l.split_once('=').map(|(id, _)| id.trim().to_string()))
        .collect()
}

/// Texte traduit : `t!("key")` (texte gardé, `&'static str`) ou
/// `t!("key", name = valeur, n = 3)` (`String`).
#[macro_export]
macro_rules! t {
    ($id:literal) => {
        $crate::i18n::text($id)
    };
    ($id:literal, $($k:ident = $v:expr),+ $(,)?) => {
        $crate::i18n::format($id, &[$((stringify!($k), ::fluent_bundle::FluentValue::from($v))),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k: &str| pairs.iter().find(|(key, _)| *key == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn language_tags() {
        assert_eq!(lang_of("fr_CH.UTF-8"), Some(Lang::Fr));
        assert_eq!(lang_of("fr-FR"), Some(Lang::Fr));
        assert_eq!(lang_of("en_US.utf8"), Some(Lang::En));
        assert_eq!(lang_of("EN"), Some(Lang::En));
        assert_eq!(lang_of("de_DE@euro"), None, "unsupported");
        assert_eq!(lang_of("C"), None);
        assert_eq!(lang_of(""), None);
    }

    #[test]
    fn linux_detection_follows_gettext() {
        let p = |pairs, conf| pick(&linux_preferences(&env(pairs), conf));
        assert_eq!(p(&[("LANG", "fr_CH.UTF-8")], None), Lang::Fr);
        assert_eq!(p(&[("LANG", "fr_FR.UTF-8"), ("LC_MESSAGES", "en_US.UTF-8")], None), Lang::En, "LC_MESSAGES before LANG");
        assert_eq!(p(&[("LC_ALL", "fr_FR.UTF-8"), ("LC_MESSAGES", "en_US.UTF-8")], None), Lang::Fr, "LC_ALL first");
        assert_eq!(p(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "de:fr:en")], None), Lang::Fr, "LANGUAGE list, first available");
        assert_eq!(p(&[("LANG", "C"), ("LANGUAGE", "fr")], None), Lang::En, "LANGUAGE is ignored with the C locale");
        assert_eq!(p(&[("LANG", "de_DE.UTF-8")], None), Lang::En, "unsupported: English");
        assert_eq!(p(&[], Some("LANG=fr_CH.UTF-8\n")), Lang::Fr, "no variables: /etc/locale.conf");
        assert_eq!(p(&[], Some("LANG=en_US.UTF-8\nLC_MESSAGES=\"fr_FR.UTF-8\"\n")), Lang::Fr);
        assert_eq!(p(&[], None), Lang::En, "nothing known: English");
        assert_eq!(p(&[("LANG", "")], Some("LANG=fr_FR.UTF-8")), Lang::Fr, "empty variable = not set");
    }

    #[test]
    fn setting_wins_over_the_system() {
        assert_eq!(resolve(config::Language::Auto, Lang::Fr), Lang::Fr);
        assert_eq!(resolve(config::Language::Auto, Lang::En), Lang::En);
        assert_eq!(resolve(config::Language::English, Lang::Fr), Lang::En);
        assert_eq!(resolve(config::Language::French, Lang::En), Lang::Fr);
    }

    #[test]
    fn both_files_parse_and_have_the_same_keys() {
        for lang in Lang::ALL {
            if let Err((_, errors)) = FluentResource::try_new(lang.source().to_string()) {
                panic!("{lang:?}: syntax errors {errors:?}");
            }
        }
        let en = message_ids(Lang::En.source());
        let fr = message_ids(Lang::Fr.source());
        let mut seen = std::collections::HashSet::new();
        for id in &en {
            assert!(seen.insert(id), "duplicate key {id} in en.ftl");
        }
        // Seule exception : la clé qui sert à vérifier le repli sur l'anglais.
        let missing: Vec<&String> = en.iter().filter(|id| !fr.contains(id) && *id != "test-english-only").collect();
        assert!(missing.is_empty(), "missing in fr.ftl: {missing:?}");
        let extra: Vec<&String> = fr.iter().filter(|id| !en.contains(id)).collect();
        assert!(extra.is_empty(), "in fr.ftl but not in en.ftl: {extra:?}");
    }

    #[test]
    fn every_key_used_in_the_code_exists() {
        let en = message_ids(Lang::En.source());
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
                let mut rest = line;
                while let Some(i) = rest.find("t!(\"") {
                    // `t!` seul, pas la fin de `format!(` ou d'un autre nom.
                    let standalone = rest[..i].chars().last().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
                    let after = &rest[i + 4..];
                    if standalone {
                        let key = after.split('"').next().unwrap_or("");
                        if !en.iter().any(|k| k == key) {
                            missing.push(format!("{}: {key}", path.display()));
                        }
                    }
                    rest = after;
                }
            }
        }
        assert!(missing.is_empty(), "keys used but not in en.ftl: {missing:?}");
    }

    #[test]
    fn runtime_switch_plurals_and_fallback() {
        set(Lang::En);
        assert_eq!(t!("tab-settings"), "Settings");
        set(Lang::Fr);
        assert_eq!(t!("tab-settings"), "Réglages", "same key, other language, at once");
        assert_eq!(t!("test-plural", n = 1), "1 raccourci");
        assert_eq!(t!("test-plural", n = 0), "0 raccourci", "French: 0 is singular");
        assert_eq!(t!("test-plural", n = 3), "3 raccourcis");
        set(Lang::En);
        assert_eq!(t!("test-plural", n = 0), "0 shortcuts");
        assert_eq!(t!("test-plural", n = 1), "1 shortcut");
        // Clé absente du français : anglais, jamais la clé brute.
        set(Lang::Fr);
        assert_eq!(lookup(Lang::Fr, "test-english-only", None, None), None);
        assert_eq!(resolve_text("test-english-only", None, None).as_deref(), Some("English fallback"));
        set(Lang::En);
    }

    #[test]
    fn no_invisible_isolation_marks() {
        set(Lang::En);
        let s = t!("test-plural", n = 2);
        assert!(!s.contains('\u{2068}') && !s.contains('\u{2069}'), "{s:?}");
    }
}
