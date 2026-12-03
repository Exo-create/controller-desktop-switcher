# Version Windows — conception

Décisions de l'utilisateur (validées plus tôt) : Windows 11 avant 24H2, **focus des applications
uniquement** (pas de bureaux virtuels : aucune API publique), fiabilité avant tout ; « Fais la
version windows maintenant ».

## Objectifs

- Mêmes raccourcis manette que sous Linux : afficher une application, revenir au jeu.
- Même interface `cds`, même fichier de configuration (noms de boutons identiques).
- Ne jamais déranger le jeu : lecture passive, aucune injection, aucun crochet global.

Non-objectifs : bureaux virtuels, manettes non XInput (DualSense…) dans cette version.

## Faits vérifiés (recherche) et conséquences

- `XInputGetState` se lit depuis une application sans focus selon plusieurs retours ; mais la
  documentation de `XInputEnable` dit que, depuis Windows 10, le système active/désactive
  l'entrée selon le focus de la fenêtre. **Non garanti pour un processus d'arrière-plan** :
  `cds-probe background-check` le vérifie sur le PC ; repli prévu : Raw Input HID
  (`RIDEV_INPUTSINK`, lecture seule) si XInput renvoie des valeurs neutres en arrière-plan.
- `SetForegroundWindow` n'est autorisé qu'à certaines conditions (processus au premier plan,
  dernier à avoir reçu une entrée…). Stratégie par étapes, chacune vérifiée par
  `GetForegroundWindow`, arrêt à la première qui marche, méthode journalisée :
  1. restaurer si réduite + `SetForegroundWindow` ;
  2. `AttachThreadInput` avec le fil du premier plan (sauf fenêtre bloquée, `IsHungAppWindow`),
     `SetForegroundWindow` + `BringWindowToTop`, détachement immédiat ;
  3. `SwitchToThisWindow`.
  Interdits (garde `no_grab`) : `SendInput`, `keybd_event`, `SetWindowsHookEx`, `BlockInput`,
  modification du délai de verrouillage (`SPI_SETFOREGROUNDLOCKTIMEOUT`), `XInputSetState`.
- Steam Input peut créer une manette XInput virtuelle en double : réglage `controllers.only`
  (emplacements XInput) et avertissement dans `cds`.
- Jeux en plein écran exclusif : passer à une autre fenêtre les réduit (comportement Windows) ;
  conseiller le mode fenêtré sans bordure.

## Conception

- `input::windows` : XInput (4 emplacements) interrogé toutes les 8 ms, différences converties
  en événements de type evdev avec **les mêmes codes que Linux** (BTN_SOUTH, BTN_THUMBR,
  ABS_Z/ABS_RZ pour les gâchettes, BTN_DPAD_*), puis l'`EvdevAdapter` et le moteur existants.
- `wm` : trait `Desktop` (fenêtres, fenêtre active, focus, lancement, bureau précédent) ;
  `Focuser` générique. Hyprland et Windows l'implémentent ; décisions `plan_focus` /
  `plan_back` inchangées. Sous Windows : « class » = nom de l'exécutable sans `.exe`
  (`Discord`), « initialClass » = classe de fenêtre ; plein écran = fenêtre couvrant l'écran.
- `cds-daemon` (Windows) : sans console (`windows_subsystem`), rattachée à la console parente
  pour les commandes ; une instance (mutex nommé) ; arrêt propre par événement nommé ; journal
  `%LOCALAPPDATA%\controller-desktop-switcher\cds-daemon.log` (rotation 1 Mo) ; démarrage avec
  Windows par la clé `HKCU\…\Run` ; commandes `check`, `action`, `start`, `stop`, `autostart on|off`.
- `cds` (Windows) : même interface ; service = processus `cds-daemon` (démarrer active aussi le
  démarrage avec Windows, arrêter le désactive) ; journal lu depuis le fichier ; actions de
  bureau masquées ; fenêtres ouvertes par `EnumWindows`.
- Configuration : `%APPDATA%\controller-desktop-switcher\config.toml`. Raccourci par défaut sous
  Windows : double clic R3 → retour au jeu.
- Construction et tests Windows : GitHub Actions (`windows-latest`) — `cargo test`, `clippy`,
  archive zip des trois exécutables. Pas de construction Windows possible dans l'environnement
  de développement (cible Rust non téléchargeable).

## Laissé au constructeur

Noms exacts, découpage des fichiers, textes ; repli Raw Input seulement si le test réel l'exige.
