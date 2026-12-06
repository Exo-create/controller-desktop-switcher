//! Contrôle du service sous Windows, partagé par `cds-daemon` et `cds`.
//!
//! - une seule instance (mutex nommé) ;
//! - arrêt propre demandé par un événement nommé (aucun processus tué) ;
//! - démarrage avec Windows : valeur dans `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` ;
//! - journal : `%LOCALAPPDATA%\controller-desktop-switcher\cds-daemon.log`.
//!
//! Les fonctions pures (chemins, ligne de commande, rotation) sont testées partout.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub mod capture;
pub mod locale;
pub mod notify;
pub mod update;

/// Nom du dossier de l'application (configuration, journal).
pub const APP_DIR: &str = "controller-desktop-switcher";
/// Nom de la valeur de démarrage automatique.
pub const RUN_VALUE: &str = "ControllerDesktopSwitcher";
/// Mutex d'instance unique et événement d'arrêt (session de l'utilisateur).
pub const MUTEX_NAME: &str = "Local\\cds-daemon-instance";
pub const STOP_EVENT_NAME: &str = "Local\\cds-daemon-stop";
/// Taille au-delà de laquelle le journal est mis de côté (`.old`) au démarrage.
pub const LOG_MAX_BYTES: u64 = 1024 * 1024;

/// Fichier journal du service, d'après `%LOCALAPPDATA%`.
pub fn log_path(local_app_data: Option<&Path>) -> Option<PathBuf> {
    Some(local_app_data?.join(APP_DIR).join("cds-daemon.log"))
}

/// Ligne enregistrée dans la clé Run : le lanceur sans fenêtre, entre guillemets.
pub fn run_command(launcher: &Path) -> String {
    format!("\"{}\"", launcher.display())
}

/// Le journal doit-il être mis de côté avant d'écrire ?
pub fn needs_rotation(size: u64) -> bool {
    size > LOG_MAX_BYTES
}

/// Exécutable du service à côté de l'exécutable courant (`cds.exe` → `cds-daemon.exe`).
pub fn sibling_exe(current: &Path, name: &str) -> PathBuf {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    current.parent().map(|d| d.join(&file)).unwrap_or_else(|| PathBuf::from(file))
}

/// Journal dans un fichier, borné : au-delà de `LOG_MAX_BYTES`, le fichier devient
/// `.log.old` (l'ancien `.old` est remplacé) et un nouveau commence. Deux fichiers au plus.
pub struct FileLog {
    path: PathBuf,
    file: Option<File>,
    size: u64,
}

impl FileLog {
    pub fn open(path: &Path) -> FileLog {
        let mut log = FileLog { path: path.to_path_buf(), file: None, size: 0 };
        log.reopen();
        if needs_rotation(log.size) {
            log.rotate();
        }
        log
    }

    fn reopen(&mut self) {
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        self.file = OpenOptions::new().create(true).append(true).open(&self.path).ok(); // no_grab: allowed (log file, not a device)
        self.size = fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
    }

    fn rotate(&mut self) {
        self.file = None;
        let _ = fs::rename(&self.path, self.path.with_extension("log.old"));
        self.reopen();
    }

    /// Écrit une ligne ; les erreurs d'écriture sont ignorées (le journal ne doit jamais arrêter le service).
    pub fn line(&mut self, text: &str) {
        if needs_rotation(self.size + text.len() as u64 + 1) {
            self.rotate();
        }
        if let Some(f) = self.file.as_mut() {
            if writeln!(f, "{text}").is_ok() {
                self.size += text.len() as u64 + 1;
            }
        }
    }
}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_SZ,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, OpenEventW, OpenMutexW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, SYNCHRONIZATION_SYNCHRONIZE,
    };

    use super::{run_command, sibling_exe, MUTEX_NAME, RUN_VALUE, STOP_EVENT_NAME};

    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// Poignées gardées tant que le service tourne.
    pub struct Instance {
        mutex: HANDLE,
        stop: HANDLE,
    }

    // SAFETY: poignées noyau, utilisables depuis n'importe quel fil.
    unsafe impl Send for Instance {}

    impl Instance {
        /// Prend l'instance unique. Erreur si le service tourne déjà.
        pub fn acquire() -> Result<Instance, String> {
            let name = wide(MUTEX_NAME);
            // SAFETY: création d'un mutex nommé de la session ; on vérifie l'erreur juste après.
            let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
            if mutex.is_null() {
                return Err("cannot create the single-instance lock".into());
            }
            // SAFETY: lecture de la dernière erreur du fil.
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                // SAFETY: on rend la poignée inutile.
                unsafe { CloseHandle(mutex) };
                return Err("cds-daemon is already running (one instance at a time). Stop it with: cds-daemon stop".into());
            }
            let ev = wide(STOP_EVENT_NAME);
            // SAFETY: événement nommé à remise à zéro manuelle, initialement non signalé.
            let stop = unsafe { CreateEventW(std::ptr::null(), 1, 0, ev.as_ptr()) };
            if stop.is_null() {
                // SAFETY: fermeture de la poignée créée plus haut.
                unsafe { CloseHandle(mutex) };
                return Err("cannot create the stop event".into());
            }
            Ok(Instance { mutex, stop })
        }

        /// Arrêt demandé (par `cds-daemon stop` ou par `cds`) ?
        pub fn stop_requested(&self) -> bool {
            // SAFETY: attente nulle sur une poignée valide.
            unsafe { WaitForSingleObject(self.stop, 0) == WAIT_OBJECT_0 }
        }
    }

    impl Drop for Instance {
        fn drop(&mut self) {
            // SAFETY: poignées obtenues dans `acquire`.
            unsafe {
                CloseHandle(self.stop);
                CloseHandle(self.mutex);
            }
        }
    }

    /// Le service tourne-t-il (mutex présent) ?
    pub fn is_running() -> bool {
        let name = wide(MUTEX_NAME);
        // SAFETY: ouverture en lecture seule d'un objet nommé, fermée aussitôt.
        unsafe {
            let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
            if h.is_null() {
                return false;
            }
            CloseHandle(h);
            true
        }
    }

    /// Demande l'arrêt propre du service.
    pub fn request_stop() -> Result<(), String> {
        let name = wide(STOP_EVENT_NAME);
        // SAFETY: ouverture de l'événement nommé puis signal, poignée fermée ensuite.
        unsafe {
            let h = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
            if h.is_null() {
                return Err("the service is not running".into());
            }
            let ok = SetEvent(h);
            CloseHandle(h);
            if ok == 0 {
                return Err("cannot signal the service to stop".into());
            }
        }
        Ok(())
    }

    /// Lance le service en arrière-plan, sans fenêtre.
    pub fn spawn_background(daemon: &Path) -> Result<(), String> {
        /// Priorité normale, explicitement : lancé par une mise à jour en priorité basse, le
        /// service en hériterait et pourrait rater des appuis pendant un jeu.
        const NORMAL_PRIORITY_CLASS: u32 = 0x0000_0020;
        Command::new(daemon)
            .arg("--background")
            .creation_flags(CREATE_NO_WINDOW | NORMAL_PRIORITY_CLASS)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("cannot start {}: {e}", daemon.display()))
    }

    /// Démarre le service (sans attendre) et l'inscrit au démarrage de Windows.
    /// `current_exe` : un exécutable du même dossier (`cds.exe` ou `cds-daemon.exe`).
    pub fn start_service(current_exe: &Path) -> Result<(), String> {
        set_autostart(Some(&sibling_exe(current_exe, "cds-service")))?;
        if !is_running() {
            spawn_background(&sibling_exe(current_exe, "cds-daemon"))?;
        }
        Ok(())
    }

    /// Demande l'arrêt (sans attendre) et retire le démarrage avec Windows.
    pub fn stop_service() -> Result<(), String> {
        set_autostart(None)?;
        if is_running() {
            request_stop()?;
        }
        Ok(())
    }

    /// Attend jusqu'à 3 s que le service soit lancé (`true`) ou arrêté (`false`).
    pub fn wait_running(want: bool) -> bool {
        for _ in 0..30 {
            if is_running() == want {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        false
    }

    /// Texte d'une valeur de `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion` (lecture seule).
    fn windows_info(name: &str) -> Option<String> {
        let key = wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
        let value = wide(name);
        let mut buf = [0u16; 256];
        let mut size = std::mem::size_of_val(&buf) as u32;
        // SAFETY: tampon de la taille annoncée ; lecture seule du registre.
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if r != 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    /// Version de Windows : « Windows 11 23H2 (build 22631) ». Le registre dit encore
    /// « Windows 10 » sous Windows 11 : le numéro de build tranche (22000 et plus).
    pub fn windows_version() -> String {
        let product = windows_info("ProductName").unwrap_or_else(|| "Windows".into());
        let build = windows_info("CurrentBuildNumber").unwrap_or_default();
        let display = windows_info("DisplayVersion").unwrap_or_default();
        let product =
            if build.parse::<u32>().is_ok_and(|b| b >= 22000) { product.replacen("Windows 10", "Windows 11", 1) } else { product };
        format!("{product} {display} (build {build})")
    }

    /// Démarrage avec Windows activé ?
    pub fn autostart_enabled() -> bool {
        let key = wide(RUN_KEY);
        let value = wide(RUN_VALUE);
        let mut size: u32 = 0;
        // SAFETY: requête de taille seulement (tampon nul).
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            )
        };
        r == 0
    }

    /// Active (avec le chemin du lanceur `cds-service.exe`) ou désactive le démarrage avec Windows,
    /// pour l'utilisateur courant seulement.
    pub fn set_autostart(launcher: Option<&Path>) -> Result<(), String> {
        let key = wide(RUN_KEY);
        let value = wide(RUN_VALUE);
        // SAFETY: écriture / suppression d'une valeur de la clé Run de l'utilisateur.
        let r = unsafe {
            match launcher {
                Some(path) => {
                    let data = wide(&run_command(path));
                    RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32)
                }
                None => {
                    let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr());
                    if r == 2 {
                        0
                    } else {
                        r
                    }
                }
            }
        };
        if r == 0 {
            Ok(())
        } else {
            Err(format!("cannot change the Windows startup entry (error {r})"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        let p = log_path(Some(Path::new("/tmp/Local"))).unwrap();
        assert!(p.ends_with("controller-desktop-switcher/cds-daemon.log"));
        assert_eq!(log_path(None), None);
        assert_eq!(run_command(Path::new("C:/Apps/cds/cds-service.exe")), "\"C:/Apps/cds/cds-service.exe\"");
        let daemon = sibling_exe(Path::new("/opt/cds/cds"), "cds-daemon");
        assert_eq!(daemon.parent(), Some(Path::new("/opt/cds")));
    }

    #[test]
    fn file_log_stays_bounded() {
        let dir = std::env::temp_dir().join(format!("cds-filelog-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("sub/cds-daemon.log");
        let mut log = FileLog::open(&path);
        let line = "x".repeat(1000);
        for _ in 0..(LOG_MAX_BYTES as usize / 1000) * 2 + 50 {
            log.line(&line);
        }
        let size = |p: &Path| fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        assert!(size(&path) <= LOG_MAX_BYTES, "current file bounded");
        assert!(size(&path.with_extension("log.old")) <= LOG_MAX_BYTES, "one old file, bounded");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 2, "never more than two files");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation() {
        assert!(!needs_rotation(1000));
        assert!(needs_rotation(LOG_MAX_BYTES + 1));
    }
}
