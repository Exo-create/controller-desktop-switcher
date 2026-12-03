# Étape 2 — Diagnostic des manettes et moteur de gestes : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Livrer `cds-probe` (diagnostic matériel passif sous Linux) et le moteur de gestes testé, sans aucune action système.

**Architecture:** Workspace Cargo. `gestures` est une bibliothèque pure (aucune dépendance système, horloge fournie par l'appelant). `input` lit evdev en lecture seule (`O_RDONLY`, jamais `EVIOCGRAB`, jamais d'écriture). `probe` est un binaire qui assemble les deux et n'exécute aucune action.

**Tech Stack:** Rust stable (édition 2021), `libc` uniquement. Aucune dépendance pour `gestures`.

**Spec:** https://claude.ai/artifact/TigVWYcDSShCf4Fv3jU4B8 (Analyse technique et architecture, décisions du 3 décembre 2026)

## Global Constraints

- Lecture seule : `open(O_RDONLY | O_NONBLOCK | O_CLOEXEC)`. Interdits dans tout le code de production : `EVIOCGRAB`, `O_RDWR`, `O_WRONLY`, écriture sur un fd de périphérique, `uinput`.
- Aucune attente active : `poll()` avec délai = prochaine échéance du moteur, ou infini.
- Valeurs par défaut du moteur : délai double clic 300 ms (bornes 150–600), durée max d'appui 250 ms, repos 800 ms, anti-rebond 8 ms, urgence View + Menu maintenus 3000 ms, seuil gâchette appui 60 % / relâchement 40 %, limite 20 actions par minute.
- Si seul le double clic est configuré sur un bouton, un simple clic ne déclenche jamais rien.
- Aucune supposition sur les boutons de la Mamba : seuls les codes réellement annoncés par le périphérique sont proposés.
- Messages destinés à l'utilisateur en français.
- Linux d'abord ; le code compile sur les autres systèmes et y indique que la fonction n'est pas encore disponible.

## Review Focus

- Bouton maintenu longtemps puis relâché : aucun geste (test `long_press_never_clicks`).
- Triple clic rapide : une seule action (test `triple_click_fires_once`).
- Manette débranchée au milieu d'un double clic : rien ne se déclenche (test `disconnect_mid_gesture_cancels`).
- Rebond de contact (appui/relâchement en moins de 8 ms) : compté comme un seul appui (test `bounce_is_ignored`).
- Manette virtuelle Steam en plus de la vraie : classée « virtuelle » et exclue par défaut (test `virtual_device_is_flagged`).

---

### Task 1: Moteur de gestes (`crates/gestures`)

**Interfaces (produit):**
- `ButtonId(pub u32)`; `Edge { Press, Release }`; `Input { Button { t_ms, button, edge }, Disconnect { t_ms } }`
- `Gesture { SingleClick(ButtonId), DoubleClick(ButtonId), HoldCombo { modifier, button } }`, `Gesture::buttons()`
- `Binding { id: BindingId(u32), gesture }`
- `EngineConfig` + `validate() -> Result<(), ConfigError>`
- `Engine::new(cfg, bindings, emergency: Option<(ButtonId, ButtonId)>)`; `feed(Input) -> Vec<Output>`; `tick(now_ms) -> Vec<Output>`; `next_deadline() -> Option<u64>`; `is_enabled()`
- `Output { Gesture { binding, t_ms }, Suppressed { binding, t_ms, reason }, EmergencyToggled { enabled, t_ms } }`
- `TriggerThreshold::new(press, release)`, `update(normalized) -> Option<Edge>`
- `find_issues(&[Binding], emergency) -> Vec<Issue>` (`Duplicate`, `OverlapsEmergency`, `SingleDelayedByDouble`)

Tests obligatoires : simple clic immédiat sans double, double clic au second relâchement, simple clic ignoré si seul le double est configuré, simple différé si les deux, second appui trop tard, appui long, second appui maintenu, triple clic, rebond, combinaison maintenue (et ordre), repos, limite par minute, urgence (y compris moteur désactivé), déconnexion, échéance, bornes de config, hystérésis, conflits.

### Task 2: Lecteur evdev passif (`crates/input`)

**Interfaces (produit):** `DeviceInfo`, `enumerate()`, `PassiveDevice::open(path)`, `PassiveDevice::read_events()`, `RawEvent`, `decode_events(&[u8])`, `codes::{key_name, abs_name, parse_code}`.

Tests : décodage d'octets, noms de codes, bitmaps de capacités, classement (`virtual_device_is_flagged`), lecture via un pipe, test statique `no_grab`.

### Task 3: `cds-probe` (`crates/probe`)

Sous-commandes : `list`, `info`, `monitor`, `passive-check`, `identify`, `gestures`, `report`. Aucune action exécutée.

### Task 4: Vérification et livraison

`cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, revue indépendante, `docs/TESTS-ETAPE-2.md`, archive.
