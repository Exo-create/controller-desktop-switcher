//! cds-probe sous Windows : manettes XInput, lecture en direct, et test de
//! lecture en arrière-plan (la question décisive sous Windows).
//!
//! Lecture seule : uniquement `XInputGetState` / `XInputGetCapabilities`.

use std::thread::sleep;
use std::time::{Duration, Instant};

use input::codes::key_name;
use input::xinput::{self, PadState, EV_KEY};
use windows_sys::Win32::System::Console::GetConsoleWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

const USAGE: &str = "\
cds-probe — controller diagnostics (Windows, XInput, read-only)

USAGE
  cds-probe list                        Controllers seen through XInput
  cds-probe monitor [--seconds N]       Show button presses live (default 30 s)
  cds-probe background-check [--seconds N]
                                        Does the controller still read when another window
                                        has the focus? (default 25 s)
";

fn seconds(args: &[String], default: u64) -> u64 {
    args.iter().position(|a| a == "--seconds").and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn list() -> i32 {
    let mut any = false;
    for i in 0..xinput::SLOTS {
        if xinput::read(i).is_some() {
            any = true;
            let kind = xinput::subtype(i).map(xinput::subtype_name).unwrap_or("controller");
            println!("XInput #{}  {kind}", i + 1);
        }
    }
    if !any {
        println!(
            "No XInput controller found. Plug in an Xbox or XInput-compatible controller (a 2.4 GHz dongle in XInput mode works too)."
        );
        return 1;
    }
    println!();
    println!("Buttons Windows reports through XInput: A B X Y, LB RB, View Menu, L3 R3, D-pad, LT RT.");
    println!("Not reported: Share, the Xbox (Home) button, back paddles and extra buttons.");
    0
}

/// Lit tous les emplacements une fois ; renvoie les appuis (emplacement, code).
fn presses(last: &mut [Option<PadState>]) -> Vec<(u32, u16)> {
    let mut out = Vec::new();
    for i in 0..xinput::SLOTS {
        let now = xinput::read(i);
        if let (Some(prev), Some(state)) = (last[i as usize], now) {
            for e in xinput::diff(prev, state) {
                if e.type_ == EV_KEY && e.value == 1 {
                    out.push((i, e.code));
                }
            }
        }
        last[i as usize] = now;
    }
    out
}

fn monitor(secs: u64) -> i32 {
    println!("Press buttons for {secs} s (read-only)…");
    let mut last = vec![None; xinput::SLOTS as usize];
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        for (slot, code) in presses(&mut last) {
            println!("XInput #{}  {}", slot + 1, key_name(code));
        }
        sleep(Duration::from_millis(8));
    }
    0
}

fn background_check(secs: u64) -> i32 {
    println!("Background reading test ({secs} s).");
    println!("1. Click ANOTHER window now (your browser, the desktop…), so this console is not in front.");
    println!("2. Press buttons on the controller several times (A, B, R3…).");
    println!("3. Come back here at the end.");
    println!();
    // SAFETY: simples lectures de poignées de fenêtres.
    let console = unsafe { GetConsoleWindow() };
    let mut last = vec![None; xinput::SLOTS as usize];
    let (mut front, mut back) = (0u32, 0u32);
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        let p = presses(&mut last);
        // SAFETY: lecture de la fenêtre au premier plan.
        let focused = unsafe { GetForegroundWindow() } == console;
        if focused {
            front += p.len() as u32;
        } else {
            back += p.len() as u32;
        }
        sleep(Duration::from_millis(8));
    }
    println!("Presses seen while this console was in front:    {front}");
    println!("Presses seen while ANOTHER window was in front:  {back}");
    if back >= 3 {
        println!("PASSED: the controller is read in the background. cds-daemon can work while you play.");
        0
    } else if front > 0 {
        println!("FAILED: Windows gives neutral data to programs without the focus. Report this result: a fallback (Raw Input) is needed.");
        2
    } else {
        println!("INCONCLUSIVE: no press seen at all. Is the controller plugged in (cds-probe list)? Try again, pressing while another window is in front.");
        1
    }
}

pub fn run(args: Vec<String>) -> i32 {
    match args.first().map(String::as_str) {
        Some("list") => list(),
        Some("monitor") => monitor(seconds(&args, 30)),
        Some("background-check") => background_check(seconds(&args, 25)),
        Some("help" | "-h" | "--help") | None => {
            print!("{USAGE}");
            0
        }
        Some(other) => {
            eprintln!("unknown command \"{other}\".\n\n{USAGE}");
            1
        }
    }
}
