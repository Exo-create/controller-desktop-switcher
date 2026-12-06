//! Langue du système, partagée par `cds` (interface) et le service (notifications).
//!
//! Linux : règles de gettext (`LC_ALL`, `LC_MESSAGES`, `LANG`, `LANGUAGE`, puis
//! `/etc/locale.conf` pour un service lancé sans ces variables). Windows : langues
//! d'affichage préférées de l'utilisateur. Langue non disponible : anglais.

/// Langues dans lesquelles cds est traduit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Fr,
}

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
}
