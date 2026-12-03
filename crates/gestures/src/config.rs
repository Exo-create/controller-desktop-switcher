use std::fmt;

/// Réglages du moteur. Toutes les durées sont en millisecondes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    /// Délai maximal entre le premier relâchement et le second appui.
    pub double_click_window_ms: u64,
    /// Au-delà, un appui est un maintien et ne compte jamais comme clic.
    pub max_press_ms: u64,
    /// Temps de repos après chaque action transmise.
    pub cooldown_ms: u64,
    /// Un front arrivant moins longtemps après le précédent est ignoré.
    pub debounce_ms: u64,
    /// Durée de maintien de la combinaison d'urgence.
    pub emergency_hold_ms: u64,
    /// Protection contre les boucles de déclenchement.
    pub max_actions_per_minute: u32,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            double_click_window_ms: 300,
            max_press_ms: 250,
            cooldown_ms: 800,
            debounce_ms: 8,
            emergency_hold_ms: 3000,
            max_actions_per_minute: 20,
        }
    }
}

/// Valeur de réglage hors des bornes autorisées.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub field: &'static str,
    pub value: u64,
    pub min: u64,
    pub max: u64,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "setting \"{}\" = {} out of range (allowed: {} to {})",
            self.field, self.value, self.min, self.max
        )
    }
}

impl std::error::Error for ConfigError {}

impl EngineConfig {
    /// Bornes : (champ, valeur, min, max).
    fn bounds(&self) -> [(&'static str, u64, u64, u64); 6] {
        [
            ("double_click_window_ms", self.double_click_window_ms, 150, 600),
            ("max_press_ms", self.max_press_ms, 100, 1000),
            ("cooldown_ms", self.cooldown_ms, 0, 5000),
            ("debounce_ms", self.debounce_ms, 0, 50),
            ("emergency_hold_ms", self.emergency_hold_ms, 1000, 10_000),
            ("max_actions_per_minute", u64::from(self.max_actions_per_minute), 1, 120),
        ]
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        for (field, value, min, max) in self.bounds() {
            if value < min || value > max {
                return Err(ConfigError { field, value, min, max });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_spec() {
        let c = EngineConfig::default();
        assert_eq!(c.double_click_window_ms, 300);
        assert_eq!(c.max_press_ms, 250);
        assert_eq!(c.cooldown_ms, 800);
        assert_eq!(c.debounce_ms, 8);
        assert_eq!(c.emergency_hold_ms, 3000);
        assert_eq!(c.max_actions_per_minute, 20);
        assert!(c.validate().is_ok());
    }

    #[test]
    fn config_bounds() {
        let mut c = EngineConfig { double_click_window_ms: 149, ..Default::default() };
        let err = c.validate().unwrap_err();
        assert_eq!(err.field, "double_click_window_ms");
        assert_eq!((err.min, err.max), (150, 600));
        c.double_click_window_ms = 150;
        assert!(c.validate().is_ok());
        c.double_click_window_ms = 600;
        assert!(c.validate().is_ok());
        c.double_click_window_ms = 601;
        assert!(c.validate().is_err());

        let c = EngineConfig { max_actions_per_minute: 0, ..Default::default() };
        assert_eq!(c.validate().unwrap_err().field, "max_actions_per_minute");
    }

    #[test]
    fn error_message_is_english() {
        let c = EngineConfig { debounce_ms: 99, ..Default::default() };
        let msg = c.validate().unwrap_err().to_string();
        assert!(msg.contains("out of range"), "{msg}");
        assert!(msg.contains("0 to 50"), "{msg}");
    }
}
