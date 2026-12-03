# Controller Desktop Switcher

Changer de bureau virtuel et donner le focus à une application avec la manette, sans jamais perturber le jeu.

**État : étape 3 sur 6.** Le service `cds-daemon` change de bureau sous Hyprland avec la manette. Il démarre en **mode test** : il reconnaît les gestes et les écrit dans son journal, sans rien exécuter, tant que tu ne passes pas `mode = "actif"` dans la configuration. Le focus des applications sera l'étape 4 ; Windows viendra ensuite.

Analyse technique et décisions : [document d'architecture](https://claude.ai/artifact/TigVWYcDSShCf4Fv3jU4B8).

## Principes de sécurité (vérifiés par le code)

- La manette est ouverte **en lecture seule**. Le noyau le confirme à chaque ouverture (`fcntl`), sinon le programme s'arrête.
- **Jamais de capture exclusive**, jamais d'écriture vers la manette, jamais de manette virtuelle. Le test `crates/input/tests/no_grab.rs` échoue si l'une de ces opérations apparaît dans le code.
- Aucune attente active : le programme dort tant qu'aucun événement n'arrive.
- Le service ne parle à Hyprland que par son socket officiel, une connexion courte par commande, avec un délai maximal de 500 ms. Une commande lente ne retarde jamais la lecture de la manette.
- Aucune superposition graphique, aucune injection de touches. Une seule instance du service à la fois.

## Installation sur Omarchy (Arch Linux)

Le dépôt est privé : il faut d'abord te connecter à GitHub (une seule fois).

```bash
sudo pacman -S --needed rust git github-cli evtest
gh auth login                    # choisir GitHub.com, HTTPS, puis se connecter via le navigateur
gh repo clone Exo-create/controller-desktop-switcher
cd controller-desktop-switcher
cargo build --release
```

Pour récupérer les nouvelles versions ensuite :

```bash
cd controller-desktop-switcher
git pull
cargo build --release
```

Le binaire est créé dans `target/release/cds-probe`. Pour l'utiliser depuis n'importe où (optionnel) :

```bash
install -Dm755 target/release/cds-probe ~/.local/bin/cds-probe
```

Les commandes ci-dessous supposent `~/.local/bin` dans ton `PATH`. Sinon, remplace `cds-probe` par `./target/release/cds-probe`.

## Le service `cds-daemon` (étape 3)

```bash
./target/release/cds-daemon check                  # diagnostic : configuration, Hyprland, manettes (n'exécute rien)
./target/release/cds-daemon action bureau_suivant  # une action à la main, pour tester Hyprland
./target/release/cds-daemon                        # lance le service (mode test par défaut)
```

Configuration : `~/.config/controller-desktop-switcher/config.toml`, créée au premier lancement et commentée en français. Raccourcis par défaut :

| Geste | Action |
| --- | --- |
| double clic R3 | bureau suivant |
| double clic L3 | bureau précédent |
| Share (Xbox Series) | retour au bureau précédent |
| View + Menu maintenus 3 s | désactive / réactive tous les raccourcis |

« Bureau suivant / précédent » reste sur l'écran courant ; pour parcourir tous les écrans, mets `parcours = "tous"` dans la section `[bureaux]`.

Actions disponibles : `bureau_suivant`, `bureau_precedent`, `bureau_retour`, `bureau` (avec `numero`). Gestes : `simple_clic`, `double_clic`, `combinaison` (avec `maintenu`).

Démarrage automatique : voir la section 6 de [docs/TESTS-ETAPE-3.md](docs/TESTS-ETAPE-3.md). Arrêt immédiat : `systemctl --user stop cds-daemon`.

### Compatibilité Hyprland

Depuis Hyprland 0.55, avec une configuration en Lua, les commandes `dispatch` utilisent une nouvelle syntaxe. Le service essaie celle qui correspond à ta version, puis l'autre une seule fois si elle est refusée, et retient celle qui fonctionne. `cds-daemon check` affiche la version détectée.

## Le diagnostic `cds-probe` (étape 2)

| Commande | Rôle |
| --- | --- |
| `cds-probe list` | manettes détectées (nœud, VID:PID, bus, pilote) ; `--tout` pour tous les périphériques |
| `cds-probe info 5` | détails de `/dev/input/event5` : fabricant, connexion, boutons et axes annoncés |
| `cds-probe monitor 5` | événements en direct, reconnexion automatique |
| `cds-probe passive-check 5` | prouve que deux lecteurs reçoivent les mêmes événements (lecture partagée) |
| `cds-probe identify 5 --sortie manette.toml` | assistant : appuie sur chaque bouton pour l'identifier |
| `cds-probe gestures 5` | mode test des gestes : affiche les gestes reconnus, n'exécute rien |
| `cds-probe report --sortie rapport.txt` | rapport complet à me transmettre (sans numéro de série) |

`5` peut aussi s'écrire `event5` ou `/dev/input/event5`. Options de `gestures` : `--double CODE`, `--simple CODE`, `--combo MOD+CODE`, `--urgence A+B`, `--delai MS`.

## Tests automatiques

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Ils vérifient le moteur de gestes, le décodage evdev, la configuration, le client Hyprland (avec un faux serveur) et le garde-fou contre la capture. Ils ne remplacent pas les tests sur ta machine : voir [docs/TESTS-ETAPE-3.md](docs/TESTS-ETAPE-3.md).

## Organisation

```text
crates/gestures/   moteur de gestes et adaptateur evdev, sans dépendance système
crates/input/      lecture passive evdev, surveillance des branchements (Linux)
crates/config/     configuration TOML validée
crates/wm/         pilotage de Hyprland (socket officiel)
crates/daemon/     service cds-daemon
crates/probe/      diagnostic cds-probe
packaging/         unité systemd
docs/              fiches de tests, résultats réels, plans
```
