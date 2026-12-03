//! Décodage des `struct input_event` lus depuis `/dev/input/eventN`.

use std::mem::size_of;

/// Un événement evdev brut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawEvent {
    pub sec: i64,
    pub usec: i64,
    pub type_: u16,
    pub code: u16,
    pub value: i32,
}

impl RawEvent {
    /// Horodatage du noyau en millisecondes (horloge du périphérique).
    pub fn time_ms(&self) -> u64 {
        (self.sec.max(0) as u64) * 1000 + (self.usec.max(0) as u64) / 1000
    }
}

/// Taille d'un `input_event` sur cette architecture (24 octets en 64 bits).
pub const EVENT_SIZE: usize = size_of::<libc::input_event>();

/// Décode un tampon d'octets ; un reste incomplet est ignoré.
pub fn decode_events(buf: &[u8]) -> Vec<RawEvent> {
    buf.chunks_exact(EVENT_SIZE)
        .map(|chunk| {
            // SAFETY: chunk fait exactement EVENT_SIZE octets ; read_unaligned
            // n'exige pas d'alignement et input_event est un type C simple.
            let ev: libc::input_event = unsafe { std::ptr::read_unaligned(chunk.as_ptr().cast()) };
            RawEvent {
                sec: ev.time.tv_sec as i64,
                usec: ev.time.tv_usec as i64,
                type_: ev.type_,
                code: ev.code,
                value: ev.value,
            }
        })
        .collect()
}

/// Encode un événement (uniquement pour les tests : simuler un flux evdev
/// dans un tube, jamais pour écrire vers un périphérique).
#[cfg(test)]
pub(crate) fn encode_event(sec: i64, usec: i64, type_: u16, code: u16, value: i32) -> Vec<u8> {
    let mut ev: libc::input_event = unsafe { std::mem::zeroed() };
    ev.time.tv_sec = sec as _;
    ev.time.tv_usec = usec as _;
    ev.type_ = type_;
    ev.code = code;
    ev.value = value;
    // SAFETY: input_event est un type C simple ; on copie ses octets.
    let bytes = unsafe { std::slice::from_raw_parts((&ev as *const libc::input_event).cast::<u8>(), EVENT_SIZE) };
    bytes.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes::{BTN_THUMBR, EV_KEY, EV_SYN};

    #[test]
    fn decodes_events_and_ignores_partial_tail() {
        let mut buf = encode_event(12, 345_678, EV_KEY, BTN_THUMBR, 1);
        buf.extend(encode_event(12, 400_000, EV_SYN, 0, 0));
        buf.extend([1, 2, 3]);
        let evs = decode_events(&buf);
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0], RawEvent { sec: 12, usec: 345_678, type_: EV_KEY, code: BTN_THUMBR, value: 1 });
        assert_eq!(evs[0].time_ms(), 12_345);
        assert_eq!(evs[1].type_, EV_SYN);
    }

    #[test]
    fn empty_buffer() {
        assert!(decode_events(&[]).is_empty());
    }
}
