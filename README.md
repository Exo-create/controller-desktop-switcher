# Controller Desktop Switcher

Changer de bureau virtuel et donner le focus à une application avec la manette, sans jamais perturber le jeu.

**État : étape 2 sur 6.** Ce dépôt contient le diagnostic des manettes (`cds-probe`) et le moteur de reconnaissance des gestes. **Aucune action n'est encore exécutée** : pas de changement de bureau, pas de focus. Ce sera l'étape 3.

Analyse technique et décisions : [document d'architecture](https://claude.ai/artifact/TigVWYcDSShCf4Fv3jU4B8).

## Principes de sécurité (vérifiés par le code)

- La manette est ouverte **en lecture seule**. Le noyau le confirme à chaque ouverture (`fcntl`), sinon le programme s'arrête.
- **Jamais de capture exclusive**, jamais d'écriture vers la manette, jamais de manette virtuelle. Le test `crates/input/tests/no_grab.rs` échoue si l'une de ces opérations apparaît dans le code.
- Aucune attente active : le programme dort tant qu'aucun événement n'arrive.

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

## Commandes

| Commande | Rôle |
| --- | --- |
| `cds-probe list` | manettes détectées (nœud, VID:PID, bus, pilote) ; `--tout` pour tous les périphériques |
| `cds-probe info 5` | détails de `/dev/input/event5` : fabricant, connexion, boutons et axes annoncés |
| `cds-probe monitor 5` | événements en direct, reconnexion automatique |
| `cds-probe passive-check 5` | prouve que deux lecteurs reçoivent les mêmes événements (lecture partagée) |
| `cds-probe identify 5 --sortie manette.toml` | assistant : appuie sur chaque bouton pour l'identifier |
| `cds-probe gestures 5` | mode test des gestes : affiche les gestes reconnus, n'exécute rien |
| `cds-probe report --sortie rapport.txt` | rapport complet à me transmettre (sans numéro de série) |

`5` peut aussi s'écrire `event5` ou `/dev/input/event5`.

### Options de `gestures`

```bash
cds-probe gestures 5                                   # raccourcis de test par défaut
cds-probe gestures 5 --double BTN_THUMBR --delai 350   # double clic R3, délai 350 ms
cds-probe gestures 5 --combo BTN_SELECT+BTN_THUMBR     # View maintenu + R3
cds-probe gestures 5 --double ABS_RZ                   # double appui sur une gâchette
cds-probe gestures 5 --urgence BTN_SELECT+BTN_START    # combinaison d'urgence
```

Les codes viennent de `cds-probe info` ou `cds-probe identify`.

## Tests automatiques

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Ils vérifient le moteur de gestes, le décodage evdev et le garde-fou contre la capture. Ils ne remplacent pas les tests sur ta machine : voir [docs/TESTS-ETAPE-2.md](docs/TESTS-ETAPE-2.md).

## Organisation

```text
crates/gestures/   moteur de gestes, sans dépendance système
crates/input/      lecture passive evdev (Linux)
crates/probe/      binaire cds-probe
docs/              fiche de tests, plans
```
