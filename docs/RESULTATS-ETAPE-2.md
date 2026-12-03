# Résultats réels — étape 2 (Omarchy / Hyprland)

Seuls figurent ici les tests exécutés sur la machine réelle, avec la sortie obtenue. « Non exécuté » ne veut pas dire « réussi ».

Machine : Omarchy, Rust 1.95, `cds-probe` 0.2.0. Date : 3 décembre 2026.

## Tests automatiques

| Test | Résultat |
| --- | --- |
| `cargo test --workspace` | réussi : 87 tests, 0 échec |

## Manettes identifiées

| | Xbox Series X (filaire) | Mamba (dongle 2,4 GHz) |
| --- | --- | --- |
| Nœud lors du test | `event20` | `event19` |
| VID:PID | 045e:0b12 | 045e:028e (imite une manette Xbox 360) |
| Nom annoncé | Microsoft Xbox Series S\|X Controller | Microsoft X-Box 360 pad |
| Fabricant / produit USB | non relevé | ZhiXu / Controller |
| Pilote | xpad | xpad |
| Connexion | USB | USB (dongle), port 1-1.3, 12 Mbit/s |
| Mode | Xbox One / Series (GIP) | XInput (Xbox 360) |
| Accès sans sudo | non relevé | oui (uaccess) |

### Mamba : boutons réellement exposés

Source : `cds-probe identify 19` et `cds-probe info 19`.

| Bouton | Code |
| --- | --- |
| A, B, X, Y | BTN_SOUTH, BTN_EAST, BTN_NORTH, BTN_WEST |
| LB, RB | BTN_TL, BTN_TR |
| LT, RT | ABS_Z+, ABS_RZ+ (0 à 255) |
| View, Menu | BTN_SELECT, BTN_START |
| Home | BTN_MODE |
| L3, R3 | BTN_THUMBL, BTN_THUMBR |
| Croix | ABS_HAT0X, ABS_HAT0Y |
| Share | **absent** : le mode Xbox 360 n'en a pas |
| Palettes arrière | **aucun événement distinct** |
| Bouton central supplémentaire | **aucun événement** |

## Tests manuels

| Test | Xbox Series X | Mamba |
| --- | --- | --- |
| Détection automatique (`list`) | réussi | réussi |
| Les deux branchées en même temps, distinguées | réussi (PID 0b12 contre 028e) | réussi |
| Identification des boutons (`identify`) | non exécuté | réussi (voir tableau) |
| Double clic R3 (`gestures`) | réussi : 4 reconnaissances | réussi : 8 reconnaissances |
| Simple clic R3 sans effet | non relevé | non relevé |
| View maintenu + R3 | non relevé | non relevé |
| Double clic L3 | non relevé | non relevé |
| Share | non relevé | sans objet |
| Combinaison d'urgence | non exécuté | non exécuté |
| Lecture passive (`passive-check`) | réussi : 1196 événements identiques, 38 appuis | non exécuté |
| Débranchement et reconnexion | non exécuté | non exécuté |
| Avec un jeu lancé | non exécuté | non exécuté |
| Arrêt brutal en pleine partie | non exécuté | non exécuté |
