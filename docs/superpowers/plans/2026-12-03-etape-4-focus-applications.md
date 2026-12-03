# Étape 4 — Focus des applications (Linux / Hyprland) : plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Afficher une application (Discord, navigateur…) avec la manette, revenir au jeu, lancer l'application si elle n'est pas ouverte.

**Décisions (3 décembre 2026) :** focus d'abord sous Linux, puis Windows (Windows 11 antérieur à 24H2 : focus seulement, pas de bureaux virtuels).

## Comportement

- `focus_app` :
  1. l'application a déjà le focus → selon `if_focused` : `back` (retour à la fenêtre d'avant, par défaut) ou `stay` ;
  2. une fenêtre correspond → mémoriser la fenêtre active (si ce n'est pas une application configurée), puis lui donner le focus (Hyprland rejoint son bureau) ; si elle est dans un espace spécial (« minimisée »), l'afficher d'abord ;
  3. aucune fenêtre → lancer `launch` si renseigné, sinon journaliser « not running ».
- `back_to_game` : fenêtre mémorisée si elle existe encore, sinon une fenêtre de jeu Steam (`steam_app_*`), sinon une fenêtre plein écran, sinon le bureau précédent.
- Correspondance de classe : insensible à la casse ; `*` final = préfixe.

## Commandes Hyprland

| Besoin | Lua (0.55+) | Classique |
| --- | --- | --- |
| focus fenêtre | `hl.dsp.focus({ window = "address:0x…" })` | `focuswindow address:0x…` |
| lancer | `hl.dsp.exec_cmd("…")` | `exec …` |
| espace spécial | `hl.dsp.workspace.toggle_special("…")` (à vérifier) | `togglespecialworkspace …` |
| infos | `j/clients`, `j/activewindow` | idem |

## Configuration

```toml
[[apps]]
name = "Discord"
class = "discord"
launch = "discord"        # facultatif
if_focused = "back"       # ou "stay"

[[shortcuts]]
gesture = "double_click"
button = "BTN_THUMBR"
action = "focus_app"
app = "Discord"
```

`Action::FocusApp(index)` (index dans `apps`, le type reste `Copy`), `Action::BackToGame`. Supprimer une application retire ses raccourcis.

## Interface `cds`

Onglet **Apps** : `a` ajoute en choisissant parmi les fenêtres ouvertes, `l` modifie la commande de lancement, `f` bascule `if_focused`, `d` supprime. L'assistant de raccourci propose « show an app… » et « back to the game ».

## Tests

Décision pure (`plan_focus`, `plan_back`) testée sur des listes de fenêtres ; commandes testées contre un faux Hyprland ; configuration aller-retour ; interface (logique + rendu).
