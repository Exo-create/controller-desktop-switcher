# Étape 3 — Changement de bureau sous Hyprland : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un service `cds-daemon` qui reconnaît les gestes sur toutes les manettes physiques et change de workspace Hyprland, en mode test par défaut.

**Architecture:** `config` lit un fichier TOML et produit les raccourcis. `wm` parle à Hyprland par son socket de commandes officiel (connexion courte, délai maximal 500 ms). `daemon` lit les manettes (fil d'entrée, `poll` + `inotify`) et envoie les actions à un fil séparé par une file bornée, qui ne bloque jamais la lecture. Windows viendra plus tard.

**Tech Stack:** Rust, `libc`, `serde`, `toml`, `serde_json`.

**Spec:** https://claude.ai/artifact/TigVWYcDSShCf4Fv3jU4B8 ; résultats de l'étape 2 : `docs/RESULTATS-ETAPE-2.md`.

## Global Constraints

- Mode `test` par défaut : gestes journalisés, aucune action exécutée. Le mode `actif` se choisit explicitement dans la configuration.
- Commandes Hyprland : `dispatch workspace e+1`, `e-1`, `N`, `previous`. Socket : `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/.socket.sock`, repli `/tmp/hypr/…`, puis recherche de l'instance si la variable manque.
- Chaque requête : connexion, écriture, lecture jusqu'à la fermeture, délai maximal 500 ms en lecture et en écriture, puis fermeture. Jamais de connexion laissée ouverte.
- File d'actions bornée (16) ; si elle est pleine, l'action est abandonnée et journalisée, la lecture n'attend jamais.
- Manettes virtuelles ignorées par défaut. Les règles de lecture seule de l'étape 2 s'appliquent (test `no_grab`).
- Aucune superposition graphique, aucune notification par-dessus le jeu.
- Une configuration invalide n'est jamais appliquée : le service refuse de démarrer et explique l'erreur en français.

## Review Focus

- Hyprland absent ou socket mort : message clair, aucune attente bloquante (test `dead_socket_times_out`).
- Serveur Hyprland qui ne répond pas : abandon en 500 ms (test `slow_server_times_out`).
- Manette débranchée puis rebranchée pendant que le service tourne : reprise automatique (test `hotplug_rescan_picks_new_device` sur la logique de sélection).
- File d'actions pleine : la lecture continue (test `full_queue_drops_without_blocking`).
- Configuration avec un nom de bouton inconnu : refus avec le numéro du raccourci (test `unknown_button_is_rejected_with_index`).

---

### Task 1: Adaptateur evdev partagé (`gestures::evdev`)

Conversion (horodatage, type, code, valeur) → `Input`, seuil des gâchettes, écarts réels dans un lot, `SYN_DROPPED` → `Disconnect`. `cds-probe` l'utilise à la place de son code actuel.

### Task 2: `crates/config`

`Config::from_toml(&str) -> Result<Config, ConfigError>`, `Config::default_text()`, `Action { BureauSuivant, BureauPrecedent, BureauRetour, Bureau(u32) }`, `Target`, `Shortcut { gesture, action }`, `Config::bindings()`, `Config::emergency()`, `Config::engine()`.

### Task 3: `crates/wm`

`HyprlandClient::discover(&SessionEnv)`, `request(&str) -> Result<String, WmError>`, `dispatch_action(&Action)`, `active_workspace()`, `workspaces()`, `version()` ; `detect(&SessionEnv) -> Environment`.

### Task 4: `crates/daemon`

Sous-commandes : (aucune) lancer le service, `check`, `action <nom> [N]`, `init-config`. Unité `packaging/cds-daemon.service`.

### Task 5: Vérification et livraison

Tests, clippy, essai de bout en bout avec un faux serveur Hyprland, `docs/TESTS-ETAPE-3.md`, README, push.
