# Fiche de tests — étape 3 (changement de bureau sous Hyprland)

Coche une case seulement après avoir fait le test. Une case vide signifie « non exécuté ».
Toutes les commandes se lancent depuis le dossier du projet, après :

```bash
git pull
cargo build --release
cargo test --workspace
```

- [ ] 0.1 `cargo test --workspace` : toutes les lignes `test result: ok`.

## 1. Diagnostic (rien n'est exécuté)

```bash
./target/release/cds-daemon check
```

- [ ] 1.1 La configuration est créée (`~/.config/controller-desktop-switcher/config.toml`) et indique `Mode : test`.
- [ ] 1.2 La ligne `Hyprland` montre un socket, la ligne `Version` la version de Hyprland. **Note la version.**
- [ ] 1.3 La ligne `Bureaux` liste tes bureaux avec une étoile sur le bureau actif.
- [ ] 1.4 Les deux manettes sont `[suivie]`. Pour la Mamba : `indisponible ici : simple clic KEY_RECORD` (normal, elle n'a pas de Share).

## 2. Une action à la main (sans manette)

Ouvre au moins deux bureaux avec une fenêtre chacun (par exemple un terminal sur le bureau 1 et un autre sur le bureau 2), puis depuis le bureau 1 :

```bash
./target/release/cds-daemon action bureau_suivant
```

Depuis cette version, « bureau suivant / précédent » reste sur l'écran courant (réglage `[bureaux] parcours = "ecran"`, par défaut).

- [ ] 2.1 L'écran passe au bureau suivant **du même écran**. Le terminal affiche `OK (syntaxe …)`. **Note la syntaxe affichée.**
- [ ] 2.2 `./target/release/cds-daemon action bureau 1` ramène au bureau 1.
- [ ] 2.3 `./target/release/cds-daemon action bureau_retour` revient au bureau précédent.

Si une commande affiche `Hyprland a refusé…`, envoie-moi le message exact : il dira quelle syntaxe ta version attend.

## 3. Le service en mode test (rien n'est exécuté)

```bash
./target/release/cds-daemon
```

- [ ] 3.1 Le journal affiche `MODE TEST`, puis `[+] manette suivie (lecture seule)` pour chaque manette.
- [ ] 3.2 Double clic R3 sur la Xbox : `[TEST] double clic BTN_THUMBR (…) → bureau suivant : non exécuté`. Le bureau ne change **pas**.
- [ ] 3.3 Même chose avec la Mamba.
- [ ] 3.4 Share sur la Xbox : `[TEST] simple clic KEY_RECORD … → retour au bureau précédent`.
- [ ] 3.5 Débranche la Xbox : `[-] manette perdue (débranchée)`. Rebranche : `[+] manette suivie`. Le double clic fonctionne de nouveau.
- [ ] 3.6 Dans un second terminal, lance `./target/release/cds-daemon` : il refuse (`tourne déjà`).

Arrête avec Ctrl+C.

## 4. Le service en mode actif

Dans `~/.config/controller-desktop-switcher/config.toml`, remplace `mode = "test"` par `mode = "actif"`, puis :

```bash
./target/release/cds-daemon
```

- [ ] 4.1 Double clic R3 : le bureau change. Journal : `[OK] … bureau 1 → 2 (… ms, syntaxe …)`.
- [ ] 4.2 Double clic L3 : bureau précédent.
- [ ] 4.3 Share (Xbox) : retour au bureau d'avant.
- [ ] 4.4 Un simple clic R3 ne change rien.
- [ ] 4.5 View + Menu maintenus 3 secondes : `[URGENCE] raccourcis DÉSACTIVÉS` ; le double clic R3 donne `[IGNORÉ]`. Refaire l'urgence réactive.

## 5. Avec un jeu (le test le plus important)

Mode actif, service lancé. Lance un jeu en plein écran (A Way Out ou autre) sur un bureau, et Discord ou un navigateur sur un autre.

- [ ] 5.1 Le jeu répond normalement à la manette pendant au moins 10 minutes.
- [ ] 5.2 Double clic R3 en jeu : tu passes au bureau de Discord. Le jeu reçoit aussi les deux clics R3 (attendu) : note ce qu'ils font dans ce jeu.
- [ ] 5.3 Double clic L3 (ou Share) : retour au bureau du jeu, qui fonctionne toujours.
- [ ] 5.4 Aucune saccade visible au moment du changement de bureau, ni pendant le jeu.
- [ ] 5.5 `pkill -9 cds-daemon` en pleine partie : le jeu continue sans interruption.

## 6. Démarrage automatique (optionnel, après les tests précédents)

```bash
install -Dm755 target/release/cds-daemon ~/.local/bin/cds-daemon
install -Dm644 packaging/cds-daemon.service ~/.config/systemd/user/cds-daemon.service
systemctl --user daemon-reload
systemctl --user enable --now cds-daemon
journalctl --user -u cds-daemon -f
```

- [ ] 6.1 `journalctl` affiche le démarrage et les manettes suivies.
- [ ] 6.2 Après redémarrage de l'ordinateur, le service tourne (`systemctl --user status cds-daemon`).
- [ ] 6.3 Pour tout arrêter immédiatement : `systemctl --user stop cds-daemon`.

## À m'envoyer

1. La sortie de `cds-daemon check` (section 1).
2. La syntaxe affichée en 2.1, ou le message d'erreur exact.
3. Les cases cochées, et la sortie de tout test qui n'a pas donné le résultat attendu.
