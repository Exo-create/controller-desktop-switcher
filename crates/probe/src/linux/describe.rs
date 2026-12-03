//! Affichage des informations d'un périphérique.

use input::codes::{abs_name, bus_name, key_name};
use input::linux::DeviceInfo;

use super::procfs;

/// Nom habituel d'un code sur une manette de type Xbox, à titre indicatif.
/// Ce n'est pas une garantie : seule l'identification (`identify`) fait foi.
pub fn usual_label(code: u16) -> Option<&'static str> {
    Some(match code {
        0x130 => "A habituellement",
        0x131 => "B habituellement",
        0x133 => "X (xpad) ou Triangle (PlayStation)",
        0x134 => "Y (xpad) ou Carré (PlayStation)",
        0x136 => "LB habituellement",
        0x137 => "RB habituellement",
        0x138 => "LT numérique",
        0x139 => "RT numérique",
        0x13a => "View / Select habituellement",
        0x13b => "Menu / Start habituellement",
        0x13c => "Xbox / Guide habituellement",
        0x13d => "L3 habituellement",
        0x13e => "R3 habituellement",
        167 => "Share (xpad, manettes Xbox Series)",
        _ => return None,
    })
}

pub fn usual_abs_label(code: u16) -> Option<&'static str> {
    Some(match code {
        0x00 | 0x01 => "joystick gauche habituellement",
        0x03 | 0x04 => "joystick droit habituellement",
        0x02 => "LT habituellement (xpad)",
        0x05 => "RT habituellement (xpad)",
        0x09 => "gâchette (GAS)",
        0x0a => "gâchette (BRAKE)",
        0x10 | 0x11 => "croix directionnelle",
        _ => return None,
    })
}

pub fn key_label(code: u16) -> String {
    match usual_label(code) {
        Some(l) => format!("{} ({l})", key_name(code)),
        None => key_name(code),
    }
}

fn kind(d: &DeviceInfo) -> &'static str {
    match (d.is_gamepad, d.is_virtual) {
        (true, true) => "manette VIRTUELLE",
        (true, false) => "manette",
        (false, _) => "autre",
    }
}

pub fn print_list(devices: &[DeviceInfo], all: bool) {
    let shown: Vec<&DeviceInfo> = devices.iter().filter(|d| all || d.is_gamepad).collect();
    if devices.is_empty() {
        println!("Aucun périphérique dans /dev/input.");
        return;
    }
    if shown.is_empty() {
        println!("Aucune manette détectée. Branche-la, puis relance. « cds-probe list --tout » montre tous les périphériques.");
        return;
    }
    println!("{:<9} {:<9} {:<10} {:<12} {:<17} NOM", "NŒUD", "VID:PID", "BUS", "PILOTE", "TYPE");
    for d in shown {
        let node = d.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut flags = String::new();
        if !d.readable {
            flags.push_str("  [illisible : voir info]");
        }
        println!(
            "{:<9} {:04x}:{:04x} {:<10} {:<12} {:<17} {}{}",
            node,
            d.sysfs.vendor,
            d.sysfs.product,
            bus_name(d.sysfs.bustype),
            d.sysfs.driver.as_deref().unwrap_or("?"),
            kind(d),
            d.display_name(),
            flags
        );
    }
    if devices.iter().any(|d| d.is_gamepad && d.is_virtual) {
        println!("\nUne manette VIRTUELLE est créée par logiciel (souvent Steam Input). Elle sera ignorée par défaut pour éviter de compter chaque pression deux fois.");
    }
}

pub fn info_text(d: &DeviceInfo) -> String {
    let mut s = String::new();
    let mut line = |l: String| {
        s.push_str(&l);
        s.push('\n');
    };
    let sy = &d.sysfs;
    line(format!("Périphérique     : {}", d.path.display()));
    line(format!("Nom (pilote)     : {}", d.display_name()));
    line(format!("Type             : {}", kind(d)));
    line(format!("VID:PID          : {:04x}:{:04x}  (version {:04x})", sy.vendor, sy.product, sy.version));
    line(format!("Connexion        : {}", bus_name(sy.bustype)));
    line(format!("Pilote noyau     : {}", sy.driver.as_deref().unwrap_or("inconnu")));
    if let Some(usb) = &sy.usb {
        line(format!("Fabricant (USB)  : {}", usb.manufacturer.as_deref().unwrap_or("non fourni par le périphérique")));
        line(format!("Produit (USB)    : {}", usb.product.as_deref().unwrap_or("non fourni")));
        line(format!("Port USB         : {}", usb.port.as_deref().unwrap_or("?")));
        if let Some(speed) = &usb.speed_mbps {
            line(format!("Vitesse USB      : {speed} Mbit/s"));
        }
    }
    line(format!("phys             : {}", masked_phys(sy.phys.as_deref())));
    line(format!("Identifiant uniq : {}", if sy.uniq.is_some() { "présent (masqué)" } else { "absent" }));
    line(format!("Chemin sysfs     : {}", sy.canonical));
    line(format!("Virtuelle        : {}", if d.is_virtual { "OUI (créée par logiciel)" } else { "non" }));
    line(format!(
        "Marquée joystick : {}",
        match d.udev_joystick {
            Some(true) => "oui (accès automatique « uaccess »)",
            Some(false) => "NON (udev ne la considère pas comme une manette)",
            None => "inconnu (base udev non lisible)",
        }
    ));
    line(format!("Lisible          : {}", if d.readable { "oui" } else { "NON" }));
    if !d.readable {
        line("  -> Droits insuffisants. Vérifie avec : getfacl ".to_string() + &d.path.display().to_string());
        line("     Si la manette n'est pas marquée joystick, une règle udev limitée à son VID:PID sera proposée.".into());
        line("     N'ajoute pas ton compte au groupe « input » : cela donnerait aussi accès au clavier.".into());
    }
    if d.sysfs.vendor == 0x045e && d.sysfs.product == 0x028e {
        line("Note             : 045e:028e est l'identifiant de la manette Xbox 360. Beaucoup de manettes tierces".into());
        line("                   et de dongles 2,4 GHz l'imitent en mode XInput : ce n'est pas forcément une manette Microsoft.".into());
    }

    line(String::new());
    line(format!("Boutons annoncés ({}) :", sy.keys.len()));
    for &k in &sy.keys {
        line(format!("  {:>5}  {}", format!("0x{k:03x}"), key_label(k)));
    }
    line(format!("Axes annoncés ({}) :", sy.abs.len()));
    for &a in &sy.abs {
        let range = d
            .abs_info
            .iter()
            .find(|i| i.code == a)
            .map(|i| format!("  plage {} à {}, repos {}, zone morte {}", i.min, i.max, i.value, i.flat))
            .unwrap_or_default();
        let label = usual_abs_label(a).map(|l| format!(" ({l})")).unwrap_or_default();
        line(format!("  {:>5}  {}{}{}", format!("0x{a:02x}"), abs_name(a), label, range));
    }
    let holders = procfs::holders(&d.path);
    line(String::new());
    if holders.is_empty() {
        line("Autres programmes qui lisent cette manette : aucun visible".into());
    } else {
        let list: Vec<String> = holders.iter().map(|h| format!("{} (pid {})", h.command, h.pid)).collect();
        line(format!("Autres programmes qui lisent cette manette : {}", list.join(", ")));
    }
    line("Les noms entre parenthèses sont indicatifs ; « cds-probe identify » donne la correspondance réelle.".into());
    s
}

/// Les chemins USB sont utiles et anonymes ; les autres (Bluetooth) contiennent
/// une adresse matérielle et sont masqués.
pub fn masked_phys(phys: Option<&str>) -> String {
    match phys {
        None => "-".into(),
        Some(p) if p.starts_with("usb-") => p.to_string(),
        Some(_) => "(masqué : contient une adresse matérielle)".into(),
    }
}

pub fn print_info(d: &DeviceInfo) {
    print!("{}", info_text(d));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(key_label(0x13e), "BTN_THUMBR (R3 habituellement)");
        assert_eq!(key_label(0x2c4), "BTN_TRIGGER_HAPPY5");
        assert!(usual_abs_label(0x05).is_some());
        assert!(usual_abs_label(0x30).is_none());
    }

    #[test]
    fn hardware_addresses_are_masked() {
        assert_eq!(masked_phys(Some("usb-0000:00:14.0-2/input0")), "usb-0000:00:14.0-2/input0");
        assert!(masked_phys(Some("a4:c3:f0:11:22:33")).contains("masqué"));
        assert_eq!(masked_phys(None), "-");
    }
}
