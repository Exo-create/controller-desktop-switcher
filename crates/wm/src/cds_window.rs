//! Fenêtre de `cds` (action « ouvrir Controller Desktop Switcher ») : retrouver celle qui
//! est déjà ouverte, sinon ouvrir un terminal qui lance `cds`.
//!
//! `cds` donne son titre au terminal pendant qu'il tourne ([`TITLE`]) : c'est ainsi que sa
//! fenêtre est reconnue, quel que soit le terminal (Hyprland et Windows lisent ce titre).

use crate::focus::Client;
use crate::WmError;

/// Titre de la fenêtre du terminal pendant que `cds` tourne.
pub const TITLE: &str = "Controller Desktop Switcher";

/// Cette fenêtre est-elle celle de `cds` ?
pub fn is_cds(c: &Client) -> bool {
    c.title.contains(TITLE)
}

/// Fenêtre de `cds` la plus récemment utilisée, s'il y en a une.
pub fn find(clients: &[Client]) -> Option<&Client> {
    clients.iter().filter(|c| c.mapped && !c.address.is_empty() && is_cds(c)).min_by_key(|c| c.focus_history)
}

/// Chemin entre apostrophes pour la ligne de commande de Hyprland (lue par `sh -c`).
fn sh_quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// Terminaux connus et la façon de leur faire lancer un programme.
const TERMINALS: [(&str, &str); 9] = [
    ("ghostty", "-e"),
    ("alacritty", "-e"),
    ("kitty", ""),
    ("foot", ""),
    ("wezterm", "start --"),
    ("konsole", "-e"),
    ("gnome-terminal", "--"),
    ("xfce4-terminal", "-x"),
    ("xterm", "-e"),
];

fn with_terminal(terminal: &str, how: &str, cds: &str) -> String {
    if how.is_empty() {
        format!("{terminal} {cds}")
    } else {
        format!("{terminal} {how} {cds}")
    }
}

/// Linux : commande qui ouvre un terminal lançant `cds` (pure, testée).
/// Ordre : `xdg-terminal-exec` (terminal par défaut de la session, celui d'Omarchy),
/// puis `$TERMINAL`, puis le premier terminal connu présent.
pub fn terminal_command(cds: &str, has: &dyn Fn(&str) -> bool, terminal_env: Option<&str>) -> Option<String> {
    let cds = sh_quote(cds);
    if has("xdg-terminal-exec") {
        return Some(format!("xdg-terminal-exec {cds}"));
    }
    if let Some(t) = terminal_env.map(str::trim).filter(|t| !t.is_empty()) {
        let name = t.rsplit('/').next().unwrap_or(t);
        let how = TERMINALS.iter().find(|(n, _)| *n == name).map_or("-e", |(_, h)| h);
        return Some(with_terminal(&sh_quote(t), how, &cds));
    }
    TERMINALS.iter().find(|(n, _)| has(n)).map(|(n, how)| with_terminal(n, how, &cds))
}

/// Programme `cds` installé à côté du service (sinon celui du PATH).
fn cds_program() -> String {
    let name = if cfg!(windows) { "cds.exe" } else { "cds" };
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(name)))
        .filter(|p| p.is_file())
        .map_or_else(|| name.to_string(), |p| p.display().to_string())
}

/// Programme présent dans le PATH ?
fn in_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|d| d.join(name).is_file()))
}

/// Commande qui ouvre `cds` dans une nouvelle fenêtre, pour `Desktop::launch`.
/// Windows : `cds.exe` lui-même (programme console : Windows lui ouvre une fenêtre de
/// terminal, celle choisie dans ses réglages). Linux : un terminal qui lance `cds`.
pub fn launch_command() -> Result<String, WmError> {
    let cds = cds_program();
    if cfg!(windows) {
        return Ok(format!("\"{cds}\""));
    }
    let terminal = std::env::var("TERMINAL").ok();
    terminal_command(&cds, &in_path, terminal.as_deref())
        .ok_or_else(|| WmError::NotFound("no terminal found to open cds (install xdg-terminal-exec or set $TERMINAL)".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(address: &str, title: &str, history: i64) -> Client {
        Client { address: address.into(), title: title.into(), mapped: true, focus_history: history, ..Client::default() }
    }

    #[test]
    fn the_cds_window_is_found_by_its_title() {
        let clients = vec![
            win("0x1", "Friends - Discord", 0),
            win("0x2", "Controller Desktop Switcher", 4),
            win("0x3", "Controller Desktop Switcher", 2),
        ];
        assert_eq!(find(&clients).map(|c| c.address.as_str()), Some("0x3"), "most recently used");
        assert!(find(&clients[..1]).is_none());
        let hidden = Client { mapped: false, ..win("0x4", TITLE, 0) };
        assert!(find(&[hidden]).is_none(), "unmapped windows are ignored");
    }

    #[test]
    fn terminal_choice() {
        let only = |names: &'static [&'static str]| move |n: &str| names.contains(&n);
        assert_eq!(
            terminal_command("/usr/bin/cds", &only(&["xdg-terminal-exec", "kitty"]), None).unwrap(),
            "xdg-terminal-exec /usr/bin/cds"
        );
        assert_eq!(terminal_command("/usr/bin/cds", &only(&[]), Some("alacritty")).unwrap(), "alacritty -e /usr/bin/cds");
        assert_eq!(terminal_command("/usr/bin/cds", &only(&[]), Some("/usr/bin/kitty")).unwrap(), "/usr/bin/kitty /usr/bin/cds");
        assert_eq!(terminal_command("/usr/bin/cds", &only(&["foot"]), Some("  ")).unwrap(), "foot /usr/bin/cds", "empty $TERMINAL ignored");
        assert_eq!(terminal_command("/usr/bin/cds", &only(&["wezterm"]), None).unwrap(), "wezterm start -- /usr/bin/cds");
        assert_eq!(terminal_command("/usr/bin/cds", &only(&[]), None), None);
        assert_eq!(
            terminal_command("/home/me/my apps/cds", &only(&["xdg-terminal-exec"]), None).unwrap(),
            "xdg-terminal-exec '/home/me/my apps/cds'",
            "quoted for sh"
        );
        assert_eq!(sh_quote("it's"), r"'it'\''s'");
    }
}
