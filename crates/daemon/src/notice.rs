//! Notification de l'arrêt d'urgence, dans la langue de cds.
//!
//! Le service n'a pas Fluent (ses journaux sont en anglais) : ses deux seuls textes visibles
//! par l'utilisateur sont ici, en anglais et en français (voir docs/LOCALIZATION.md).

use config::{Config, Language};
use platform::locale::{self, Lang};

/// Langue des notifications : réglage de cds, ou langue du système.
pub fn lang(cfg: &Config) -> Lang {
    match cfg.language {
        Language::English => Lang::En,
        Language::French => Lang::Fr,
        Language::Auto => locale::system(),
    }
}

/// Secondes : « 3 », « 2.5 » ou « 2,5 » en français.
fn seconds(ms: u64, lang: Lang) -> String {
    let text = if ms.is_multiple_of(1000) { format!("{}", ms / 1000) } else { format!("{:.1}", ms as f64 / 1000.0) };
    if lang == Lang::Fr {
        text.replace('.', ",")
    } else {
        text
    }
}

/// Titre et texte : raccourcis coupés (`enabled` faux) ou rétablis.
pub fn emergency(cfg: &Config, enabled: bool, lang: Lang) -> (String, String) {
    let combo = format!("{} + {}", cfg.emergency.0.short_name(), cfg.emergency.1.short_name());
    let s = seconds(cfg.engine.emergency_hold_ms, lang);
    match (lang, enabled) {
        (Lang::En, false) => ("Controller shortcuts off".into(), format!("Hold {combo} for {s} s to turn them back on.")),
        (Lang::En, true) => ("Controller shortcuts on".into(), "Your controller shortcuts work again.".into()),
        (Lang::Fr, false) => ("Raccourcis de la manette coupés".into(), format!("Maintenez {combo} {s} s pour les rétablir.")),
        (Lang::Fr, true) => ("Raccourcis de la manette rétablis".into(), "Les raccourcis de votre manette fonctionnent à nouveau.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_in_both_languages() {
        let mut cfg = Config::defaults();
        assert_eq!(emergency(&cfg, false, Lang::En).1, "Hold View + Menu for 3 s to turn them back on.");
        cfg.engine.emergency_hold_ms = 2500;
        assert_eq!(emergency(&cfg, false, Lang::Fr).1, "Maintenez View + Menu 2,5 s pour les rétablir.");
        assert_eq!(emergency(&cfg, true, Lang::Fr).0, "Raccourcis de la manette rétablis");
        cfg.language = Language::French;
        assert_eq!(lang(&cfg), Lang::Fr, "the cds setting wins over the system");
    }
}
