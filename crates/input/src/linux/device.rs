//! Ouverture passive d'un nœud evdev.
//!
//! Seuls des ioctl de LECTURE sont construits ici (direction `_IOC_READ`).
//! Le test `read_only_ioctls` vérifie qu'aucune requête d'écriture ne peut
//! être formée par ce module.

use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use super::decode::{decode_events, RawEvent, EVENT_SIZE};

const IOC_READ: u32 = 2;

/// Requête ioctl en lecture du groupe evdev ('E'), encodage générique Linux
/// (x86, x86_64, arm, aarch64, riscv).
const fn ioc_read(nr: u32, size: u32) -> u32 {
    (IOC_READ << 30) | (size << 16) | ((b'E' as u32) << 8) | nr
}

const fn eviocgname(len: u32) -> u32 {
    ioc_read(0x06, len)
}
const fn eviocgkey(len: u32) -> u32 {
    ioc_read(0x18, len)
}
const fn eviocgabs(abs: u32) -> u32 {
    ioc_read(0x40 + abs, std::mem::size_of::<libc::input_absinfo>() as u32)
}

/// Plage d'un axe (gâchette, joystick).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbsInfo {
    pub code: u16,
    pub value: i32,
    pub min: i32,
    pub max: i32,
    pub fuzz: i32,
    pub flat: i32,
    pub resolution: i32,
}

/// Nœud evdev ouvert en lecture seule et non bloquante. Jamais capturé.
#[derive(Debug)]
pub struct PassiveDevice {
    file: File,
    path: PathBuf,
    pending: Vec<u8>,
}

impl PassiveDevice {
    /// Ouvre en `O_RDONLY | O_NONBLOCK | O_CLOEXEC`.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&path)?;
        Ok(Self { file, path, pending: Vec::new() })
    }

    /// Pour les tests : lire un flux evdev simulé depuis n'importe quel descripteur (un tube).
    pub fn from_file(file: File, path: PathBuf) -> Self {
        Self { file, path, pending: Vec::new() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn fd(&self) -> RawFd {
        self.file.as_raw_fd()
    }

    /// Vérifie, auprès du noyau, que le descripteur est bien en lecture seule.
    pub fn is_read_only(&self) -> io::Result<bool> {
        // SAFETY: fcntl(F_GETFL) sur un descripteur valide, sans effet de bord.
        let flags = unsafe { libc::fcntl(self.fd(), libc::F_GETFL) };
        if flags < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(flags & libc::O_ACCMODE == libc::O_RDONLY)
    }

    /// Lit tous les événements disponibles sans bloquer.
    /// Renvoie une erreur `ENODEV` quand la manette est débranchée.
    pub fn read_events(&mut self) -> io::Result<Vec<RawEvent>> {
        let mut buf = [0u8; EVENT_SIZE * 64];
        loop {
            match self.file.read(&mut buf) {
                // Fin de flux : un nœud evdev ne la renvoie jamais en temps normal.
                // On la traite comme un débranchement plutôt que de reboucler à vide.
                // Les événements déjà reçus sont rendus d'abord ; l'appel suivant signale la fin.
                Ok(0) if self.pending.len() >= EVENT_SIZE => break,
                Ok(0) => return Err(io::Error::from_raw_os_error(libc::ENODEV)),
                Ok(n) => self.pending.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
            if self.pending.len() >= EVENT_SIZE * 1024 {
                break;
            }
        }
        let whole = self.pending.len() / EVENT_SIZE * EVENT_SIZE;
        let events = decode_events(&self.pending[..whole]);
        self.pending.drain(..whole);
        Ok(events)
    }

    /// Nom annoncé par le pilote (ioctl EVIOCGNAME).
    pub fn name(&self) -> io::Result<String> {
        let mut buf = [0u8; 256];
        // SAFETY: le noyau écrit au plus buf.len() octets dans buf.
        let n = unsafe { libc::ioctl(self.fd(), eviocgname(buf.len() as u32) as _, buf.as_mut_ptr()) };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        Ok(String::from_utf8_lossy(&buf[..end]).into_owned())
    }

    /// Plage d'un axe (ioctl EVIOCGABS).
    pub fn abs_info(&self, code: u16) -> io::Result<AbsInfo> {
        // SAFETY: input_absinfo est un type C simple, rempli par le noyau.
        let mut info: libc::input_absinfo = unsafe { std::mem::zeroed() };
        let r = unsafe { libc::ioctl(self.fd(), eviocgabs(u32::from(code)) as _, &mut info) };
        if r < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(AbsInfo {
            code,
            value: info.value,
            min: info.minimum,
            max: info.maximum,
            fuzz: info.fuzz,
            flat: info.flat,
            resolution: info.resolution,
        })
    }

    /// Boutons actuellement enfoncés (ioctl EVIOCGKEY), pour resynchroniser après une perte.
    pub fn pressed_keys(&self) -> io::Result<Vec<u16>> {
        let mut bits = [0u8; 0x300 / 8];
        // SAFETY: le noyau écrit au plus bits.len() octets.
        let r = unsafe { libc::ioctl(self.fd(), eviocgkey(bits.len() as u32) as _, bits.as_mut_ptr()) };
        if r < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(bits
            .iter()
            .enumerate()
            .flat_map(|(i, byte)| (0..8).filter(move |b| byte & (1 << b) != 0).map(move |b| (i * 8 + b) as u16))
            .collect())
    }
}

/// Attend qu'au moins un descripteur soit lisible. `timeout_ms < 0` : sans limite.
/// Renvoie, pour chaque descripteur, s'il est lisible (ou en erreur / raccroché).
pub fn wait_readable(fds: &[RawFd], timeout_ms: i32) -> io::Result<Vec<bool>> {
    let mut pfds: Vec<libc::pollfd> = fds.iter().map(|&fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
    loop {
        // SAFETY: pfds est un tableau valide de pfds.len() éléments.
        let r = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, timeout_ms) };
        if r < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        return Ok(pfds.iter().map(|p| p.revents != 0).collect());
    }
}

/// Horloge monotone en millisecondes, insensible aux changements d'heure.
///
/// Les gestes sont horodatés avec cette horloge au moment de la lecture,
/// plutôt qu'avec l'horodatage evdev (CLOCK_REALTIME par défaut). Le service
/// se réveille dès qu'un événement arrive, donc l'écart est inférieur à la milliseconde.
pub fn monotonic_ms() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime remplit ts.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes::{BTN_THUMBR, EV_KEY, EV_SYN};
    use crate::linux::decode::encode_event;
    use std::io::Write;
    use std::os::fd::FromRawFd;

    fn pipe() -> (File, File) {
        let mut fds = [0; 2];
        // SAFETY: pipe2 remplit deux descripteurs valides.
        let r = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) };
        assert_eq!(r, 0);
        unsafe { (File::from_raw_fd(fds[0]), File::from_raw_fd(fds[1])) }
    }

    #[test]
    fn read_only_ioctls() {
        for req in [eviocgname(256), eviocgkey(96), eviocgabs(0), eviocgabs(0x3f)] {
            assert_eq!(req >> 30, IOC_READ, "requête {req:#x} non en lecture");
            assert_eq!((req >> 8) & 0xff, u32::from(b'E'));
        }
        // Valeurs connues (x86_64) : EVIOCGNAME(256) = 0x81004506, EVIOCGABS(0) = 0x80184540.
        assert_eq!(eviocgname(256), 0x8100_4506);
        assert_eq!(eviocgabs(0), 0x8018_4540);
    }

    #[test]
    fn reads_events_from_stream_including_split_writes() {
        let (r, mut w) = pipe();
        let mut dev = PassiveDevice::from_file(r, "/test".into());
        assert!(dev.read_events().unwrap().is_empty());

        let mut bytes = encode_event(1, 0, EV_KEY, BTN_THUMBR, 1);
        bytes.extend(encode_event(1, 10, EV_SYN, 0, 0));
        // Écriture coupée au milieu d'un événement.
        w.write_all(&bytes[..30]).unwrap();
        let first = dev.read_events().unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].code, BTN_THUMBR);
        w.write_all(&bytes[30..]).unwrap();
        let second = dev.read_events().unwrap();
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].type_, EV_SYN);
    }

    #[test]
    fn end_of_stream_is_reported_as_unplugged() {
        let (r, w) = pipe();
        let mut dev = PassiveDevice::from_file(r, "/test".into());
        let mut w = w;
        w.write_all(&encode_event(0, 0, EV_KEY, BTN_THUMBR, 1)).unwrap();
        drop(w);
        // L'événement envoyé avant la fermeture n'est pas perdu…
        assert_eq!(dev.read_events().unwrap().len(), 1);
        // … puis la fin de flux est signalée comme un débranchement.
        let err = dev.read_events().unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::ENODEV));
    }

    #[test]
    fn poll_wakes_only_when_data_arrives() {
        let (r, mut w) = pipe();
        let fd = r.as_raw_fd();
        assert_eq!(wait_readable(&[fd], 0).unwrap(), vec![false]);
        w.write_all(&encode_event(0, 0, EV_KEY, BTN_THUMBR, 1)).unwrap();
        assert_eq!(wait_readable(&[fd], 1000).unwrap(), vec![true]);
    }

    #[test]
    fn read_only_check_on_pipe_ends() {
        let (r, w) = pipe();
        assert!(PassiveDevice::from_file(r, "/r".into()).is_read_only().unwrap());
        assert!(!PassiveDevice::from_file(w, "/w".into()).is_read_only().unwrap());
    }

    #[test]
    fn open_missing_device_fails_cleanly() {
        let err = PassiveDevice::open("/dev/input/event_inexistant").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }
}
