# Interface `cds` : refonte de la lisibilité — conception

Validée le 3 décembre 2026 (maquette de l'onglet Apps montrée et approuvée : « parfait »).

## Pourquoi

Retours après usage réel : tout est blanc, on ne distingue pas l'important ; le gris foncé
(couleur ANSI 8) est presque noir avec le thème Omarchy ; ←/→ restent bloqués dans Settings ;
on ne voit pas quel raccourci affiche Discord ; le message « Saved » reste affiché, devient faux
au bout de quelques secondes et n'est pas assez réactif.

## Objectifs

- Repérer d'un coup d'œil : état du service, état de la configuration, quel bouton fait quoi.
- Ne jamais induire en erreur : l'état affiché vient de l'état réel, pas d'un vieux message.
- Navigation prévisible : ←/→ changent d'onglet partout.

Non-objectifs : souris, thèmes personnalisés, nouvelles fonctions métier.

## Principes retenus (recherche : lazygit, btop, k9s, guides de conception TUI)

- Pied de page contextuel : seulement les touches valables maintenant, change avec le mode.
- Couleurs sémantiques définies une seule fois, toujours accompagnées d'un texte ou d'un symbole ;
  jamais de texte important atténué ; `NO_COLOR` respecté.
- Une notification éphémère n'est jamais la seule trace : historique dans le journal d'activité.
- Afficher l'opération en cours avant d'annoncer le résultat.
- Liste + détail ; confirmation qui nomme l'objet supprimé ; aide `?` limitée à l'onglet.
- Dans un champ de texte, les lettres tapent du texte (pas de raccourcis globaux).

## Conception

**Couleurs** (ANSI nommées : suivent le thème du terminal) : bleu = sélection, onglet actif,
touches du clavier ; jaune sur fond = boutons de manette en « touches » ; vert = OK, actions ;
rouge = problème ; jaune (texte) = avertissement ; gris clair (ANSI 7) = texte secondaire.
Jamais de gris foncé.

**En-tête** : onglets + badges toujours visibles, calculés depuis l'état réel :
`SERVICE ON / STOPPED / RESTARTING / FAILED / NOT INSTALLED`, `SAVED / UNSAVED CHANGES`.

**Notifications** : niveau (en cours, succès, info, avertissement, erreur), heure de création.
Succès et info s'effacent après 4 s et montrent leur âge ; erreurs et avertissements restent
jusqu'à la prochaine touche ; chaque notification est aussi ajoutée au journal d'activité.
Enregistrer : « Saving… » → « Restarting the service… » → « ✓ Saved and applied » seulement
quand systemd montre le service actif depuis 1,5 s ; sinon « ✗ » en rouge (échec, ou pas actif
après 6 s). Même vérification pour démarrer / arrêter / redémarrer.

**Navigation** : ←/→ et Tab changent d'onglet partout. Settings : ↑/↓ choisit, Entrée entre en
modification (←/→ ou +/- changent la valeur), Entrée/Échap sortent ; +/- marchent aussi hors
modification. Le pied de page indique le mode.

**Onglets**
- Dashboard : statut, manettes, « Your shortcuts » (touches → action), journal d'activité coloré
  par type ([OK] vert, [FAILED] rouge, [IGNORED] jaune…), derniers boutons pressés.
- Shortcuts : tableau BUTTON (touches) | GESTURE | ACTION + détail (exposition au jeu,
  conflits).
- Apps : tableau APP | SHORTCUT (« no shortcut yet » en rouge) + détail (ouvert/fermé et bureau,
  appui, deuxième appui, si fermée).
- Settings : liste + explication du réglage sélectionné.

**Fenêtres surgissantes** : confirmation de suppression nommant l'objet (y/n) ; quitter avec des
changements non enregistrés (s enregistre et quitte, q quitte, Échap reste) ; aide `?`.

## Laissé au constructeur

Disposition exacte, textes, largeurs de colonnes ; tests de rendu sur TestBackend.
