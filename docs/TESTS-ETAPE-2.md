# Fiche de tests — étape 2 (Omarchy / Hyprland)

Coche chaque case seulement après avoir fait le test. Une case vide signifie « non exécuté », jamais « réussi ».
Dans les commandes, remplace **N** et **M** par le numéro affiché par `cds-probe list` (par exemple `20` pour `event20`).
Rien dans cette étape n'exécute d'action : aucun bureau ne change, aucune fenêtre ne prend le focus.

## 0. Tests automatiques (déjà exécutés dans mon environnement)

```bash
cargo test --workspace
```

Attendu : `test result: ok` sur chaque ligne, 0 `FAILED`.

- [ ] Exécuté sur ta machine, tout est `ok`

## 1. Xbox Series X en USB filaire

Branche la manette, puis :

```bash
cds-probe list
```

- [ ] 1.1 Une ligne `manette` apparaît avec `045e:0b12`, bus `USB`, pilote `xpad`. Note son nœud (ex. `event5`) : on l'appelle **N** ci-dessous.
- [ ] 1.2 `cds-probe info N` affiche `Lisible : oui` et `Marquée joystick : oui`.

```bash
cds-probe identify N --sortie xbox.toml
```

- [ ] 1.3 Chaque bouton est reconnu : A, B, X, Y, LB, RB, LT, RT, View, Menu, Xbox, Share, L3, R3, croix. Attendu (à confirmer) : LT = `ABS_Z+`, RT = `ABS_RZ+`, L3 = `BTN_THUMBL`, R3 = `BTN_THUMBR`, Share = `KEY_RECORD`.
- [ ] 1.4 Aucun message « Même code que… ».

```bash
cds-probe passive-check N
```

Appuie sur plusieurs boutons pendant 15 secondes.

- [ ] 1.5 Le verdict commence par `RÉUSSI`.

```bash
cds-probe gestures N
```

- [ ] 1.6 Double clic rapide sur R3 → une ligne `RECONNU  Double clic BTN_THUMBR`.
- [ ] 1.7 Double clic rapide sur L3 → `RECONNU  Double clic BTN_THUMBL`.
- [ ] 1.8 Un seul clic sur R3 → **rien** ne s'affiche.
- [ ] 1.9 R3 maintenu 2 secondes puis relâché → **rien** ne s'affiche.
- [ ] 1.10 View maintenu puis R3 → `RECONNU  … maintenu + BTN_THUMBR`.
- [ ] 1.11 Share → `RECONNU  Simple clic KEY_RECORD`.
- [ ] 1.12 View + Menu maintenus 3 secondes → `URGENCE  raccourcis DÉSACTIVÉS` ; un double clic R3 donne alors `IGNORÉ`. Refaire l'urgence → `RÉACTIVÉS`.
- [ ] 1.13 Débranche le câble pendant `gestures` → `Manette déconnectée` ; rebranche → `Manette reconnectée` ; le double clic R3 fonctionne de nouveau.

## 2. Mamba avec dongle 2,4 GHz

Branche le dongle, allume la manette, puis :

```bash
cds-probe list --tout
cds-probe report --sortie rapport-mamba.txt
```

- [ ] 2.1 Le dongle apparaît. Note son VID:PID, son pilote et son nœud **M**. S'il crée plusieurs nœuds, note-les tous.
- [ ] 2.2 `rapport-mamba.txt` est créé. **Envoie-le-moi** : c'est ce qui identifiera la Mamba sans supposition.

```bash
cds-probe identify M --sortie mamba.toml
```

- [ ] 2.3 Note les boutons reconnus et les éventuels messages « Même code que… » (palettes réattribuées).
- [ ] 2.4 Si la manette a des palettes ou des boutons en plus, appuie dessus à l'étape « Supplémentaire ». Note s'ils produisent un code distinct.
- [ ] 2.5 **Envoie-moi `mamba.toml`.**

```bash
cds-probe passive-check M
cds-probe gestures M
```

- [ ] 2.6 `passive-check` : verdict `RÉUSSI`.
- [ ] 2.7 Double clic R3 → `RECONNU` (si la Mamba annonce `BTN_THUMBR` ; sinon utilise `--double` avec le code trouvé à l'étape 2.3).
- [ ] 2.8 Retire le dongle pendant `gestures` → `Manette déconnectée` ; remets-le → `Manette reconnectée`.
- [ ] 2.9 Éteins seulement la manette (dongle branché) et note ce qui s'affiche : certains dongles restent présents même manette éteinte.

## 3. Avec un jeu (les deux manettes, l'une après l'autre)

Lance le jeu (par exemple A Way Out). Dans un terminal à côté :

```bash
cds-probe gestures N
```

- [ ] 3.1 Le jeu répond normalement à tous les boutons, joysticks et gâchettes pendant au moins 10 minutes.
- [ ] 3.2 Les doubles clics R3/L3 s'affichent dans le terminal. Le jeu reçoit aussi ces clics (c'est attendu : lecture passive).
- [ ] 3.3 Aucune saccade ni baisse d'images par seconde visible. Optionnel : `top -p $(pgrep cds-probe)` montre un CPU proche de 0 %.
- [ ] 3.4 `cds-probe passive-check N` pendant que le jeu tourne : `RÉUSSI`, et le jeu (ou Steam) figure dans « Autres programmes qui ont aussi ouvert cette manette ».
- [ ] 3.5 Ferme brutalement `cds-probe` (`pkill -9 cds-probe`) en pleine partie : le jeu continue sans interruption.

Note sur Steam Input : s'il est actif pour le jeu, `cds-probe list` montre en plus une manette VIRTUELLE. Le jeu lit alors la manette virtuelle de Steam, et Steam lit la vraie. Note-le dans tes résultats.

## 4. Les deux manettes branchées ensemble

- [ ] 4.1 `cds-probe list` montre deux manettes distinctes (VID:PID différents ou ports USB différents).
- [ ] 4.2 `cds-probe gestures N` ne réagit qu'à la Xbox ; `cds-probe gestures M` ne réagit qu'à la Mamba.

## 5. Permissions

- [ ] 5.1 Toutes les commandes ci-dessus fonctionnent **sans** `sudo`. Si l'une affiche « permission refusée », envoie-moi la sortie de `cds-probe info N`.

## Ce que je te demande de m'envoyer

1. `rapport-mamba.txt` et `mamba.toml` (étape 2).
2. `xbox.toml` (étape 1).
3. La liste des cases cochées, et la sortie exacte de tout test qui n'a pas donné le résultat attendu.
