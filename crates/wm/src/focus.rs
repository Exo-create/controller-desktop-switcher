//! Focus des applications : décisions pures (testées sans Hyprland) puis
//! exécution par le socket de commandes.
//!
//! Rien n'est envoyé au jeu : on demande seulement à Hyprland de donner le
//! focus à une autre fenêtre, exactement comme un raccourci clavier du bureau.

use std::cell::RefCell;

use config::{Action, AppSpec, IfFocused};
use serde::{Deserialize, Deserializer};

use crate::WmError;

/// Bureau d'une fenêtre.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct WorkspaceRef {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub name: String,
}

/// Fenêtre telle que la décrit `j/clients` (champs utiles seulement).
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct Client {
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub class: String,
    #[serde(default, rename = "initialClass")]
    pub initial_class: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub pid: i64,
    #[serde(default)]
    pub workspace: WorkspaceRef,
    /// 0 = normal. Hyprland a utilisé un booléen puis un entier (0 à 3).
    #[serde(default, deserialize_with = "fullscreen_level")]
    pub fullscreen: u8,
    #[serde(default = "yes")]
    pub mapped: bool,
    /// 0 = fenêtre la plus récemment active.
    #[serde(default = "far", rename = "focusHistoryID")]
    pub focus_history: i64,
}

fn yes() -> bool {
    true
}

fn far() -> i64 {
    i64::MAX
}

fn fullscreen_level<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Level {
        Flag(bool),
        Number(i64),
    }
    Ok(match Level::deserialize(d)? {
        Level::Flag(b) => u8::from(b),
        Level::Number(n) => n.clamp(0, 3) as u8,
    })
}

impl Client {
    /// Nom de l'espace spécial (« minimisé ») qui contient la fenêtre, sans le préfixe.
    pub fn special_workspace(&self) -> Option<&str> {
        self.workspace.name.strip_prefix("special:").or((self.workspace.name == "special").then_some("special"))
    }

    pub fn is_app(&self, app: &AppSpec) -> bool {
        app.matches(&self.class) || (!self.initial_class.is_empty() && app.matches(&self.initial_class))
    }

    fn is_any_app(&self, apps: &[AppSpec]) -> bool {
        apps.iter().any(|a| self.is_app(a))
    }

    /// Courte description pour le journal : la classe seulement (« discord »). Le titre
    /// n'est jamais journalisé : il peut contenir une conversation ou une page privée.
    pub fn label(&self) -> String {
        if self.class.is_empty() {
            "a window".into()
        } else {
            self.class.clone()
        }
    }
}

/// Que faire pour `focus_app`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusPlan {
    /// Donner le focus à cette fenêtre. `remember` : fenêtre active à mémoriser comme « jeu ».
    Focus { target: Client, remember: Option<String> },
    /// L'application a déjà le focus et `if_focused = "back"`.
    Back,
    /// L'application a déjà le focus et `if_focused = "stay"`.
    Stay,
    /// Aucune fenêtre : lancer cette commande.
    Launch(String),
    /// Aucune fenêtre et pas de commande de lancement.
    NotRunning,
}

/// Que faire pour `back_to_game`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackPlan {
    Focus {
        target: Client,
        why: &'static str,
    },
    /// La fenêtre du jeu a déjà le focus.
    AlreadyThere,
    /// Aucune fenêtre de jeu connue : bureau précédent.
    PreviousWorkspace,
}

fn usable(c: &Client) -> bool {
    c.mapped && !c.address.is_empty()
}

/// Décision pure pour `focus_app`.
pub fn plan_focus(app: &AppSpec, apps: &[AppSpec], clients: &[Client], active: Option<&Client>) -> FocusPlan {
    if active.is_some_and(|a| a.is_app(app)) {
        return match app.if_focused {
            IfFocused::Back => FocusPlan::Back,
            IfFocused::Stay => FocusPlan::Stay,
        };
    }
    let target = clients.iter().filter(|c| usable(c) && c.is_app(app)).min_by_key(|c| c.focus_history);
    match target {
        Some(t) => {
            let remember = active.filter(|a| usable(a) && !a.is_any_app(apps)).map(|a| a.address.clone());
            FocusPlan::Focus { target: t.clone(), remember }
        }
        None => match &app.launch {
            Some(cmd) if !cmd.trim().is_empty() => FocusPlan::Launch(cmd.clone()),
            _ => FocusPlan::NotRunning,
        },
    }
}

/// Décision pure pour `back_to_game`.
pub fn plan_back(remembered: Option<&str>, apps: &[AppSpec], clients: &[Client], active: Option<&Client>) -> BackPlan {
    let active_addr = active.map(|a| a.address.as_str()).unwrap_or("");
    let pick = |c: &Client, why| {
        if c.address == active_addr {
            BackPlan::AlreadyThere
        } else {
            BackPlan::Focus { target: c.clone(), why }
        }
    };
    if let Some(r) = remembered {
        if let Some(c) = clients.iter().find(|c| usable(c) && c.address == r) {
            return pick(c, "window shown before the app");
        }
    }
    let candidates = || clients.iter().filter(|c| usable(c) && !c.is_any_app(apps) && !crate::cds_window::is_cds(c));
    if let Some(c) = candidates().filter(|c| c.class.starts_with("steam_app_")).min_by_key(|c| c.focus_history) {
        return pick(c, "Steam game");
    }
    if let Some(c) = candidates().filter(|c| c.fullscreen > 0).min_by_key(|c| c.focus_history) {
        return pick(c, "fullscreen window");
    }
    BackPlan::PreviousWorkspace
}

/// Ce qu'un système de fenêtres doit savoir faire (Hyprland, Windows).
pub trait Desktop {
    /// Fenêtres ouvertes.
    fn clients(&self) -> Result<Vec<Client>, WmError>;
    /// Fenêtre active, `None` s'il n'y en a pas.
    fn active_window(&self) -> Result<Option<Client>, WmError>;
    /// Met la fenêtre au premier plan. Renvoie une précision pour le journal (vide si rien à dire).
    fn focus(&self, target: &Client) -> Result<String, WmError>;
    /// Lance une commande (application fermée).
    fn launch(&self, command: &str) -> Result<(), WmError>;
    /// Action de bureau (suivant, précédent, numéro) ; compte rendu lisible.
    fn workspace(&self, action: &Action) -> Result<String, WmError>;
    /// Retour au jeu sans fenêtre de jeu connue.
    fn no_game_known(&self) -> Result<String, WmError>;
}

/// Exécute toutes les actions, avec la mémoire de la fenêtre « jeu ».
#[derive(Debug)]
pub struct Focuser<D: Desktop> {
    desktop: D,
    apps: Vec<AppSpec>,
    game: RefCell<Option<String>>,
}

impl<D: Desktop> Focuser<D> {
    pub fn new(desktop: D, apps: Vec<AppSpec>) -> Self {
        Self { desktop, apps, game: RefCell::new(None) }
    }

    pub fn desktop(&self) -> &D {
        &self.desktop
    }

    /// Fenêtre mémorisée comme « jeu », s'il y en a une.
    pub fn remembered(&self) -> Option<String> {
        self.game.borrow().clone()
    }

    pub fn clients(&self) -> Result<Vec<Client>, WmError> {
        self.desktop.clients()
    }

    pub fn active_window(&self) -> Result<Option<Client>, WmError> {
        self.desktop.active_window()
    }

    /// Exécute une action et renvoie un compte rendu lisible.
    pub fn run(&self, action: &Action) -> Result<String, WmError> {
        match action {
            Action::FocusApp(i) => {
                let app = self.apps.get(*i).ok_or_else(|| WmError::Parse(format!("app #{} is not configured", i + 1)))?;
                self.focus_app(app)
            }
            Action::BackToGame => self.back_to_game(),
            Action::OpenCds => self.open_cds(),
            _ => self.desktop.workspace(action),
        }
    }

    fn focus_app(&self, app: &AppSpec) -> Result<String, WmError> {
        let clients = self.clients()?;
        let active = self.active_window()?;
        match plan_focus(app, &self.apps, &clients, active.as_ref()) {
            FocusPlan::Focus { target, remember } => {
                if let Some(addr) = remember {
                    *self.game.borrow_mut() = Some(addr);
                }
                let how = self.desktop.focus(&target)?;
                Ok(format!("{} shown{}", target.label(), how))
            }
            FocusPlan::Back => {
                let report = self.back_to_game()?;
                Ok(format!("{} already shown, {report}", app.name))
            }
            FocusPlan::Stay => Ok(format!("{} already shown, nothing to do", app.name)),
            FocusPlan::Launch(cmd) => {
                if let Some(a) = active.filter(|a| !a.is_any_app(&self.apps)) {
                    *self.game.borrow_mut() = Some(a.address);
                }
                self.desktop.launch(&cmd)?;
                Ok(format!("{} was not open: started \"{cmd}\"", app.name))
            }
            FocusPlan::NotRunning => Ok(format!("{} is not open and has no launch command", app.name)),
        }
    }

    /// Fenêtre de cds au premier plan, ou cds lancé dans un terminal. La fenêtre d'avant
    /// (le jeu) est retenue pour « retour au jeu ».
    fn open_cds(&self) -> Result<String, WmError> {
        let clients = self.clients()?;
        let active = self.active_window()?;
        let window = crate::cds_window::find(&clients);
        if let (Some(w), Some(a)) = (window, active.as_ref()) {
            if w.address == a.address {
                return Ok("cds already shown".into());
            }
        }
        if let Some(a) = active.filter(|a| !a.is_any_app(&self.apps) && !crate::cds_window::is_cds(a)) {
            *self.game.borrow_mut() = Some(a.address);
        }
        match window {
            Some(w) => {
                let how = self.desktop.focus(w)?;
                Ok(format!("cds shown{how}"))
            }
            None => {
                let cmd = crate::cds_window::launch_command()?;
                self.desktop.launch(&cmd)?;
                Ok(format!("cds was not open: started \"{cmd}\""))
            }
        }
    }

    fn back_to_game(&self) -> Result<String, WmError> {
        let clients = self.clients()?;
        let active = self.active_window()?;
        let remembered = self.remembered();
        match plan_back(remembered.as_deref(), &self.apps, &clients, active.as_ref()) {
            BackPlan::Focus { target, why } => {
                let how = self.desktop.focus(&target)?;
                Ok(format!("back to {} ({why}){how}", target.label()))
            }
            BackPlan::AlreadyThere => Ok("the game already has the focus".into()),
            BackPlan::PreviousWorkspace => self.desktop.no_game_known(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, class: &str, launch: Option<&str>, if_focused: IfFocused) -> AppSpec {
        AppSpec { name: name.into(), class: class.into(), launch: launch.map(Into::into), if_focused, enabled: true }
    }

    fn win(address: &str, class: &str, history: i64) -> Client {
        Client {
            address: address.into(),
            class: class.into(),
            workspace: WorkspaceRef { id: 1, name: "1".into() },
            mapped: true,
            focus_history: history,
            ..Client::default()
        }
    }

    fn apps() -> Vec<AppSpec> {
        vec![app("Discord", "discord", Some("discord"), IfFocused::Back), app("Browser", "firefox", None, IfFocused::Stay)]
    }

    #[test]
    fn parses_hyprland_clients() {
        let json = r#"[{"address":"0x55d1","mapped":true,"hidden":false,"workspace":{"id":-98,"name":"special:magic"},
            "class":"discord","title":"Friends - Discord","initialClass":"discord","fullscreen":0,"focusHistoryID":2},
            {"address":"0x77aa","workspace":{"id":3,"name":"3"},"class":"steam_app_1091500","title":"Cyberpunk 2077","fullscreen":true}]"#;
        let list: Vec<Client> = serde_json::from_str(json).unwrap();
        assert_eq!(list[0].special_workspace(), Some("magic"));
        assert_eq!(list[0].focus_history, 2);
        assert_eq!(list[1].fullscreen, 1, "old boolean form");
        assert!(list[1].mapped, "missing field defaults to mapped");
        assert_eq!(list[1].special_workspace(), None);
        let empty: Client = serde_json::from_str("{}").unwrap();
        assert!(empty.address.is_empty());
    }

    #[test]
    fn focus_existing_window_remembers_the_game() {
        let a = apps();
        let game = win("0xgame", "steam_app_42", 0);
        let clients = vec![game.clone(), win("0xd2", "discord", 5), win("0xd1", "discord", 1)];
        match plan_focus(&a[0], &a, &clients, Some(&game)) {
            FocusPlan::Focus { target, remember } => {
                assert_eq!(target.address, "0xd1", "most recently used Discord window");
                assert_eq!(remember.as_deref(), Some("0xgame"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn switching_between_apps_keeps_the_game_in_memory() {
        let a = apps();
        let discord = win("0xd1", "discord", 0);
        let clients = vec![discord.clone(), win("0xf", "firefox", 1)];
        assert!(matches!(plan_focus(&a[1], &a, &clients, Some(&discord)), FocusPlan::Focus { remember: None, .. }));
    }

    #[test]
    fn already_focused_follows_if_focused() {
        let a = apps();
        let d = win("0xd1", "Discord", 0);
        assert_eq!(plan_focus(&a[0], &a, std::slice::from_ref(&d), Some(&d)), FocusPlan::Back, "class match is case-insensitive");
        let f = win("0xf", "firefox", 0);
        assert_eq!(plan_focus(&a[1], &a, std::slice::from_ref(&f), Some(&f)), FocusPlan::Stay);
    }

    #[test]
    fn missing_app_is_launched_or_reported() {
        let a = apps();
        let game = win("0xgame", "steam_app_42", 0);
        assert_eq!(plan_focus(&a[0], &a, std::slice::from_ref(&game), Some(&game)), FocusPlan::Launch("discord".into()));
        assert_eq!(plan_focus(&a[1], &a, std::slice::from_ref(&game), Some(&game)), FocusPlan::NotRunning);
        let mut hidden = win("0xd", "discord", 0);
        hidden.mapped = false;
        assert_eq!(plan_focus(&a[0], &a, &[hidden], None), FocusPlan::Launch("discord".into()), "unmapped windows are ignored");
    }

    #[test]
    fn back_prefers_the_remembered_window() {
        let a = apps();
        let discord = win("0xd1", "discord", 0);
        let clients = vec![discord.clone(), win("0xsteam", "steam_app_1", 2), win("0xterm", "kitty", 1)];
        let plan = plan_back(Some("0xterm"), &a, &clients, Some(&discord));
        assert!(matches!(plan, BackPlan::Focus { ref target, why: "window shown before the app" } if target.address == "0xterm"));
    }

    #[test]
    fn back_falls_back_to_steam_then_fullscreen_then_workspace() {
        let a = apps();
        let discord = win("0xd1", "discord", 0);
        let mut full = win("0xfull", "gamescope", 3);
        full.fullscreen = 2;
        let steam = win("0xsteam", "steam_app_9", 4);
        // Fenêtre mémorisée disparue : on prend le jeu Steam.
        let plan = plan_back(Some("0xgone"), &a, &[discord.clone(), full.clone(), steam], Some(&discord));
        assert!(matches!(plan, BackPlan::Focus { ref target, why: "Steam game" } if target.address == "0xsteam"));
        let plan = plan_back(None, &a, &[discord.clone(), full], Some(&discord));
        assert!(matches!(plan, BackPlan::Focus { ref target, why: "fullscreen window" } if target.address == "0xfull"));
        let mut full_discord = discord.clone();
        full_discord.fullscreen = 1;
        assert_eq!(
            plan_back(None, &a, &[full_discord.clone()], Some(&full_discord)),
            BackPlan::PreviousWorkspace,
            "apps are never the game"
        );
    }

    #[test]
    fn back_when_the_game_is_already_shown() {
        let a = apps();
        let game = win("0xgame", "steam_app_1", 0);
        assert_eq!(plan_back(Some("0xgame"), &a, std::slice::from_ref(&game), Some(&game)), BackPlan::AlreadyThere);
    }

    /// Faux Hyprland avec état : la fenêtre active suit les `focus` reçus.
    #[cfg(unix)]
    fn fake(name: &str, start_active: &str, clients_json: &'static str) -> crate::hyprland::tests::FakeHyprland {
        use std::sync::{Arc, Mutex};
        let active = Arc::new(Mutex::new(start_active.to_string()));
        crate::hyprland::tests::FakeHyprland::start(name, move |req| {
            let mut act = active.lock().unwrap();
            Some(if req == "j/version" {
                crate::hyprland::tests::version_json("v0.56.2")
            } else if req == "j/clients" {
                clients_json.to_string()
            } else if req == "j/activewindow" {
                let list: Vec<Client> = serde_json::from_str(clients_json).unwrap();
                match list.iter().find(|c| c.address == *act) {
                    Some(c) => format!("{{\"address\":\"{}\",\"class\":\"{}\"}}", c.address, c.class),
                    None => "{}".into(),
                }
            } else if let Some(rest) = req.strip_prefix("dispatch hl.dsp.focus({ window = \"address:") {
                *act = rest.trim_end_matches("\" })").to_string();
                "ok".into()
            } else if req.starts_with("dispatch hl.dsp.") {
                "ok".into()
            } else {
                "unknown request".into()
            })
        })
    }

    #[cfg(unix)]
    const CLIENTS: &str = r#"[{"address":"0xgame","class":"steam_app_42","title":"Game","workspace":{"id":1,"name":"1"},"focusHistoryID":0},
        {"address":"0xd1","class":"discord","title":"Discord","workspace":{"id":2,"name":"2"},"focusHistoryID":1}]"#;

    #[test]
    #[cfg(unix)]
    fn focus_then_back_against_fake_hyprland() {
        let hypr = fake("focus", "0xgame", CLIENTS);
        let f = Focuser::new(hypr.client(), apps());
        assert_eq!(f.run(&Action::FocusApp(0)).unwrap(), "discord shown", "no window title in the log");
        assert_eq!(f.remembered().as_deref(), Some("0xgame"));
        assert_eq!(f.run(&Action::BackToGame).unwrap(), "back to steam_app_42 (window shown before the app)");
        // Deuxième appui sur Discord quand le jeu est affiché, puis encore : retour au jeu (if_focused = back).
        f.run(&Action::FocusApp(0)).unwrap();
        assert!(f.run(&Action::FocusApp(0)).unwrap().starts_with("Discord already shown, back to steam_app_42"));
        let reqs = hypr.requests();
        assert!(reqs.contains(&"dispatch hl.dsp.focus({ window = \"address:0xd1\" })".to_string()), "{reqs:?}");
        assert!(reqs.contains(&"dispatch hl.dsp.focus({ window = \"address:0xgame\" })".to_string()), "{reqs:?}");
    }

    #[test]
    #[cfg(unix)]
    fn launch_against_fake_hyprland() {
        let hypr = fake("launch", "0xgame", r#"[{"address":"0xgame","class":"steam_app_42","title":"Game"}]"#);
        let f = Focuser::new(hypr.client(), apps());
        assert_eq!(f.run(&Action::FocusApp(0)).unwrap(), "Discord was not open: started \"discord\"");
        assert!(hypr.requests().contains(&"dispatch hl.dsp.exec_cmd(\"discord\")".to_string()));
        assert_eq!(f.remembered().as_deref(), Some("0xgame"));
        assert!(f.run(&Action::FocusApp(9)).is_err());
    }

    #[test]
    #[cfg(unix)]
    fn open_cds_shows_its_window_then_back_to_the_game() {
        const WITH_CDS: &str = r#"[{"address":"0xgame","class":"steam_app_42","title":"Game","workspace":{"id":1,"name":"1"},"focusHistoryID":0},
            {"address":"0xc","class":"Alacritty","title":"Controller Desktop Switcher","workspace":{"id":3,"name":"3"},"focusHistoryID":2}]"#;
        let hypr = fake("opencds", "0xgame", WITH_CDS);
        let f = Focuser::new(hypr.client(), apps());
        assert_eq!(f.run(&Action::OpenCds).unwrap(), "cds shown");
        assert!(hypr.requests().contains(&"dispatch hl.dsp.focus({ window = \"address:0xc\" })".to_string()), "{:?}", hypr.requests());
        assert_eq!(f.remembered().as_deref(), Some("0xgame"), "the game is remembered");
        assert_eq!(f.run(&Action::OpenCds).unwrap(), "cds already shown");
        assert_eq!(f.run(&Action::BackToGame).unwrap(), "back to steam_app_42 (window shown before the app)");
    }

    #[test]
    #[cfg(unix)]
    fn open_cds_starts_a_terminal_when_closed() {
        let hypr = fake("opencdslaunch", "0xgame", r#"[{"address":"0xgame","class":"steam_app_42","title":"Game"}]"#);
        let f = Focuser::new(hypr.client(), apps());
        match crate::cds_window::launch_command() {
            Ok(cmd) => {
                assert_eq!(f.run(&Action::OpenCds).unwrap(), format!("cds was not open: started \"{cmd}\""));
                assert!(hypr.requests().iter().any(|r| r.starts_with("dispatch hl.dsp.exec_cmd(")), "{:?}", hypr.requests());
            }
            // Machine de test sans aucun terminal : l'erreur le dit.
            Err(e) => assert!(f.run(&Action::OpenCds).unwrap_err().to_string().contains("no terminal found"), "{e}"),
        }
        assert_eq!(f.remembered().as_deref(), Some("0xgame"));
    }
}
