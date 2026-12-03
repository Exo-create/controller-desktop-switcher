use crate::{Binding, BindingId, ButtonId, Gesture};

/// Problème détecté dans un ensemble de raccourcis, à signaler avant le jeu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    Duplicate { first: BindingId, second: BindingId },
    OverlapsEmergency { binding: BindingId },
    SingleDelayedByDouble { single: BindingId, double: BindingId, button: ButtonId },
}

impl Issue {
    /// Message destiné à l'utilisateur.
    pub fn message_fr(&self) -> String {
        match *self {
            Issue::Duplicate { first, second } => format!(
                "Les raccourcis {} et {} utilisent le même geste : seul le premier sera pris en compte.",
                first.0, second.0
            ),
            Issue::OverlapsEmergency { binding } => format!(
                "Le raccourci {} utilise les boutons de la combinaison d'urgence : choisis d'autres boutons.",
                binding.0
            ),
            Issue::SingleDelayedByDouble { single, double, .. } => format!(
                "Le simple clic {} attendra la fin du délai de double clic ({}) avant de se déclencher.",
                single.0, double.0
            ),
        }
    }
}

/// Analyse un ensemble de raccourcis, dans l'ordre où ils sont donnés.
pub fn find_issues(bindings: &[Binding], emergency: Option<(ButtonId, ButtonId)>) -> Vec<Issue> {
    let mut issues = Vec::new();

    for (i, a) in bindings.iter().enumerate() {
        if let Some(first) = bindings[..i].iter().find(|p| p.gesture == a.gesture) {
            issues.push(Issue::Duplicate { first: first.id, second: a.id });
        }
    }

    if let Some((e1, e2)) = emergency {
        for b in bindings {
            if let Gesture::HoldCombo { modifier, button } = b.gesture {
                if (modifier == e1 && button == e2) || (modifier == e2 && button == e1) {
                    issues.push(Issue::OverlapsEmergency { binding: b.id });
                }
            }
        }
    }

    for single in bindings {
        let Gesture::SingleClick(button) = single.gesture else { continue };
        if let Some(double) = bindings.iter().find(|d| d.gesture == Gesture::DoubleClick(button)) {
            issues.push(Issue::SingleDelayedByDouble { single: single.id, double: double.id, button });
        }
    }

    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    const R3: ButtonId = ButtonId(0x13e);
    const VIEW: ButtonId = ButtonId(0x13a);
    const MENU: ButtonId = ButtonId(0x13b);

    fn b(id: u32, gesture: Gesture) -> Binding {
        Binding { id: BindingId(id), gesture }
    }

    #[test]
    fn no_issue_for_clean_set() {
        let set = [b(1, Gesture::DoubleClick(R3)), b(2, Gesture::HoldCombo { modifier: VIEW, button: R3 })];
        assert!(find_issues(&set, Some((VIEW, MENU))).is_empty());
    }

    #[test]
    fn duplicate_detected() {
        let set = [b(1, Gesture::DoubleClick(R3)), b(2, Gesture::DoubleClick(R3))];
        assert_eq!(find_issues(&set, None), vec![Issue::Duplicate { first: BindingId(1), second: BindingId(2) }]);
    }

    #[test]
    fn overlaps_emergency_in_either_order() {
        let set = [
            b(1, Gesture::HoldCombo { modifier: VIEW, button: MENU }),
            b(2, Gesture::HoldCombo { modifier: MENU, button: VIEW }),
        ];
        assert_eq!(
            find_issues(&set, Some((VIEW, MENU))),
            vec![Issue::OverlapsEmergency { binding: BindingId(1) }, Issue::OverlapsEmergency { binding: BindingId(2) }]
        );
    }

    #[test]
    fn single_delayed_by_double_reported() {
        let set = [b(1, Gesture::SingleClick(R3)), b(2, Gesture::DoubleClick(R3))];
        assert_eq!(
            find_issues(&set, None),
            vec![Issue::SingleDelayedByDouble { single: BindingId(1), double: BindingId(2), button: R3 }]
        );
    }
}
