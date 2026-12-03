//! Surveillance de `/dev/input` (inotify) : prévient quand une manette apparaît,
//! disparaît ou change de droits, sans interrogation périodique.

use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::path::Path;

pub struct HotplugWatcher {
    file: File,
}

impl HotplugWatcher {
    /// Surveille `/dev/input`.
    pub fn new() -> io::Result<Self> {
        Self::watch(Path::new("/dev/input"))
    }

    /// Surveille un dossier quelconque (utilisé par les tests).
    pub fn watch(dir: &Path) -> io::Result<Self> {
        // SAFETY: inotify_init1 renvoie un nouveau descripteur ou -1.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: fd est valide et nous en devenons propriétaires.
        let file = unsafe { File::from_raw_fd(fd) };
        let path = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()).map_err(|_| io::ErrorKind::InvalidInput)?;
        let mask = libc::IN_CREATE | libc::IN_ATTRIB | libc::IN_DELETE;
        // SAFETY: path est une chaîne C valide ; fd est valide.
        if unsafe { libc::inotify_add_watch(fd, path.as_ptr(), mask) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { file })
    }

    pub fn fd(&self) -> RawFd {
        self.file.as_raw_fd()
    }

    /// Vide les notifications en attente ; renvoie vrai s'il y en avait.
    pub fn drain(&mut self) -> bool {
        let mut buf = [0u8; 4096];
        let mut any = false;
        loop {
            match self.file.read(&mut buf) {
                Ok(0) => break,
                Ok(_) => any = true,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux::wait_readable;

    #[test]
    fn notifies_when_a_node_appears() {
        let dir = std::env::temp_dir().join(format!("cds-hotplug-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut w = HotplugWatcher::watch(&dir).unwrap();
        assert_eq!(wait_readable(&[w.fd()], 0).unwrap(), vec![false]);
        assert!(!w.drain());
        std::fs::write(dir.join("event99"), b"").unwrap();
        assert_eq!(wait_readable(&[w.fd()], 1000).unwrap(), vec![true]);
        assert!(w.drain());
        assert!(!w.drain(), "tout est consommé");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_directory_is_an_error() {
        assert!(HotplugWatcher::watch(Path::new("/chemin/inexistant/cds")).is_err());
    }
}
