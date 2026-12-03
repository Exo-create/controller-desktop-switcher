# Interface `cds` : lisibilité — plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** rendre `cds` lisible et fiable : couleurs sémantiques, badges d'état réels, notifications vérifiées, navigation prévisible, tableaux + détail, confirmations, aide.

**Architecture:** la logique reste dans `app.rs` (testable sans terminal) ; deux nouveaux modules purs : `theme.rs` (styles sémantiques) et `notify.rs` (notifications + vérification du service) ; `ui.rs` ne fait que dessiner.

**Tech Stack:** Rust, ratatui 0.29 (Table, Paragraph, Clear), crossterm.

**Spec:** `docs/superpowers/specs/2026-12-03-interface-cds-design.md`

## Global Constraints

- Textes du programme en anglais, commentaires en français.
- Aucune couleur `DarkGray` ; couleurs ANSI nommées uniquement ; `NO_COLOR` non vide → aucune couleur (gras / inversé gardés).
- Succès/info visibles 4 s ; erreurs/avertissements jusqu'à la prochaine touche ; service « actif » confirmé après 1,5 s ; abandon après 6 s.
- ←/→ et Tab changent d'onglet dans tous les onglets hors fenêtre surgissante et hors mode modification.
- Aucune dépendance nouvelle.

## Review Focus

- Erreur affichée puis l'utilisateur tape une touche : l'erreur disparaît, la touche agit quand même.
- Enregistrer pendant qu'une vérification est en cours : la nouvelle remplace l'ancienne.
- Service non installé ou arrêté : pas de « applied » mensonger.
- Champ de texte ouvert : `q`, `s`, `d`, `?` tapent du texte.
- Suppression : rien n'est supprimé sans `y` / Entrée dans la confirmation.

---

### Task 1: `theme.rs` et `notify.rs`

**Files:** Create `crates/tui/src/theme.rs`, `crates/tui/src/notify.rs`.

**Interfaces — Produces:**
- `theme::Theme { accent, keycap, ok, bad, warn, muted, title }: Style` ; `theme::get() -> &'static Theme` (lit `NO_COLOR` une fois) ; `Theme::colored(bool) -> Theme`.
- `notify::Level { Pending, Success, Info, Warning, Error }`, `Notice { level, text, at: Instant }`, `Notice::visible(&self, now) -> bool`, `Notice::age_text(now) -> String`.
- `notify::Expect { Running, Stopped }`, `ServiceCheck::new(expect, success_text, now)`, `ServiceCheck::update(&mut self, state: &ServiceState, now) -> Option<Notice>` (Some = verdict final).

- [ ] Tests : visibilité 4 s / persistance des erreurs ; `ServiceCheck` : Running 1,5 s → succès ; Failed → erreur immédiate ; Starting > 6 s → erreur ; Running puis Starting remet le compteur à zéro ; Expect::Stopped.
- [ ] Implémenter, `cargo test -p cds-tui`.

### Task 2: logique `App`

**Files:** Modify `crates/tui/src/app.rs`, `crates/tui/src/main.rs`.

**Interfaces — Produces:** `App::notice: Option<Notice>`, `App::notify(level, text)` (ajoute aussi au journal : `[cds] …`), `App::service_check: Option<ServiceCheck>`, `App::on_service_state(state, now)`, `App::confirm: Option<Confirm>` (`DeleteShortcut(usize)`, `DeleteApp(usize)`, `Quit`), `App::help: bool`, `App::setting_edit: bool`, `App::footer_keys() -> Vec<(&'static str, &'static str)>`, `short_name(Target) -> String`, `OpenWindow.workspace: String`.

- [ ] Tests : ←/→ changent d'onglet depuis Settings ; Entrée → modification, ←/→ changent la valeur, Entrée sort ; `d` ouvre la confirmation, `n` annule, `y` supprime ; `q` avec changements → `Confirm::Quit`, `s` y enregistre et quitte ; `?` ouvre/ferme l'aide ; erreur effacée par la touche suivante qui agit quand même ; Save → `Pending` puis succès seulement via `on_service_state(Running)` ≥ 1,5 s ; service non installé → info, pas de vérification.
- [ ] Remplacer `status: String` par les notifications ; boucle principale : rafraîchir l'état du service toutes les 250 ms tant qu'une vérification est en cours.

### Task 3: rendu

**Files:** Modify `crates/tui/src/ui.rs`.

- [ ] Tests de rendu : badges `SERVICE ON` / `UNSAVED CHANGES` ; tableau Shortcuts avec en-têtes BUTTON / GESTURE / ACTION ; Apps : « no shortcut yet » et détail « Again » ; confirmation nommant l'app ; aide ; Settings en modification affiche `◀ … ▶` ; aucune `Color::DarkGray` dans le tampon.
- [ ] En-tête, pied de page contextuel, notification avec âge, tableaux + détail, journal coloré, fenêtres surgissantes.
- [ ] Aperçu `preview` relu à l'œil.

### Task 4: vérification et livraison

- [ ] `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, construction du paquet.
- [ ] README (touches) et TESTING (section 2) mis à jour ; version 0.5.1 ; commit, push.
