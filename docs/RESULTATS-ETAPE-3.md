# Résultats réels — étape 3 (Omarchy / Hyprland)

Seuls figurent ici les tests exécutés sur la machine réelle. « Non exécuté » ne veut pas dire « réussi ».

Machine : Omarchy, Hyprland **v0.56.2**, `cds-daemon` 0.3.0. Date : 3 décembre 2026.

## Environnement relevé par `cds-daemon check`

| Élément | Valeur |
| --- | --- |
| Session | Wayland, Hyprland signalé par la variable d'environnement |
| Socket | `$XDG_RUNTIME_DIR/hypr/<instance>/.socket.sock` trouvé |
| Syntaxe `dispatch` qui fonctionne | **Lua (0.55+)** |
| Bureaux existants | 21, 22, 23, 31 (numérotation par écran probable : plusieurs écrans) |

## Tests

| Test | Résultat |
| --- | --- |
| `check` : configuration créée en mode test | réussi |
| `check` : Hyprland, version et bureaux détectés | réussi |
| `action bureau_suivant` sur le vrai Hyprland | réussi : 23 → 31, 22 → 31, 22 → 23 |
| Service en mode test, Xbox Series X : double clic R3 / L3 | réussi : reconnus, rien d'exécuté |
| Service en mode test, Mamba : double clic R3 / L3 | réussi : reconnus, rien d'exécuté |
| Mamba : Share signalé indisponible | réussi |
| Manette apparue pendant que le service tourne (Mamba à 5,4 s) | réussi : suivie automatiquement |
| Temps de repos entre deux actions (800 ms) | réussi : `[IGNORÉ] … temps de repos` |
| Service en mode actif avec la manette | non exécuté |
| Share (Xbox) | non exécuté |
| Combinaison d'urgence | non exécuté |
| Débranchement pendant le service (`manette perdue`) | non exécuté |
| Deuxième instance refusée | non exécuté |
| Avec un jeu lancé | non exécuté |
| Démarrage automatique (systemd) | non exécuté |

## Observation

`bureau_suivant` utilise `e+1` (bureau ouvert suivant, tous écrans confondus) : depuis 22 ou 23, il est passé au bureau 31, qui est probablement sur un autre écran. Un réglage « même écran » est à discuter.
