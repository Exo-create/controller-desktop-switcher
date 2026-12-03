use crate::Edge;

/// Convertit une gâchette analogique en appui / relâchement, avec hystérésis
/// pour éviter les déclenchements parasites autour du seuil.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TriggerThreshold {
    press: f32,
    release: f32,
    down: bool,
}

impl TriggerThreshold {
    /// `press` et `release` sont des fractions de la course (0.0 à 1.0),
    /// avec `release < press`.
    pub fn new(press: f32, release: f32) -> Option<Self> {
        let valid = release > 0.0 && press <= 1.0 && release < press;
        valid.then_some(Self { press, release, down: false })
    }

    pub fn is_down(&self) -> bool {
        self.down
    }

    /// `normalized` : position de la gâchette entre 0.0 et 1.0.
    pub fn update(&mut self, normalized: f32) -> Option<Edge> {
        if !self.down && normalized >= self.press {
            self.down = true;
            Some(Edge::Press)
        } else if self.down && normalized <= self.release {
            self.down = false;
            Some(Edge::Release)
        } else {
            None
        }
    }

    /// Oublie l'état (déconnexion).
    pub fn reset(&mut self) {
        self.down = false;
    }
}

impl Default for TriggerThreshold {
    /// Appui à 60 %, relâchement sous 40 %.
    fn default() -> Self {
        Self { press: 0.60, release: 0.40, down: false }
    }
}

/// Ramène une valeur d'axe dans [0, 1]. Renvoie 0 si l'intervalle est vide.
pub fn normalize(value: i32, min: i32, max: i32) -> f32 {
    if max <= min {
        return 0.0;
    }
    let v = (i64::from(value) - i64::from(min)) as f64 / (i64::from(max) - i64::from(min)) as f64;
    v.clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_hysteresis() {
        let mut t = TriggerThreshold::default();
        assert_eq!(t.update(0.0), None);
        assert_eq!(t.update(0.59), None);
        assert_eq!(t.update(0.60), Some(Edge::Press));
        // Oscillation autour du seuil d'appui : aucun nouveau front.
        assert_eq!(t.update(0.55), None);
        assert_eq!(t.update(0.65), None);
        assert_eq!(t.update(0.41), None);
        assert_eq!(t.update(0.40), Some(Edge::Release));
        assert_eq!(t.update(0.45), None);
        assert_eq!(t.update(1.0), Some(Edge::Press));
    }

    #[test]
    fn invalid_thresholds_rejected() {
        assert!(TriggerThreshold::new(0.4, 0.6).is_none());
        assert!(TriggerThreshold::new(0.5, 0.5).is_none());
        assert!(TriggerThreshold::new(1.2, 0.4).is_none());
        assert!(TriggerThreshold::new(0.5, 0.0).is_none());
        assert!(TriggerThreshold::new(0.7, 0.3).is_some());
    }

    #[test]
    fn normalize_ranges() {
        assert_eq!(normalize(0, 0, 255), 0.0);
        assert_eq!(normalize(255, 0, 255), 1.0);
        assert!((normalize(511, 0, 1023) - 0.4995).abs() < 0.001);
        assert_eq!(normalize(-5, 0, 255), 0.0);
        assert_eq!(normalize(300, 0, 255), 1.0);
        assert_eq!(normalize(10, 5, 5), 0.0);
    }
}
