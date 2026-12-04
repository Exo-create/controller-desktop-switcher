//! Partie Windows de Raw Input : fenêtre cachée, inscription passive, rapports HID.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{addr_of, null, null_mut};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidP_GetCaps, HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps, HidP_Input, HidP_MaxUsageListLength, HIDP_CAPS,
    HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS,
};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, GetRawInputDeviceList, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
    RAWINPUTDEVICELIST, RAWINPUTHEADER, RIDEV_DEVNOTIFY, RIDEV_INPUTSINK, RIDI_DEVICEINFO, RIDI_PREPARSEDDATA, RID_DEVICE_INFO, RID_INPUT,
    RIM_TYPEHID,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetMessageW, GIDC_REMOVAL, MSG, WM_INPUT, WM_INPUT_DEVICE_CHANGE, WS_EX_TOOLWINDOW,
};

use super::{
    fix_range, to_pad, Axis, Layout, Report, PAGE_BUTTON, PAGE_GENERIC_DESKTOP, USAGE_GAMEPAD, USAGE_HAT, USAGE_JOYSTICK, USAGE_Z,
    VENDOR_SONY,
};
use crate::xinput::PadState;

/// Manettes suivies en même temps.
pub const MAX_PADS: u32 = 8;
/// Attente maximale de la mise en place (fenêtre cachée + inscription).
const START_TIMEOUT: Duration = Duration::from_secs(3);
/// Valeur d'erreur des fonctions Raw Input qui renvoient une taille.
const FAILED: u32 = u32::MAX;

/// Tampon aligné sur 8 octets : les structures Raw Input contiennent des pointeurs.
fn aligned(bytes: usize) -> Vec<u64> {
    vec![0u64; bytes.div_ceil(8).max(1)]
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Fabricant, produit, page et usage HID d'un périphérique Raw Input.
fn device_info(handle: HANDLE) -> Option<(u16, u16, u16, u16)> {
    // SAFETY: structure de la taille annoncée ; lecture seule d'informations sur le périphérique.
    unsafe {
        let mut info: RID_DEVICE_INFO = zeroed();
        info.cbSize = size_of::<RID_DEVICE_INFO>() as u32;
        let mut size = info.cbSize;
        let r = GetRawInputDeviceInfoW(handle, RIDI_DEVICEINFO, (&mut info as *mut RID_DEVICE_INFO).cast(), &mut size);
        if r == FAILED || r == 0 || info.dwType != RIM_TYPEHID {
            return None;
        }
        let hid = info.Anonymous.hid;
        Some((hid.dwVendorId as u16, hid.dwProductId as u16, hid.usUsagePage, hid.usUsage))
    }
}

/// Manette ou joystick (page Generic Desktop, usage Joystick ou Gamepad) ?
fn is_controller(page: u16, usage: u16) -> bool {
    page == PAGE_GENERIC_DESKTOP && (usage == USAGE_JOYSTICK || usage == USAGE_GAMEPAD)
}

fn display_name(vendor: u16, product: u16) -> String {
    let kind = if vendor == VENDOR_SONY { "PlayStation controller" } else { "HID controller" };
    format!("{kind} {vendor:04x}:{product:04x}")
}

struct ValueCap {
    link: u16,
    min: i32,
    max: i32,
}

/// Ce qu'il faut garder d'un périphérique pour décoder ses rapports.
struct Device {
    layout: Layout,
    name: String,
    preparsed: Vec<u64>,
    max_buttons: u32,
    hat: Option<ValueCap>,
    z: Option<ValueCap>,
}

fn covers(cap: &HIDP_VALUE_CAPS, usage: u16) -> bool {
    // SAFETY: le champ lu est celui qu'indique IsRange.
    unsafe {
        if cap.IsRange != 0 {
            (cap.Anonymous.Range.UsageMin..=cap.Anonymous.Range.UsageMax).contains(&usage)
        } else {
            cap.Anonymous.NotRange.Usage == usage
        }
    }
}

impl Device {
    fn open(handle: HANDLE) -> Option<Device> {
        let (vendor, product, page, usage) = device_info(handle)?;
        if !is_controller(page, usage) {
            return None;
        }
        // SAFETY: tailles demandées puis tampons alloués à ces tailles ; lecture seule.
        unsafe {
            let mut size = 0u32;
            GetRawInputDeviceInfoW(handle, RIDI_PREPARSEDDATA, null_mut(), &mut size);
            if size == 0 {
                return None;
            }
            let mut preparsed = aligned(size as usize);
            if GetRawInputDeviceInfoW(handle, RIDI_PREPARSEDDATA, preparsed.as_mut_ptr().cast(), &mut size) == FAILED {
                return None;
            }
            let pp = preparsed.as_ptr() as isize;
            let mut caps: HIDP_CAPS = zeroed();
            if HidP_GetCaps(pp, &mut caps) != HIDP_STATUS_SUCCESS {
                return None;
            }
            let mut count = caps.NumberInputValueCaps;
            let mut values: Vec<HIDP_VALUE_CAPS> = (0..count).map(|_| zeroed()).collect();
            if count > 0 && HidP_GetValueCaps(HidP_Input, values.as_mut_ptr(), &mut count, pp) == HIDP_STATUS_SUCCESS {
                values.truncate(usize::from(count));
            } else {
                values.clear();
            }
            let find = |usage: u16| {
                values.iter().find(|c| c.UsagePage == PAGE_GENERIC_DESKTOP && covers(c, usage)).map(|c| {
                    let (min, max) = fix_range(c.LogicalMin, c.LogicalMax, c.BitSize);
                    ValueCap { link: c.LinkCollection, min, max }
                })
            };
            let (hat, z) = (find(USAGE_HAT), find(USAGE_Z));
            let max_buttons = HidP_MaxUsageListLength(HidP_Input, PAGE_BUTTON, pp);
            Some(Device { layout: Layout::for_vendor(vendor), name: display_name(vendor, product), preparsed, max_buttons, hat, z })
        }
    }

    /// Décode un rapport d'entrée.
    fn decode(&self, report: &mut [u8]) -> PadState {
        let pp = self.preparsed.as_ptr() as isize;
        let len = report.len() as u32;
        let mut parsed = Report::default();
        let mut usages = vec![0u16; self.max_buttons as usize];
        let mut count = self.max_buttons;
        // SAFETY: tampons de la taille annoncée ; le rapport vient de GetRawInputData pour ce périphérique.
        unsafe {
            if count > 0
                && HidP_GetUsages(HidP_Input, PAGE_BUTTON, 0, usages.as_mut_ptr(), &mut count, pp, report.as_mut_ptr(), len)
                    == HIDP_STATUS_SUCCESS
            {
                parsed.buttons = usages[..count as usize].to_vec();
            }
            let value = |cap: &ValueCap, usage: u16| {
                let mut v = 0u32;
                (HidP_GetUsageValue(HidP_Input, PAGE_GENERIC_DESKTOP, cap.link, usage, &mut v, pp, report.as_ptr(), len)
                    == HIDP_STATUS_SUCCESS)
                    .then_some(Axis { value: v as i32, min: cap.min, max: cap.max })
            };
            parsed.hat = self.hat.as_ref().and_then(|c| value(c, USAGE_HAT));
            parsed.z = self.z.as_ref().and_then(|c| value(c, USAGE_Z));
        }
        to_pad(self.layout, &parsed)
    }
}

struct Slot {
    handle: usize,
    name: String,
    state: PadState,
}

type Slots = Arc<Mutex<Vec<Option<Slot>>>>;

/// Manettes lues par Raw Input : état courant de chaque emplacement, mis à jour par un fil
/// qui reçoit les rapports HID.
pub struct RawInputSource {
    slots: Slots,
}

impl RawInputSource {
    /// Crée la fenêtre cachée et s'inscrit (lecture passive, même en arrière-plan).
    pub fn start() -> Result<RawInputSource, String> {
        let slots: Slots = Arc::new(Mutex::new((0..MAX_PADS).map(|_| None).collect()));
        let (tx, rx) = mpsc::channel();
        let shared = Arc::clone(&slots);
        std::thread::Builder::new()
            .name("raw-input".into())
            .spawn(move || message_loop(&shared, &tx))
            .map_err(|e| format!("cannot start the Raw Input thread: {e}"))?;
        rx.recv_timeout(START_TIMEOUT).map_err(|_| "Raw Input did not start in time".to_string())??;
        Ok(RawInputSource { slots })
    }

    pub fn slots(&self) -> u32 {
        MAX_PADS
    }

    pub fn read(&self, slot: u32) -> Option<PadState> {
        let guard = self.slots.lock().ok()?;
        guard.get(slot as usize)?.as_ref().map(|s| s.state)
    }

    pub fn name(&self, slot: u32) -> String {
        let named = self.slots.lock().ok().and_then(|g| g.get(slot as usize).and_then(|s| s.as_ref().map(|s| s.name.clone())));
        named.unwrap_or_else(|| format!("HID #{}", slot + 1))
    }
}

fn message_loop(slots: &Slots, ready: &mpsc::Sender<Result<(), String>>) {
    let class = wide("STATIC");
    let title = wide("cds raw input");
    // SAFETY: fenêtre jamais affichée (pas de WS_VISIBLE), créée et utilisée sur ce fil seulement.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    if hwnd.is_null() {
        let _ = ready.send(Err(format!("cannot create the hidden Raw Input window: {}", std::io::Error::last_os_error())));
        return;
    }
    // Inscription passive : INPUTSINK (aussi en arrière-plan), DEVNOTIFY (débranchements).
    // Jamais RIDEV_NOLEGACY : les autres programmes, dont le jeu, reçoivent tout comme avant.
    let wanted = [USAGE_JOYSTICK, USAGE_GAMEPAD].map(|usage| RAWINPUTDEVICE {
        usUsagePage: PAGE_GENERIC_DESKTOP,
        usUsage: usage,
        dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
        hwndTarget: hwnd,
    });
    // SAFETY: tableau valide de deux structures de la taille annoncée.
    let ok = unsafe { RegisterRawInputDevices(wanted.as_ptr(), wanted.len() as u32, size_of::<RAWINPUTDEVICE>() as u32) };
    if ok == 0 {
        let _ = ready.send(Err(format!("Raw Input registration failed: {}", std::io::Error::last_os_error())));
        return;
    }
    let _ = ready.send(Ok(()));

    let mut devices: HashMap<usize, Option<Device>> = HashMap::new();
    // SAFETY: boucle de messages classique du fil qui possède la fenêtre.
    unsafe {
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            match msg.message {
                WM_INPUT => on_input(msg.lParam as HRAWINPUT, &mut devices, slots),
                WM_INPUT_DEVICE_CHANGE if msg.wParam as u32 == GIDC_REMOVAL => {
                    let handle = msg.lParam as usize;
                    devices.remove(&handle);
                    if let Ok(mut guard) = slots.lock() {
                        for s in guard.iter_mut() {
                            if s.as_ref().is_some_and(|s| s.handle == handle) {
                                *s = None;
                            }
                        }
                    }
                }
                _ => {}
            }
            // Traitement par défaut (nettoyage de WM_INPUT par le système).
            DispatchMessageW(&msg);
        }
    }
}

/// Un message WM_INPUT : décode le dernier rapport et met à jour l'emplacement de la manette.
fn on_input(input: HRAWINPUT, devices: &mut HashMap<usize, Option<Device>>, slots: &Slots) {
    let header = size_of::<RAWINPUTHEADER>() as u32;
    let mut size = 0u32;
    // SAFETY: première demande = taille seulement ; puis tampon aligné de cette taille.
    let mut buf = unsafe {
        if GetRawInputData(input, RID_INPUT, null_mut(), &mut size, header) != 0 || size == 0 {
            return;
        }
        let mut buf = aligned(size as usize);
        if GetRawInputData(input, RID_INPUT, buf.as_mut_ptr().cast::<c_void>(), &mut size, header) == FAILED {
            return;
        }
        buf
    };
    // Lecture de l'en-tête et de la place du rapport, sans garder de référence dans le tampon.
    let (kind, device, each, count, offset) = {
        let raw = buf.as_ptr().cast::<RAWINPUT>();
        // SAFETY: le tampon contient une structure RAWINPUT complète écrite par le système.
        unsafe {
            let hid = addr_of!((*raw).data.hid);
            let data = addr_of!((*hid).bRawData) as usize - buf.as_ptr() as usize;
            ((*raw).header.dwType, (*raw).header.hDevice, (*hid).dwSizeHid as usize, (*hid).dwCount as usize, data)
        }
    };
    if kind != RIM_TYPEHID || each == 0 || count == 0 {
        return;
    }
    let handle = device as usize;
    let Some(dev) = devices.entry(handle).or_insert_with(|| Device::open(device)) else { return };
    let start = offset + (count - 1) * each;
    if start + each > size as usize {
        return;
    }
    // SAFETY: vue en octets du tampon possédé ; bornes vérifiées ci-dessus.
    let bytes = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), buf.len() * 8) };
    let state = dev.decode(&mut bytes[start..start + each]);
    let Ok(mut guard) = slots.lock() else { return };
    if let Some(slot) = guard.iter_mut().flatten().find(|s| s.handle == handle) {
        slot.state = state;
    } else if let Some(free) = guard.iter_mut().find(|s| s.is_none()) {
        *free = Some(Slot { handle, name: format!("{} ({})", dev.name, dev.layout.name()), state });
    }
}

/// Manette vue par Raw Input (pour les listes et diagnostics).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSummary {
    pub vendor: u16,
    pub product: u16,
    pub layout: Layout,
}

/// Manettes HID branchées, sans s'inscrire à rien (lecture de la liste du système).
pub fn list_devices() -> Vec<DeviceSummary> {
    let item = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut n = 0u32;
    // SAFETY: première demande = nombre seulement ; puis tableau de cette taille.
    let list = unsafe {
        if GetRawInputDeviceList(null_mut(), &mut n, item) == FAILED || n == 0 {
            return Vec::new();
        }
        let mut list: Vec<RAWINPUTDEVICELIST> = (0..n).map(|_| zeroed()).collect();
        let got = GetRawInputDeviceList(list.as_mut_ptr(), &mut n, item);
        if got == FAILED {
            return Vec::new();
        }
        list.truncate(got as usize);
        list
    };
    list.iter()
        .filter(|d| d.dwType == RIM_TYPEHID)
        .filter_map(|d| device_info(d.hDevice))
        .filter(|&(_, _, page, usage)| is_controller(page, usage))
        .map(|(vendor, product, _, _)| DeviceSummary { vendor, product, layout: Layout::for_vendor(vendor) })
        .collect()
}

impl DeviceSummary {
    pub fn name(&self) -> String {
        format!("{} ({})", display_name(self.vendor, self.product), self.layout.name())
    }
}
