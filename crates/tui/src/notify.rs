//! Notifications et vérification de l'état réel du service.
//!
//! Règle : on n'annonce jamais « appliqué » sans l'avoir constaté. Une
//! notification de succès s'efface seule ; une erreur reste jusqu'à la
//! prochaine touche ; tout est aussi écrit dans le journal d'activité.

use std::time::{Duration, Instant};

use crate::app::ServiceState;

pub const SHORT_LIFE: Duration = Duration::from_secs(4);
/// Le service doit rester actif aussi longtemps pour être déclaré démarré.
pub const STABLE_FOR: Duration = Duration::from_millis(1500);
/// Au-delà, la vérification échoue.
pub const GIVE_UP_AFTER: Duration = Duration::from_secs(6);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Pending,
    Success,
    Info,
    Warning,
    Error,
}

impl Level {
    pub fn symbol(self) -> &'static str {
        match self {
            Level::Pending => "…",
            Level::Success => "✓",
            Level::Info => "i",
            Level::Warning => "!",
            Level::Error => "✗",
        }
    }

    /// Préfixe dans le journal d'activité.
    pub fn tag(self) -> &'static str {
        match self {
            Level::Pending => "[cds]",
            Level::Success => "[cds OK]",
            Level::Info => "[cds]",
            Level::Warning => "[cds !]",
            Level::Error => "[cds FAILED]",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub level: Level,
    pub text: String,
    pub at: Instant,
}

impl Notice {
    pub fn new(level: Level, text: impl Into<String>, at: Instant) -> Notice {
        Notice { level, text: text.into(), at }
    }

    /// Succès et info s'effacent ; en cours, avertissement et erreur restent.
    pub fn visible(&self, now: Instant) -> bool {
        match self.level {
            Level::Success | Level::Info => now.saturating_duration_since(self.at) < SHORT_LIFE,
            Level::Pending | Level::Warning | Level::Error => true,
        }
    }

    /// Reste jusqu'à la prochaine touche.
    pub fn sticky(&self) -> bool {
        matches!(self.level, Level::Warning | Level::Error)
    }

    pub fn age_text(&self, now: Instant) -> String {
        let s = now.saturating_duration_since(self.at).as_secs();
        if s < 1 {
            t!("age-just-now").into()
        } else if s < 60 {
            t!("age-seconds", n = s)
        } else {
            t!("age-minutes", n = s / 60)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    Running,
    Stopped,
}

/// Attend que le service atteigne l'état voulu, puis rend un verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceCheck {
    expect: Expect,
    success: String,
    since: Instant,
    stable_since: Option<Instant>,
}

impl ServiceCheck {
    pub fn new(expect: Expect, success: impl Into<String>, now: Instant) -> Self {
        Self { expect, success: success.into(), since: now, stable_since: None }
    }

    /// `Some(verdict)` quand c'est terminé (réussite ou échec).
    pub fn update(&mut self, state: &ServiceState, now: Instant) -> Option<Notice> {
        let reached = match self.expect {
            Expect::Running => *state == ServiceState::Running,
            Expect::Stopped => matches!(state, ServiceState::Stopped),
        };
        if self.expect == Expect::Running && *state == ServiceState::Failed {
            return Some(Notice::new(Level::Error, t!("notice-service-failed-to-start"), now));
        }
        if reached {
            let since = *self.stable_since.get_or_insert(now);
            let needed = if self.expect == Expect::Running { STABLE_FOR } else { Duration::ZERO };
            if now.saturating_duration_since(since) >= needed {
                return Some(Notice::new(Level::Success, self.success.clone(), now));
            }
        } else {
            self.stable_since = None;
        }
        if now.saturating_duration_since(self.since) > GIVE_UP_AFTER {
            let text = match self.expect {
                Expect::Running => t!("notice-service-not-running-now", now = state.describe()),
                Expect::Stopped => t!("notice-service-not-stopped-now", now = state.describe()),
            };
            return Some(Notice::new(Level::Error, text, now));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    #[test]
    fn success_fades_errors_stay() {
        let t0 = Instant::now();
        let ok = Notice::new(Level::Success, "Saved", t0);
        assert!(ok.visible(ms(t0, 3900)) && !ok.visible(ms(t0, 4000)));
        assert!(!ok.sticky());
        let err = Notice::new(Level::Error, "No", t0);
        assert!(err.visible(ms(t0, 600_000)) && err.sticky());
        assert!(Notice::new(Level::Pending, "…", t0).visible(ms(t0, 600_000)));
        assert_eq!(ok.age_text(ms(t0, 2500)), "2 s ago");
        assert_eq!(ok.age_text(ms(t0, 200)), "just now");
        assert_eq!(ok.age_text(ms(t0, 130_000)), "2 min ago");
    }

    #[test]
    fn running_must_stay_up() {
        let t0 = Instant::now();
        let mut c = ServiceCheck::new(Expect::Running, "Saved and applied", t0);
        assert_eq!(c.update(&ServiceState::Starting, ms(t0, 100)), None);
        assert_eq!(c.update(&ServiceState::Running, ms(t0, 300)), None);
        // Redémarrage en boucle : retombe en « activating », le compteur repart.
        assert_eq!(c.update(&ServiceState::Starting, ms(t0, 900)), None);
        assert_eq!(c.update(&ServiceState::Running, ms(t0, 1000)), None);
        assert_eq!(c.update(&ServiceState::Running, ms(t0, 2400)), None);
        let v = c.update(&ServiceState::Running, ms(t0, 2500)).unwrap();
        assert_eq!((v.level, v.text.as_str()), (Level::Success, "Saved and applied"));
    }

    #[test]
    fn failure_and_timeout() {
        let t0 = Instant::now();
        let mut c = ServiceCheck::new(Expect::Running, "ok", t0);
        assert_eq!(c.update(&ServiceState::Failed, ms(t0, 100)).unwrap().level, Level::Error);
        let mut c = ServiceCheck::new(Expect::Running, "ok", t0);
        assert_eq!(c.update(&ServiceState::Starting, ms(t0, 6000)), None);
        let v = c.update(&ServiceState::Starting, ms(t0, 6100)).unwrap();
        assert_eq!(v.level, Level::Error);
        assert!(v.text.contains("not running"), "{}", v.text);
    }

    #[test]
    fn stopping() {
        let t0 = Instant::now();
        let mut c = ServiceCheck::new(Expect::Stopped, "Service stopped", t0);
        assert_eq!(c.update(&ServiceState::Running, ms(t0, 100)), None);
        assert_eq!(c.update(&ServiceState::Stopped, ms(t0, 200)).unwrap().level, Level::Success);
    }
}
