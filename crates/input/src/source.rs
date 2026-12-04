//! Source des manettes sous Windows : XInput (interrogé) ou Raw Input (rapports HID).
//!
//! Les deux donnent le même état (`PadState`) par emplacement : le service,
//! l'interface et le diagnostic n'ont pas à savoir laquelle est utilisée.

use crate::xinput::PadState;

pub trait PadSource {
    /// Nombre d'emplacements.
    fn slots(&self) -> u32;
    /// État de l'emplacement, `None` s'il est vide.
    fn read(&self, slot: u32) -> Option<PadState>;
    /// Nom lisible de la manette de cet emplacement.
    fn name(&self, slot: u32) -> String;
}

/// XInput : quatre emplacements, interrogés.
#[cfg(windows)]
pub struct XInputSource;

#[cfg(windows)]
impl PadSource for XInputSource {
    fn slots(&self) -> u32 {
        crate::xinput::SLOTS
    }

    fn read(&self, slot: u32) -> Option<PadState> {
        crate::xinput::read(slot)
    }

    fn name(&self, slot: u32) -> String {
        let kind = crate::xinput::subtype(slot).map(crate::xinput::subtype_name).unwrap_or("controller");
        format!("XInput #{} ({kind})", slot + 1)
    }
}

#[cfg(windows)]
impl PadSource for crate::rawinput::RawInputSource {
    fn slots(&self) -> u32 {
        crate::rawinput::RawInputSource::slots(self)
    }

    fn read(&self, slot: u32) -> Option<PadState> {
        crate::rawinput::RawInputSource::read(self, slot)
    }

    fn name(&self, slot: u32) -> String {
        crate::rawinput::RawInputSource::name(self, slot)
    }
}

/// Ouvre la source choisie dans la configuration (`raw_input` : Raw Input, sinon XInput).
#[cfg(windows)]
pub fn open(raw_input: bool) -> Result<Box<dyn PadSource>, String> {
    if raw_input {
        Ok(Box::new(crate::rawinput::RawInputSource::start()?))
    } else {
        Ok(Box::new(XInputSource))
    }
}

/// Nom court de la source, pour les journaux.
pub fn source_name(raw_input: bool) -> &'static str {
    if raw_input {
        "Raw Input (HID)"
    } else {
        "XInput"
    }
}
