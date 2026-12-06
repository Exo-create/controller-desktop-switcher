# Controller Desktop Switcher — français.
# Mêmes clés que en.ftl (un test le vérifie). Les noms des boutons de manette
# (R3, View, Menu, D-pad…) ne se traduisent pas : ils sont écrits sur la manette.

## Tests
test-plural = { $n ->
    [one] { $n } raccourci
   *[other] { $n } raccourcis
}

## Onglets
tab-dashboard = Tableau de bord
tab-shortcuts = Raccourcis
tab-apps = Apps
tab-settings = Réglages

## Réglages
section-interface = Interface
section-general = Général
section-controller = Manette
section-emergency = Arrêt d'urgence
section-behavior = Comportement
section-linux = Linux (Hyprland)
section-windows = Windows
section-about = À propos
setting-language = Langue
setting-colors = Couleurs
setting-look = Apparence
setting-mouse = Souris
setting-terminal-theme = Thème du terminal
setting-autosave = Enregistrement auto
setting-updates = Mises à jour auto
setting-double-click = Vitesse du double appui
setting-emergency = Durée d'appui
setting-emergency-enabled = Activé
setting-emergency-buttons = Boutons
setting-emergency-notify = Notification
setting-cooldown = Pause entre deux actions
setting-rate-limit = Limite de sécurité
setting-workspaces = Changement de bureau
setting-steam-copies = Manettes virtuelles Steam
setting-controller-input = Lecture de la manette
setting-focus-assist = Aide au premier plan
setting-about = Version et aide
setting-language-summary = Langue de cds.
setting-colors-summary = Couleurs de cds, adaptées à votre terminal.
setting-look-summary = Comment cds dessine ses cadres et ses symboles.
setting-mouse-summary = Cliquer, double-cliquer et faire défiler dans cds.
setting-terminal-theme-summary = Prendre les couleurs du thème du terminal au lieu de celles de cds.
setting-autosave-summary = Enregistre et applique vos changements sans appuyer sur s.
setting-updates-summary = Cherche les nouvelles versions et les installe selon votre choix.
setting-double-click-summary = Pause maximale entre les deux appuis d'un double appui.
setting-emergency-summary = Durée d'appui sur les deux boutons pour couper ou rétablir tous les raccourcis.
setting-emergency-enabled-summary = Une combinaison de boutons qui coupe tous les raccourcis de la manette, puis les rétablit.
setting-emergency-buttons-summary = Les deux boutons à maintenir ensemble.
setting-emergency-notify-summary = Afficher une notification quand les raccourcis sont coupés ou rétablis.
setting-cooldown-summary = Délai minimal entre deux actions : une rafale d'appuis n'agit qu'une fois.
setting-rate-limit-summary = Les raccourcis se mettent en pause au-delà de ce nombre d'actions par minute.
setting-workspaces-summary = Les bureaux parcourus par « suivant » et « précédent ».
setting-steam-copies-summary = Que faire des copies de votre manette créées par Steam Input.
setting-controller-input-summary = Comment cds lit votre manette.
setting-focus-assist-summary = Aide quand Windows refuse de mettre une app au premier plan.
setting-about-summary = Version, système, mises à jour, documentation et diagnostic.
setting-language-more = Auto suit la langue du système ; l'anglais est utilisé si elle n'est pas disponible.
setting-colors-more = Auto demande au terminal si son fond est clair ou sombre. Si les couleurs semblent fausses, choisissez Sombre ou Clair.
setting-look-more = Arrondi demande une police Nerd Font. Si vous voyez des carrés ou des points d'interrogation, choisissez Carré ou ASCII.
setting-mouse-more = Souris activée : la plupart des terminaux sélectionnent encore le texte si vous maintenez Maj.
setting-terminal-theme-more = Activé : cds s'accorde à votre terminal (thème Omarchy…). Certains thèmes rendent les états peu lisibles ; désactivez-le alors.
setting-autosave-more = Jamais au milieu d'un formulaire, d'une question ou d'un réglage en cours. Quitter enregistre d'abord.
setting-updates-more = Nouvelle version = nouveau commit sur main, récupéré par git dans votre clone. Vérifier : cds update --check.
setting-double-click-more = Augmentez si des doubles appuis sont manqués ; baissez si un appui simple sur le même bouton paraît lent.
setting-emergency-more = Assez long pour ne pas arriver par accident en jeu.
setting-emergency-enabled-more = Pratique si un raccourci gêne un jeu : maintenez le combo, jouez, maintenez-le à nouveau.
setting-emergency-buttons-more = Deux boutons que vos jeux maintiennent rarement ensemble. « Autres boutons… » : appuyez sur ceux de votre choix.
setting-emergency-notify-more = Linux : affichée par votre démon de notifications (notify-send ; Omarchy l'a). Windows : notification de la barre des tâches.
setting-cooldown-more = 0 supprime la pause.
setting-rate-limit-more = Protège d'un bouton bloqué ou d'une boucle. Maintenez le combo d'urgence pour rétablir les raccourcis.
setting-steam-copies-more = Steam Input copie votre manette ; lire les deux ferait agir chaque appui deux fois.
setting-controller-input-more = Pour tester : cds-probe background-check (ajoutez --rawinput pour essayer Raw Input).
setting-focus-assist-more = Elle s'attache brièvement à l'entrée de la fenêtre au premier plan, et n'agit pas si celle-ci ne répond pas.
choice-auto = Auto
choice-on = Oui
choice-off = Non
choice-language-auto = Suivre la langue du système.
choice-language-en = Interface en anglais.
choice-language-fr = Interface en français.
choice-colors-auto = Suit le terminal : fond clair ou sombre, nombre de couleurs.
choice-colors-dark = Sombre
choice-colors-dark-text = Couleurs prévues pour un fond sombre.
choice-colors-light = Clair
choice-colors-light-text = Couleurs prévues pour un fond clair.
choice-colors-terminal = Terminal
choice-colors-none = Aucune
choice-colors-none-text = Sans couleur : gras et vidéo inverse seulement.
choice-look-auto = Arrondi si la police du terminal le permet, carré sinon.
choice-look-rounded = Arrondi
choice-look-rounded-text = Coins et pastilles arrondis.
choice-look-square = Carré
choice-look-square-text = Coins droits ; marche avec la plupart des polices.
choice-look-ascii-text = Lettres et + - | seulement, pour les terminaux qui affichent des carrés.
choice-mouse-on = Cliquez onglets, lignes, valeurs et boutons ; la molette fait défiler.
choice-mouse-off = Clavier seul ; le terminal garde sa propre sélection de texte.
choice-terminal-theme-off = Les couleurs classiques de cds, lisibles avec tout thème.
choice-terminal-theme-on = Les 16 couleurs du thème de votre terminal.
choice-autosave-off = Les changements attendent que vous appuyiez sur s.
choice-autosave-on = Enregistré et appliqué 1 seconde après votre dernier changement.
choice-updates-off = Ne jamais installer de mise à jour automatiquement.
choice-updates-ask = Demander
choice-updates-ask-text = Demander avant d'installer chaque mise à jour.
choice-updates-auto-windows = Vérifier à l'ouverture de session et installer en silence, en arrière-plan.
choice-updates-auto-linux = Vérifier à l'ouverture de cds et installer (mot de passe parfois demandé).
choice-workspaces-monitor = Écran actuel
choice-workspaces-monitor-text = Seulement les bureaux de l'écran où vous êtes.
choice-workspaces-all = Tous les écrans
choice-workspaces-all-text = Tous les bureaux, sur tous les écrans.
choice-steam-ignore = Ignorer
choice-steam-ignore-text = Recommandé : un appui, une action.
choice-steam-use = Utiliser
choice-steam-use-text = Les lire aussi, seulement si votre vraie manette n'est pas vue.
choice-input-xinput = Manettes Xbox et compatibles. Recommandé.
choice-input-rawinput = PlayStation et autres manettes, ou si XInput échoue en arrière-plan.
choice-focus-off = Respecter la protection du premier plan de Windows. Recommandé.
choice-focus-on = La contourner quand l'app clignote seulement dans la barre des tâches.
unit-per-minute = { $n } par minute

## Interface : états, gestes, actions, barre du bas, messages, questions, aide
checking = vérification…
service-running = en marche
service-stopped = arrêté
service-failed = en échec (voir le journal ci-dessous)
service-starting = démarrage…
service-not-installed = pas installé (voir INSTALL.md)
service-unknown = inconnu ({ $detail })
gesture-single = appui simple
gesture-double = double appui
gesture-combo = combo (maintenir { $hold })
wizard-gesture-combo = combo (maintenir un autre bouton, puis celui-ci)
wizard-action-workspace-number = bureau numéro…
wizard-action-show-app = afficher une app…
action-next-workspace = bureau suivant
action-previous-workspace = bureau précédent
action-last-workspace = dernier bureau
action-workspace = bureau { $n }
action-show-app = afficher { $name }
action-show-missing-app = afficher une app (supprimée)
action-back-to-game = retour au jeu
action-open-cds = ouvrir Controller Desktop Switcher
if-focused-back-sentence = nouvel appui : retour au jeu
if-focused-stay-sentence = nouvel appui : reste sur l'app
hint-close-help = fermer l'aide
    .short = fermer
hint-choose = choisir
hint-confirm = valider
hint-cancel = annuler
hint-press-button = appuyez sur un bouton
    .short = appuyez
hint-type = saisir
hint-add = ajouter
hint-move = déplacer
hint-remove-selected = retirer la sélection
    .short = retirer
hint-remove-this-one = retirer celui-ci
    .short = retirer
hint-select = cocher
hint-select-none = tout décocher
hint-select-all = tout cocher
hint-change = changer
hint-done = terminé
hint-stop-service = arrêter le service
    .short = arrêter
hint-restart-service = redémarrer le service
    .short = redémarrer
hint-start-service = démarrer le service
    .short = démarrer
hint-disable = désactiver
hint-enable = activer
hint-delete = supprimer
hint-add-shortcut = ajouter un raccourci
    .short = raccourci
hint-add-app = ajouter une app
    .short = ajouter
hint-remove-shortcut = retirer le raccourci
    .short = retirer
hint-remove-shortcuts = retirer des raccourcis
    .short = retirer
hint-rename = renommer
hint-change-pressed-again = changer « nouvel appui »
    .short = nouvel appui
hint-change-if-closed = changer « si fermée »
    .short = si fermée
hint-delete-app = supprimer l'app
    .short = supprimer
    .short = masquer
hint-reset = réinitialiser
    .short = réinitialiser
hint-save = enregistrer
hint-tabs = onglets
hint-help = aide
hint-quit = quitter
notice-hold-must-differ = Le bouton à maintenir doit être différent : appuyez sur un autre.
notice-shortcut-disabled = « { $name } » désactivé : gardé, mais sans effet.
notice-cannot-enable = Impossible d'activer « { $name } » : « { $other } » l'utilise déjà. Désactivez-le d'abord.
notice-shortcut-enabled-app-off = « { $name } » activé, mais { $app } est désactivée : activez-la dans Apps.
notice-shortcut-enabled = « { $name } » activé.
notice-app-enabled = { $name } activée.
notice-app-disabled =
    { $n ->
        [0] { $name } désactivée.
        [one] { $name } désactivée : son raccourci est sans effet jusqu'à ce que vous la réactiviez.
       *[other] { $name } désactivée : ses { $n } raccourcis sont sans effet jusqu'à ce que vous la réactiviez.
    }
notice-gesture-taken = « { $gesture } » est déjà utilisé ({ $action }).
notice-emergency-combo = Ce combo est celui de l'arrêt d'urgence : choisissez d'autres boutons.
notice-shortcut-added = Raccourci ajouté.
notice-shortcut-added-shared = Raccourci ajouté. Attention : votre jeu reçoit aussi { $buttons }.
notice-cancelled = Annulé.
notice-no-app-yet = Aucune app pour l'instant : ajoutez-en une dans l'onglet Apps (ouvrez l'app, puis appuyez sur a).
notice-workspace-number = Saisissez un numéro de bureau de 1 à 99.
notice-app-added = { $name } ajoutée. Appuyez sur Entrée pour lui donner un raccourci manette.
notice-app-added-no-launch = { $name } ajoutée. Appuyez sur Entrée pour lui donner un raccourci (l : quoi lancer si elle est fermée, facultatif).
notice-name-empty = Le nom ne peut pas être vide.
notice-name-taken = « { $name } » est déjà utilisé par une autre app.
notice-renamed = Renommée.
notice-if-closed-changed = Ce qui se passe si elle est fermée a été changé.
notice-no-new-window = Aucune nouvelle fenêtre : ouvrez l'app (Discord, navigateur…), puis appuyez de nouveau sur a.
notice-app-is-disabled = Cette app est désactivée : appuyez d'abord sur e pour l'activer.
notice-if-focused = { $name } : { $what }.
notice-no-shortcut-to-remove = { $name } n'a aucun raccourci à retirer.
notice-capture-failed = Vos raccourcis n'ont pas pu être mis en pause ({ $detail }) : appuyer sur un de leurs boutons les déclenche aussi.
notice-shortcuts-removed =
    { $removed ->
        [one] Raccourci retiré
       *[other] { $removed } raccourcis retirés
    } : { $left ->
        [0] { $name } n'en a plus. Appuyez sur Entrée pour lui en donner un.
        [one] il en reste 1 à { $name }.
       *[other] il en reste { $left } à { $name }.
    }
conflict-duplicate-second = même geste que « { $other } », placé avant : celui-ci ne sert jamais
conflict-duplicate-first = « { $other } » utilise le même geste et ne sert jamais
conflict-emergency = utilise les boutons de l'arrêt d'urgence : choisissez-en d'autres
conflict-single-delayed = attend le délai du double appui avant d'agir, car « { $other } » existe
conflict-delays-single = « { $other } » attend le délai du double appui avant d'agir
question-delete-shortcut = Supprimer le raccourci « { $gesture } » → { $action } ?
question-delete-this-shortcut = Supprimer ce raccourci ?
question-delete-app =
    { $n ->
        [0] Supprimer { $name } ?
        [one] Supprimer { $name } et son raccourci ?
       *[other] Supprimer { $name } et ses { $n } raccourcis ?
    }
question-remove-one = Retirer le raccourci { $gesture } de { $name } ? { $name } reste dans vos apps.
question-remove-all = Retirer les { $n } raccourcis de { $name } ? { $name } reste dans vos apps.
question-reset-autosave = Revenir aux valeurs par défaut : les réglages seuls (vos apps et raccourcis restent), ou tout ? L'enregistrement auto enregistrera tout de suite.
question-reset = Revenir aux valeurs par défaut : les réglages seuls (vos apps et raccourcis restent), ou tout ? Rien n'est écrit avant d'enregistrer.
question-quit = Fermer la fenêtre de cds ?
notice-shortcut-deleted = « { $gesture } » supprimé.
notice-app-deleted =
    { $n ->
        [0] { $name } supprimée.
        [one] { $name } et son raccourci supprimés.
       *[other] { $name } et ses { $n } raccourcis supprimés.
    }
notice-nothing-removed = Rien n'a été retiré.
notice-reset-done = Tout est revenu aux valeurs par défaut.
notice-reset-settings-done = Réglages remis par défaut ; apps et raccourcis inchangés.
notice-reset-unsaved = Appuyez sur s pour enregistrer, ou q pour quitter sans enregistrer.
notice-nothing-changed = Rien n'a changé.
notice-nothing-deleted = Rien n'a été supprimé.
button-save-and-quit = Enregistrer et quitter
button-quit-without-saving = Quitter sans enregistrer
button-cancel = Annuler
button-reset-settings = Réglages seuls
button-reset-everything = Tout
button-quit = Quitter
button-yes = Oui
button-no = Non
notice-nothing-to-save = Rien à enregistrer.
notice-file-changed-unsaved = Le fichier de réglages a changé hors de cette fenêtre (autre fenêtre cds, ou cds config). Enregistrer ici remplacera ces changements.
notice-file-reloaded = Les réglages ont changé hors de cette fenêtre : rechargés.
notice-file-changed-error = Le fichier de réglages a changé hors de cette fenêtre et contient une erreur : { $error }
notice-not-saved = Non enregistré : { $error }
notice-saved = Enregistré.
notice-saved-not-installed = Enregistré, mais le service n'est pas installé : les réglages ne sont pas encore utilisés (voir INSTALL.md).
notice-saved-stopped = Enregistré. Le service est arrêté : appuyez sur t dans le tableau de bord pour le démarrer.
notice-saved-restarting = Enregistré. Redémarrage du service…
notice-saved-applied = Enregistré et appliqué : le service tourne avec vos réglages.
notice-saved-restart-failed = Enregistré, mais le service n'a pas pu redémarrer : { $error }
notice-stopping = Arrêt du service…
notice-stopped = Service arrêté.
notice-stop-failed = Impossible d'arrêter le service : { $error }
notice-starting = Démarrage du service…
notice-started = Service démarré.
notice-start-failed = Impossible de démarrer le service : { $error }
notice-restarting = Redémarrage du service…
notice-restarted = Service redémarré.
notice-restart-failed = Impossible de redémarrer le service : { $error }
help-dashboard-t = démarrer ou arrêter le service en arrière-plan
help-dashboard-r = redémarrer le service
help-dashboard-activity = Activité : ce que le service a fait de vos appuis, et les messages de cette fenêtre
help-shortcuts-a = ajouter un raccourci : appuyez sur le bouton de la manette, choisissez le geste, puis l'action
help-shortcuts-e = désactiver ou activer le raccourci choisi (gardé, mais sans effet quand il est désactivé)
help-shortcuts-d = supprimer le raccourci choisi (demande confirmation)
help-shortcuts-game = Le jeu reçoit aussi chaque appui : préférez des boutons que votre jeu n'utilise pas
help-apps-enter = donner un raccourci manette à l'app choisie (appuyez sur le bouton, choisissez le geste)
help-apps-a = ajouter une app : ouvrez-la d'abord, puis choisissez sa fenêtre
help-apps-x = retirer des raccourcis de l'app : un, plusieurs ou tous (l'app reste)
help-apps-n = renommer l'app choisie
help-apps-f = changer l'effet d'un nouvel appui sur le raccourci : retour au jeu, ou rester sur l'app
help-apps-l = changer ce qui se passe si l'app est fermée : la commande qui la lance (vide = rien)
help-apps-e = désactiver ou activer l'app : désactivée, ses raccourcis sont sans effet
help-apps-d = supprimer l'app et ses raccourcis (demande confirmation)
help-settings-up-down = choisir un réglage
help-settings-enter = le changer avec ←/→, puis Entrée
help-settings-plus-minus = le changer directement
help-settings-r = valeurs par défaut : réglages seuls, ou tout (demande confirmation)
help-s = enregistrer et appliquer
help-tabs = changer d'onglet
help-esc = fermer ce qui est ouvert ; sinon, demande s'il faut quitter
help-q = quitter tout de suite (demande seulement pour les changements non enregistrés) ; le service continue de tourner
help-mouse = Souris : cliquez un onglet, une ligne, une valeur ou un bouton ; le double clic ouvre ; la molette fait défiler

## Pages et fenêtres
key-enter = Entrée
key-esc = Échap
key-space = Espace
key-tab = Tab
key-controller = manette
badge-service-applying = ● SERVICE : APPLICATION…
badge-service-on = ● SERVICE ACTIF
badge-service-starting = ● SERVICE : DÉMARRAGE
badge-service-off = ○ SERVICE ARRÊTÉ
badge-service-failed = ✗ SERVICE EN ÉCHEC
badge-service-not-installed = ✗ SERVICE NON INSTALLÉ
badge-service-unknown = ? SERVICE
badge-editing = ● MODIFICATION EN COURS
badge-saving = ● ENREGISTREMENT…
badge-unsaved = ● NON ENREGISTRÉ (s)
badge-saved = ✓ ENREGISTRÉ
toast-dismiss = une touche pour fermer
status-service = Service
status-system = Système
status-hyprland = Hyprland
status-settings = Réglages
status-built-in-defaults = valeurs par défaut
panel-status = État
panel-your-shortcuts = Vos raccourcis
panel-controllers = Manettes
panel-activity = Activité
panel-last-buttons = Derniers boutons
panel-selected-shortcut = Raccourci choisi
panel-your-apps = Vos apps
panel-details = Détails
panel-how-it-works = Comment ça marche
dashboard-no-shortcut = Aucun raccourci pour l'instant : ajoutez-en un dans l'onglet Raccourcis.
dashboard-no-controller = Aucune manette branchée.
dashboard-no-activity = Rien pour le moment. Utilisez un raccourci sur votre manette : il apparaîtra ici.
dashboard-no-press = Appuyez sur un bouton de la manette…
linux-only = Linux seulement
state-on = actif
state-off = inactif
shortcuts-empty = Aucun raccourci pour l'instant. Appuyez sur `a` pour en ajouter un.
column-button = BOUTON
column-gesture = GESTE
column-action = ACTION
column-app = APP
column-shortcuts = RACCOURCIS
detail-state = État
detail-press = Appui
detail-does = Action
detail-game = Jeu
detail-conflicts = Conflits
detail-conflicts-none = aucun
detail-emergency = Urgence
detail-emergency-hold = maintenir
detail-emergency-for = pendant { $seconds } s : coupe / rétablit tous les raccourcis
detail-emergency-off = désactivé (Settings → Arrêt d'urgence)
detail-game-rarely = utilise rarement ce bouton
detail-game-also = reçoit aussi
detail-status = Statut
detail-window = Fenêtre
detail-window-class = classe « { $class } »
hint-to-disable = pour désactiver
hint-to-enable = pour activer
hint-to-add-one = pour en ajouter un
hint-to-change = pour changer
hint-to-set-command = pour choisir une commande
apps-empty = Aucune app pour l'instant.
apps-empty-how = Ouvrez Discord, votre navigateur… puis appuyez sur `a` et choisissez sa fenêtre.
apps-select-one = Choisissez une app pour voir ce que fait son raccourci.
apps-and-more = et { $n } de plus
apps-no-shortcut = pas encore de raccourci
how-step-1 = `1` Ouvrez l'app, appuyez sur `a` ici et choisissez sa fenêtre.
how-step-2 = `2` Choisissez-la, appuyez sur `Enter`, puis sur le bouton de manette voulu.
how-step-2-save = `s` pour enregistrer.
how-nothing-sent-windows = Rien n'est envoyé au jeu : Windows change seulement la fenêtre au premier plan.
how-nothing-sent-hyprland = Rien n'est envoyé au jeu : Hyprland change seulement la fenêtre au premier plan.
app-off-detail = désactivée : ses raccourcis sont sans effet
app-open = ouverte
app-not-open = fermée
app-none-yet = aucun pour l'instant
app-shortcuts-keys = `Enter` pour ajouter, `x` pour retirer
behavior-shortcut = Raccourci
behavior-brings-to-front = met { $name } au premier plan
behavior-back-to-game = retour au jeu
behavior-stays = reste sur l'app
behavior-pressed-again = Nouvel appui
behavior-if-closed = Si fermée
behavior-starts = lance { $command }
behavior-nothing-happens = rien ne se passe
setting-range = de { $min } à { $max }
setting-edit-keys = `←/→` changer   `Enter` terminé
setting-change-key = `Enter` changer
about-not-installed = pas installé par le script d'installation
about-system = Système
about-terminal = Terminal
about-installed = Installé
about-updates = Mises à jour
about-updates-value = { $mode } · vérifier : cds update --check
about-settings-file = Fichier de réglages
about-user-guide = Guide d'utilisation
about-diagnostics = Diagnostic
wizard-title = Ajouter un raccourci
wizard-gesture = Geste
wizard-button = Bouton
wizard-no-controller = Aucune manette branchée : branchez-en une, ou appuyez sur Échap.
wizard-press-button = Appuyez sur le bouton de la manette à utiliser.
wizard-paused = Vos raccourcis sont en pause pendant ce temps.
wizard-how-press = Comment appuyez-vous ?
wizard-combo-with = Combo avec
wizard-press-hold = Appuyez maintenant sur le bouton à MAINTENIR d'abord
wizard-hold-example = (par exemple View).
wizard-what = Que doit-il faire ?
wizard-workspace-number = Numéro de bureau (1-99)
wizard-which-app = Quelle app ?
form-pick-window = Choisissez la fenêtre de l'app à ajouter :
form-add-app-title = Ajouter une app
form-new-name = Nouveau nom pour { $name } :
form-launch-command = Commande qui lance { $name } quand elle est fermée
form-launch-empty = (vide = ne jamais la lancer)
form-rename-title = Renommer
form-remove-which = Quels raccourcis de { $name } voulez-vous retirer ?
form-remove-none-selected = Rien de coché : Entrée retire le raccourci surligné.
form-remove-selected = { $n } sur { $total } cochés : Entrée les retire. { $name } reste dans vos apps.
form-remove-title = Retirer des raccourcis
quit-service-keeps-running = Le service en arrière-plan continue : vos raccourcis manette marchent toujours.
quit-service-not-installed = Le service en arrière-plan n'est pas installé.
quit-service-stopped = Le service en arrière-plan est arrêté : les raccourcis sont sans effet tant qu'il ne tourne pas.
quit-unsaved = Vous avez des changements non enregistrés.
quit-saved-first = Vos derniers changements sont enregistrés avant.
dialog-reset-title = Réinitialiser
dialog-remove-title = Retirer le raccourci
dialog-delete-title = Supprimer
help-tab-title = Onglet { $tab }
help-title = Aide

## État, manettes, terminal, démarrage
age-just-now = à l'instant
age-seconds = il y a { $n } s
age-minutes = il y a { $n } min
notice-service-failed-to-start = Le service n'a pas démarré : voir le journal d'activité du tableau de bord.
notice-service-not-running-now = Le service ne tourne pas (actuellement : { $now }).
notice-service-not-stopped-now = Le service n'est pas arrêté (actuellement : { $now }).
controller-used = utilisée
controller-used-missing = utilisée · indisponible ici : { $buttons }
controller-ignored-virtual = ignorée : manette virtuelle (Steam Input…)
controller-ignored-permissions = ignorée : droits manquants (voir cds-probe info)
controller-ignored-only = ignorée : absente de [controllers] only
status-windows-summary = Windows · app au premier plan (pas de bureaux virtuels)
service-did-not-stop = le service ne s'est pas arrêté en 3 s
terminal-colors-24 = couleurs 24 bits
terminal-colors-256 = 256 couleurs
terminal-colors-16 = 16 couleurs
terminal-background-dark = fond sombre
terminal-background-light = fond clair
terminal-background-unknown = fond inconnu (sombre supposé)
error-no-config-folder = dossier de configuration introuvable (HOME ou APPDATA non défini)
notice-settings-error = Votre fichier de réglages contient une erreur : les valeurs par défaut sont affichées ({ $error }). Enregistrer le remplace ; l'ancien est gardé en .bak.
notice-startup-service-stopped = Le service ne tourne pas : votre manette ne fait rien pour l'instant. Appuyez sur t dans le tableau de bord pour le démarrer.
notice-startup-not-installed = Le service en arrière-plan n'est pas installé : voir INSTALL.md.

## Ligne de commande
cli-about = Controller Desktop Switcher : afficher vos apps, revenir au jeu (et changer de bureau Hyprland) avec votre manette.
cli-long-about =
    Controller Desktop Switcher : afficher vos apps, revenir au jeu (et changer de bureau Hyprland) avec votre manette de jeu.

    Lancez cds sans commande pour ouvrir la fenêtre des réglages. Le service en arrière-plan écoute vos manettes sans jamais les intercepter : le jeu reçoit chaque appui.
cli-heading-commands = Commandes
cli-flag-help = Afficher l'aide
cli-flag-version = Afficher la version
cli-examples-heading = Exemples :
cli-examples-linux =
    cds                          ouvrir la fenêtre des réglages
    cds status                   le service tourne-t-il ? quelles manettes ?
    cds action next_workspace    tester un changement de bureau sans la manette
    cds action focus_app Discord  mettre Discord au premier plan maintenant
    cds logs -f                  suivre ce que fait le service
    cds update                   installer la dernière version (mot de passe demandé une fois)
    cds config updates ask       être prévenu des nouvelles versions à l'ouverture de cds
cli-examples-windows =
    cds                          ouvrir la fenêtre des réglages
    cds status                   le service tourne-t-il ? quelles manettes ?
    cds action focus_app Discord  mettre Discord au premier plan maintenant
    cds update                   installer la dernière version
    cds config updates auto      mettre à jour à chaque ouverture de session (en silence)
    cds report -o report.txt     rapport de diagnostic à partager
cli-examples-footer-linux =
    Autocomplétion installée pour bash, zsh et fish par le paquet.
    Plus d'aide : cds help <commande>  ·  /usr/share/doc/controller-desktop-switcher/USER_GUIDE.md
cli-examples-footer-windows =
    Autocomplétion (PowerShell) :  cds completions powershell | Out-String | Invoke-Expression
    Plus d'aide : cds help <commande>  ·  docs\USER_GUIDE.md
cli-cmd-ui = Ouvrir la fenêtre des réglages (comme cds sans commande)
cli-cmd-status = Voir le service, les manettes, les raccourcis et la configuration en un coup d'œil
cli-cmd-start = Démarrer le service en arrière-plan
cli-cmd-stop = Arrêter le service en arrière-plan
cli-cmd-restart = Redémarrer le service (applique une configuration modifiée à la main)
cli-cmd-check = Vérifier ce qui est détecté : bureau, manettes, raccourcis, apps (n'exécute rien)
cli-cmd-action = Lancer une action maintenant, sans la manette
cli-cmd-logs = Voir ce que le service a fait (gestes reconnus, actions, erreurs)
cli-cmd-update = Chercher une nouvelle version et l'installer
cli-cmd-config = Configuration : où elle est, l'afficher, la réinitialiser, mises à jour auto
cli-cmd-report = Écrire un rapport de diagnostic à partager en cas de problème (sans numéros de série ni titres de fenêtres)
cli-cmd-completions = Afficher le script d'autocomplétion pour un shell
cli-arg-action = Action à lancer (Tab les liste)
cli-arg-action-value = Nom de l'app pour focus_app, numéro pour workspace
cli-arg-logs-follow = Continuer à afficher les nouvelles lignes (Ctrl+C pour arrêter)
cli-arg-logs-lines = Nombre de lignes à afficher
cli-arg-update-check = Dire seulement si une nouvelle version existe
cli-arg-update-yes = Ne pas demander avant d'installer
cli-arg-report-output = Écrire le rapport dans ce fichier au lieu de l'écran
cli-arg-completions-shell = Shell pour lequel afficher le script
cli-config-path = Afficher le chemin du fichier de configuration
cli-config-show = Afficher la configuration utilisée
cli-config-reset = Tout remettre par défaut (une copie .bak de votre fichier est gardée)
cli-arg-config-reset-yes = Ne pas demander de confirmation
cli-config-updates = Mode des mises à jour : afficher, ou choisir off, ask ou auto
cli-arg-config-updates-mode = off, ask ou auto (rien : afficher le choix actuel)
cli-update-choice-off = Ne jamais chercher de mise à jour
cli-update-choice-ask = À chaque ouverture de cds, chercher et demander avant d'installer
cli-update-choice-auto = Windows : à l'ouverture de session, en arrière-plan, en silence. Linux : à l'ouverture de cds, sans demander
cli-updates-off = désactivées
cli-updates-ask = demander à l'ouverture de cds
cli-updates-auto-windows = automatiques (à l'ouverture de session, en arrière-plan, en silence)
cli-updates-auto-linux = automatiques (à l'ouverture de cds, sans question ; pacman demande votre mot de passe)
cli-action-focus-app = mettre une app au premier plan (ou la lancer)
cli-action-last-workspace = le bureau où vous étiez avant
cli-action-workspace = bureau numéro N
cli-actions-heading = Actions :
cli-actions-apps-note = Les apps sont les noms de l'onglet Apps de cds (Tab les complète).
cli-update-help-windows =
    Demande à git le dernier commit de main (dans votre clone, avec votre accès git habituel), puis lance
    install.ps1 depuis votre clone : git pull, compilation, installation pour votre utilisateur (sans droits administrateur).
cli-update-help-linux =
    Demande à git le dernier commit de main (dans votre clone, avec votre accès git habituel), puis lance ./install.sh
    depuis votre clone : git pull, compilation, installation du paquet (mot de passe demandé une fois).
cli-prompt-default-yes = [O/n]
cli-prompt-default-no = [o/N]
cli-config-error =
    { $error }
    Corrigez le fichier, ou repartez de zéro avec : cds config reset
cli-cannot-run = impossible de lancer { $program } : { $error }
cli-service-failed = en échec
cli-service-not-installed = pas installé
cli-see-install = voir INSTALL.md
cli-row-desktop = Bureau
cli-none-connected = aucune branchée
cli-shortcuts-count =
    { $off ->
        [0] { $active } actifs
       *[other] { $active } actifs, { $off } désactivés
    }
cli-no-apps = aucune (onglet Apps de cds)
cli-row-config = Config
cli-config-not-written = pas encore écrite : valeurs par défaut
cli-row-note = Note
cli-error-not-installed = le service n'est pas installé (voir INSTALL.md).
cli-no-log-yet = pas encore de journal ({ $path }) : { $error }
cli-looking-for-update = Recherche d'une nouvelle version…
cli-up-to-date = À jour
cli-update-available = Nouvelle version disponible :
cli-install-with = L'installer avec : cds update
cli-install-now = L'installer maintenant ?
cli-install-now-password = L'installer maintenant ? (votre mot de passe est demandé une fois)
cli-not-installed = Non installée.
cli-updating-from = Mise à jour depuis { $dir }
cli-updated = Mis à jour.
cli-config-defaults-used = { $path } n'existe pas encore : ces valeurs par défaut sont utilisées.
cli-reset-question = Remettre TOUS les réglages, apps et raccourcis par défaut ?
cli-defaults-written = Valeurs par défaut écrites dans
cli-previous-kept = Votre ancien fichier est gardé : { $path }
cli-restarted-new-config = Service redémarré avec la nouvelle configuration.
cli-looking-before-open = Recherche d'une nouvelle version avant d'ouvrir cds…
cli-updated-reopening = Mis à jour. Ouverture de la nouvelle version…
cli-update-failed = La mise à jour a échoué :
cli-open-anyway = Appuyez sur Entrée pour ouvrir cds quand même.
cli-cannot-reopen = impossible d'ouvrir le nouveau cds : { $error }
cli-error-prefix = erreur :
cli-complete-app = app de votre configuration

## À propos
about-guide-in-repo = docs/USER_GUIDE.md dans le dépôt

## Canal des mises à jour
setting-update-channel = Canal des mises à jour
setting-update-channel-summary = Quelles versions les mises à jour installent.
setting-update-channel-more = Les releases sont les versions publiées (vX.Y.Z). Une mise à jour ne revient jamais en arrière. Une fois : cds update --dev.
choice-channel-stable = Releases
choice-channel-stable-text = Versions publiées seulement. Recommandé.
choice-channel-dev = Développement
choice-channel-dev-text = Chaque nouveau commit de main : plus récent, moins testé.
cli-arg-update-dev = Version de développement : le dernier commit de main au lieu de la dernière release (cette fois seulement)
cli-config-channel = Ce que suivent les mises à jour : les releases (stable) ou chaque commit de main (dev)
cli-arg-config-channel = stable ou dev (rien : afficher le choix actuel)
cli-channel-stable = releases (versions publiées)
cli-channel-dev = développement (chaque commit de main)
cli-looking-for-dev = Recherche d'une nouvelle version de développement (main)…
cli-no-release = Aucune release n'est encore publiée : vous gardez { $current }. Version de développement : cds update --dev

# Arrêt d'urgence (Settings)
choice-emergency-on = Maintenir le combo coupe ou rétablit tous les raccourcis.
choice-emergency-off = Pas de combo : les raccourcis restent actifs, les boutons libres.
choice-emergency-view-menu = Les deux petits boutons du milieu (par défaut).
choice-emergency-sticks = Appuyer sur les deux sticks.
choice-emergency-bumpers = Les deux gâchettes hautes.
choice-emergency-other = Autres boutons…
choice-emergency-other-text = Appuyez sur les deux boutons voulus sur la manette.
choice-emergency-notify-on = Une notification confirme chaque changement.
choice-emergency-notify-off = Pas de notification ; le changement est dans le journal.

# Console intégrée
console-stopped = Arrêté.
console-terminal-only = Cette commande a besoin du vrai terminal.
console-cmd-help = Afficher les commandes, ou l'aide de l'une d'elles (help config)
console-cmd-clear = Effacer la console
console-unclosed-quote = Une guillemet n'est pas refermée : ajoutez le " ou le ' manquant.
console-hidden = « { $command } » n'a de sens que dans un terminal : lancez-y cds { $command }.
console-error-hint = Tapez help, help <commande>, ou ? pendant la saisie.
console-help-title = Commandes (à taper sans cds) :
console-help-footer = ↑/↓ choisir · Tab compléter · Entrée exécuter · ? aide sur ce que vous tapez · Échap quitter la ligne
console-help-unknown = Commande inconnue « { $command } ».
console-job-lost = La commande s'est arrêtée sans réponse.
console-busy = Une commande tourne encore : attendez-la, ou appuyez sur Échap pour l'arrêter.
console-exit-code = Terminé avec le code { $code }.
tab-console = Console
console-welcome = Les résultats s'affichent ici. Choisissez une commande dans la liste ci-dessous (↑/↓ puis Entrée), ou tapez-la : la liste se réduit pendant la saisie.
console-scrolled = { $n } lignes plus bas (PgDn)
console-more-suggestions = …et { $n } de plus
console-running = { $command } en cours…
console-running-stop = { $command } en cours… Échap l'arrête
console-input-title = Commande
console-placeholder = tapez une commande, ou choisissez-en une ci-dessous
console-cannot-stop = Cette commande change quelque chose : elle ne s'arrête pas en route. Attendez-la.
console-not-run = Non exécutée.
question-run-command = Exécuter « { $command } » ? C'est difficile à annuler.
dialog-run-title = Exécuter
hint-stop = arrêter
hint-run = exécuter
hint-complete = compléter
hint-back = retour
hint-clear = effacer
help-console-enter = exécuter la commande ; sur une commande pas finie, prendre la proposition et montrer la suite
help-console-tab = prendre la proposition en surbrillance (le texte gris)
help-console-question = aide de la commande en cours de saisie (help, help <commande> aussi)
help-console-scroll = faire défiler la sortie
help-console-esc = arrêter une commande qui ne fait que lire ; vider la ligne ; quitter la ligne (Tab et 1-5 changent à nouveau d'onglet)
help-console-note = Seules les commandes de cds s'exécutent ici, avec les mêmes règles qu'en ligne de commande. L'installation d'une mise à jour passe par le terminal (elle demande votre mot de passe).
console-press-enter = Appuyez sur Entrée pour revenir à cds.
about-tools = Outils (ils s'exécutent dans la Console)
tool-check = Vérifier la configuration
tool-update-check = Chercher une nouvelle version
tool-update = Installer la nouvelle version
tool-report = Écrire un rapport de diagnostic
tool-logs = Voir le journal du service
tool-config = Voir le fichier de réglages
hint-test = tester
help-shortcuts-t = tester le raccourci choisi maintenant (son action s'exécute, comme avec la manette)
help-settings-tools = dans About : les outils (vérifier, mises à jour, rapport, journal, configuration)
notice-testing = Test : { $command }
console-group-recent = Récentes
console-group-service = Service
console-group-diagnostics = Diagnostic
console-group-configuration = Configuration
console-group-updates = Mises à jour
console-group-actions = Actions
console-group-console = Console
console-group-next = Suite
console-recent = utilisée récemment
console-arg-command = commande
console-commands = Commandes
console-suggestions = Propositions
console-details = Détail
console-detail-empty = Choisissez une commande pour voir ce qu'elle fait.
console-detail-choose = Au choix :
console-detail-parameters = Paramètres :
console-detail-required = obligatoire
console-detail-optional = facultatif
console-detail-values = valeurs :
console-detail-options = Options :
console-detail-default = par défaut
console-detail-example = Exemple :
console-class-read = Lecture seule : ne change rien (Échap l'arrête).
console-class-config = Change un réglage.
console-class-act = Agit sur le service ou le bureau.
console-class-destructive = Difficile à annuler : demande confirmation.
console-class-terminal = S'exécute dans le terminal (votre mot de passe est demandé).
console-incomplete = Pas finie : choisissez la suite dans la liste.
console-input-unfocused = Appuyez sur Entrée (ou cliquez ici) pour taper une commande
hint-type-command = taper une commande
hint-scroll = défiler
hint-leave-line = quitter la ligne
help-console-focus = donner le focus à la ligne de commande (depuis tout onglet : « : »)
help-console-choose = choisir dans la liste (toutes les commandes, les récentes d'abord ; elle se réduit en tapant)
wizard-emergency-title = Boutons de l'arrêt d'urgence
wizard-emergency-first = Appuyez sur le PREMIER bouton de l'arrêt d'urgence sur votre manette.
wizard-emergency-first-was = Premier bouton :
wizard-emergency-second = Appuyez maintenant sur le DEUXIÈME bouton.
wizard-emergency-note = Les raccourcis sont en pause pendant le choix. Échap annule.
notice-emergency-buttons = Arrêt d'urgence : maintenez { $pair }.
notice-equivalent = (Console : { $command })
console-legend-more = sous-commandes
setting-controller-nav = Navigation à la manette
setting-controller-nav-summary = Utiliser cds à la manette quand sa fenêtre est au premier plan.
setting-controller-nav-more = Croix : se déplacer (maintenir pour répéter), A valider, B retour, X choix suivant, Y aide, LB / RB onglets.
choice-controller-nav-off = La manette ne fait que vos raccourcis.
choice-controller-nav-buttons = Ses boutons
choice-controller-nav-buttons-text = Croix, A, B, X, Y, LB, RB pilotent cds ; vos autres raccourcis marchent.
choice-controller-nav-all = Tout
choice-controller-nav-all-text = Tous les raccourcis en pause quand cds est devant (sauf l'arrêt d'urgence).
