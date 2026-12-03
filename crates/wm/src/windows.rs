//! Windows : fenêtres ouvertes, premier plan, lancement.
//!
//! Pas de bureaux virtuels (aucune API publique sur Windows 11 avant 24H2) :
//! seulement le focus des applications.
//!
//! Passage au premier plan : Windows le limite pour un programme en arrière-plan.
//! On essaie, dans l'ordre, des méthodes qui n'injectent rien et ne touchent à
//! aucun réglage du système ; chacune est vérifiée (`GetForegroundWindow`) et la
//! première qui marche est journalisée.

#![cfg_attr(not(windows), allow(dead_code))]

use std::path::Path;

/// « 0x1a2b » ↔ poignée de fenêtre.
pub fn address_of(handle: isize) -> String {
    format!("0x{handle:x}")
}

pub fn parse_address(address: &str) -> Option<isize> {
    isize::from_str_radix(address.strip_prefix("0x")?, 16).ok()
}

/// « C:\…\Discord.exe » → « Discord ».
pub fn exe_stem(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| name.to_string())
}

/// Rectangle (gauche, haut, droite, bas).
pub type Rect = (i32, i32, i32, i32);

/// La fenêtre couvre-t-elle tout l'écran (plein écran ou fenêtré sans bordure) ?
pub fn covers(window: Rect, monitor: Rect) -> bool {
    window.0 <= monitor.0 && window.1 <= monitor.1 && window.2 >= monitor.2 && window.3 >= monitor.3
}

#[cfg(windows)]
pub use ffi::{exe_path, WinDesktop};

#[cfg(windows)]
mod ffi {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::thread::sleep;
    use std::time::Duration;

    use config::Action;
    use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::System::Threading::{
        AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
        GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindowVisible, PeekMessageW,
        SetForegroundWindow, ShowWindow, SwitchToThisWindow, GWL_EXSTYLE, GW_OWNER, MSG, PM_NOREMOVE, SW_RESTORE, WS_EX_TOOLWINDOW,
    };

    use super::{address_of, covers, exe_stem, parse_address};
    use crate::focus::{Client, Desktop, WorkspaceRef};
    use crate::WmError;

    /// Pas de création de fenêtre visible au lancement d'une commande.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[derive(Debug, Default)]
    pub struct WinDesktop;

    fn text(hwnd: HWND) -> String {
        // SAFETY: lecture du titre dans un tampon de la taille annoncée.
        unsafe {
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; len as usize + 1];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            String::from_utf16_lossy(&buf[..n.max(0) as usize])
        }
    }

    fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        // SAFETY: tampon local de 256 caractères.
        let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    /// Chemin complet de l'exécutable d'un processus.
    pub fn exe_path(pid: u32) -> Option<String> {
        // SAFETY: poignée en lecture seule des informations du processus, fermée ensuite.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut size);
            CloseHandle(process);
            (ok != 0).then(|| String::from_utf16_lossy(&buf[..size as usize]))
        }
    }

    fn rect(r: RECT) -> super::Rect {
        (r.left, r.top, r.right, r.bottom)
    }

    fn fullscreen(hwnd: HWND) -> bool {
        // SAFETY: lectures de géométrie sur une fenêtre et son écran.
        unsafe {
            let mut w: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut w) == 0 {
                return false;
            }
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(monitor, &mut info) != 0 && covers(rect(w), rect(info.rcMonitor))
        }
    }

    fn cloaked(hwnd: HWND) -> bool {
        let mut value: u32 = 0;
        // SAFETY: lecture d'un attribut DWM de 4 octets.
        let r = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&mut value as *mut u32).cast(), 4) };
        r == 0 && value != 0
    }

    /// Fenêtre « d'application », comme celles de la barre des tâches.
    fn listed(hwnd: HWND) -> bool {
        // SAFETY: lectures d'état d'une fenêtre existante.
        unsafe {
            IsWindowVisible(hwnd) != 0
                && GetWindow(hwnd, GW_OWNER).is_null()
                && (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW) == 0
                && !cloaked(hwnd)
                && !text(hwnd).is_empty()
        }
    }

    fn client(hwnd: HWND, order: i64) -> Client {
        let mut pid = 0u32;
        // SAFETY: lecture de l'identifiant du processus propriétaire.
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        let exe = exe_path(pid).unwrap_or_default();
        Client {
            address: address_of(hwnd as isize),
            class: exe_stem(&exe),
            initial_class: class_name(hwnd),
            title: text(hwnd),
            pid: i64::from(pid),
            workspace: WorkspaceRef::default(),
            fullscreen: u8::from(fullscreen(hwnd)),
            mapped: true,
            focus_history: order,
        }
    }

    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` est l'adresse du Vec passé par `windows()` pendant toute l'énumération.
        let list = unsafe { &mut *(data as *mut Vec<HWND>) };
        list.push(hwnd);
        1
    }

    /// Fenêtres de premier niveau, de la plus haute à la plus basse (ordre Z).
    fn windows() -> Vec<HWND> {
        let mut list: Vec<HWND> = Vec::new();
        // SAFETY: la fonction de rappel ne fait qu'ajouter au Vec, qui vit pendant l'appel.
        unsafe { EnumWindows(Some(collect), &mut list as *mut Vec<HWND> as LPARAM) };
        list
    }

    fn foreground() -> HWND {
        // SAFETY: simple lecture.
        unsafe { GetForegroundWindow() }
    }

    /// Le fil courant doit avoir une file de messages pour `AttachThreadInput`.
    fn ensure_message_queue() {
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        // SAFETY: lecture sans retrait d'un éventuel message ; crée la file si besoin.
        unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
    }

    impl Desktop for WinDesktop {
        fn clients(&self) -> Result<Vec<Client>, WmError> {
            Ok(windows().into_iter().filter(|h| listed(*h)).enumerate().map(|(i, h)| client(h, i as i64)).collect())
        }

        fn active_window(&self) -> Result<Option<Client>, WmError> {
            let h = foreground();
            Ok((!h.is_null()).then(|| client(h, 0)))
        }

        fn focus(&self, target: &Client) -> Result<String, WmError> {
            let hwnd = parse_address(&target.address).ok_or_else(|| WmError::Parse(format!("bad window address {}", target.address)))? as HWND;
            let reached = || foreground() == hwnd;
            // SAFETY: appels de gestion de fenêtres sur une poignée qui peut avoir disparu (ils échouent alors sans effet).
            unsafe {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                // 1. Autorisé si Windows le permet déjà (verrou expiré, aucune fenêtre au premier plan…).
                SetForegroundWindow(hwnd);
                if reached() {
                    return Ok(String::new());
                }
                // 2. Rattachement bref à la file d'entrée du premier plan, sauf si ce programme ne répond plus.
                let fg = foreground();
                if !fg.is_null() && IsHungAppWindow(fg) == 0 {
                    ensure_message_queue();
                    let me = GetCurrentThreadId();
                    let them = GetWindowThreadProcessId(fg, std::ptr::null_mut());
                    if them != 0 && them != me && AttachThreadInput(me, them, 1) != 0 {
                        SetForegroundWindow(hwnd);
                        BringWindowToTop(hwnd);
                        AttachThreadInput(me, them, 0);
                    }
                    if reached() {
                        return Ok(" (via thread attach)".into());
                    }
                }
                // 3. Méthode du sélecteur de fenêtres.
                SwitchToThisWindow(hwnd, 1);
                sleep(Duration::from_millis(60));
                if reached() {
                    return Ok(" (via switch-to-window)".into());
                }
            }
            Err(WmError::Denied(format!(
                "Windows refused to bring {} to the front (focus lock). It may blink in the taskbar instead.",
                target.label()
            )))
        }

        fn launch(&self, command: &str) -> Result<(), WmError> {
            // `start ""` détache le programme lancé ; la commande est passée telle quelle (guillemets compris).
            Command::new("cmd")
                .raw_arg(format!("/C start \"\" {command}"))
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map(|_| ())
                .map_err(|e| WmError::Io(format!("cannot start \"{command}\": {e}")))
        }

        fn workspace(&self, _action: &Action) -> Result<String, WmError> {
            Err(WmError::Unsupported("virtual desktops are not supported on Windows; use app shortcuts".into()))
        }

        fn no_game_known(&self) -> Result<String, WmError> {
            Ok("no game window known yet: show an app from the game first".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_round_trip() {
        assert_eq!(address_of(0x1a2b), "0x1a2b");
        assert_eq!(parse_address("0x1a2b"), Some(0x1a2b));
        assert_eq!(parse_address("1a2b"), None);
    }

    #[test]
    fn exe_names() {
        assert_eq!(exe_stem(r"C:\Users\me\AppData\Local\Discord\app-1.0.9\Discord.exe"), "Discord");
        assert_eq!(exe_stem(r"C:\Program Files\Mozilla Firefox\firefox.exe"), "firefox");
        assert_eq!(exe_stem(""), "");
    }

    #[test]
    fn fullscreen_detection() {
        let monitor = (0, 0, 2560, 1440);
        assert!(covers((0, 0, 2560, 1440), monitor));
        assert!(covers((-8, -8, 2568, 1448), monitor), "maximised with borders past the edges");
        assert!(!covers((0, 0, 1280, 1440), monitor));
        let second = (2560, 0, 4480, 1080);
        assert!(covers((2560, 0, 4480, 1080), second));
        assert!(!covers((0, 0, 2560, 1440), second));
    }
}
