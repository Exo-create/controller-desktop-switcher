//! Notification du bureau (arrêt d'urgence : raccourcis coupés ou rétablis).
//!
//! - Linux : `notify-send` (libnotify), affichée par le démon de notifications de la session
//!   (mako sous Omarchy). Absent : erreur, le service la journalise et continue.
//! - Windows : info-bulle de la zone de notification (`System.Windows.Forms.NotifyIcon`,
//!   API .NET documentée), par Windows PowerShell 5.1, sans fenêtre ni droits administrateur.
//!   Windows 10 et 11 l'affichent comme une notification ordinaire.
//!
//! Le programme est lancé sans attendre : la lecture de la manette n'est jamais bloquée.
//! Le titre et le texte passent par des variables d'environnement, jamais dans une ligne
//! de commande interprétée (aucun échappement à faire, aucune injection possible).

use std::process::{Command, Stdio};

/// Nom affiché comme expéditeur.
pub const APP_NAME: &str = "Controller Desktop Switcher";
/// Durée d'affichage demandée.
pub const SHOW_MS: u32 = 4000;

/// Script PowerShell de l'info-bulle (titre et texte lus dans l'environnement).
#[cfg_attr(not(windows), allow(dead_code))]
const BALLOON: &str = "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; \
$n = New-Object System.Windows.Forms.NotifyIcon; \
$n.Icon = [System.Drawing.SystemIcons]::Information; \
$n.Text = $env:CDS_NOTIFY_APP; \
$n.BalloonTipTitle = $env:CDS_NOTIFY_TITLE; \
$n.BalloonTipText = $env:CDS_NOTIFY_BODY; \
$n.Visible = $true; \
$n.ShowBalloonTip([int]$env:CDS_NOTIFY_MS); \
Start-Sleep -Milliseconds ([int]$env:CDS_NOTIFY_MS + 1000); \
$n.Dispose()";

/// Commande qui affiche la notification sur ce système.
pub fn command(title: &str, body: &str) -> Command {
    if cfg!(windows) {
        let mut cmd = Command::new("powershell.exe");
        // Sans le PSModulePath hérité (voir update.rs) ; script passé en argument.
        cmd.env_remove("PSModulePath")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", BALLOON])
            .env("CDS_NOTIFY_APP", APP_NAME)
            .env("CDS_NOTIFY_TITLE", title)
            .env("CDS_NOTIFY_BODY", body)
            .env("CDS_NOTIFY_MS", SHOW_MS.to_string());
        cmd
    } else {
        let mut cmd = Command::new("notify-send");
        cmd.arg(format!("--app-name={APP_NAME}"))
            .arg("--icon=input-gaming")
            .arg(format!("--expire-time={SHOW_MS}"))
            .arg("--")
            .arg(title)
            .arg(body);
        cmd
    }
}

/// Affiche la notification, sans attendre. Erreur si le programme ne peut pas être lancé.
pub fn show(title: &str, body: &str) -> Result<(), String> {
    let mut cmd = command(title, body);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let program = if cfg!(windows) { "powershell.exe" } else { "notify-send (libnotify)" };
    let mut child = cmd.spawn().map_err(|e| format!("cannot show a notification with {program}: {e}"))?;
    // Attendre la fin ailleurs : pas de processus zombie, et rien ne bloque ici.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_never_part_of_a_command_line() {
        let title = "Shortcuts \"off\"; rm -rf ~ $(x)";
        let cmd = command(title, "body `x`");
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        if cfg!(windows) {
            assert!(args.iter().all(|a| !a.contains("rm -rf")), "the title stays in the environment: {args:?}");
            assert!(cmd.get_envs().any(|(k, v)| k == "CDS_NOTIFY_TITLE" && v.is_some_and(|v| v == title)));
        } else {
            // notify-send reçoit des arguments séparés, après « -- » : aucun shell ne les lit.
            assert_eq!(args[args.len() - 3..], ["--".to_string(), title.to_string(), "body `x`".to_string()]);
        }
    }
}
