//! cds-probe sous Windows : manettes (XInput ou Raw Input), lecture en direct,
//! test de lecture en arrière-plan, mode test des gestes, rapport de diagnostic.
//!
//! Lecture seule : `XInputGetState` / `XInputGetCapabilities`, ou rapports Raw Input
//! reçus passivement. Aucune action n'est jamais exécutée.

use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};

use config::{Config, WindowsInput};
use gestures::evdev::{EvdevAdapter, EvdevEvent};
use gestures::{Engine, Output};
use input::codes::key_name;
use input::source::{self, PadSource};
use input::xinput::{self, PadState, EV_KEY};
use windows_sys::Win32::System::Console::GetConsoleWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::winreport::{describe_output, render, tail, WinReport};

const USAGE: &str = "\
cds-probe — controller diagnostics (Windows, read-only: nothing is ever executed)

USAGE
  cds-probe list                        Controllers seen through XInput and through Raw Input (HID)
  cds-probe monitor [--seconds N]       Show button presses live (default 30 s)
  cds-probe background-check [--seconds N]
                                        Does the controller still read when another window
                                        has the focus? (default 25 s)
  cds-probe gestures [--seconds N]      Test YOUR shortcuts: recognised gestures are shown,
                                        never executed (default 60 s)
  cds-probe report [--output FILE]      Diagnostic report to share (no serial numbers,
                                        no window titles, no launch commands)

OPTIONS
  --xinput | --rawinput                 Read controllers with XInput or Raw Input
                                        (default: the setting in your configuration)
";

/// Lecture des manettes entre deux regards.
const POLL: Duration = Duration::from_millis(8);
/// Lignes du journal reprises dans le rapport.
const REPORT_LOG_LINES: usize = 40;
/// Appuis en arrière-plan nécessaires pour conclure que la lecture fonctionne.
const BACKGROUND_PRESSES_NEEDED: u32 = 3;

fn seconds(args: &[String], default: u64) -> u64 {
    args.iter().position(|a| a == "--seconds").and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn load_config() -> (PathBuf, Result<Config, String>) {
    let path = config::platform_path().unwrap_or_default();
    let cfg = config::load(&path).map(|l| l.config);
    (path, cfg)
}

/// Source choisie : option de la ligne de commande, sinon la configuration.
fn use_raw_input(args: &[String]) -> bool {
    if args.iter().any(|a| a == "--rawinput") {
        return true;
    }
    if args.iter().any(|a| a == "--xinput") {
        return false;
    }
    load_config().1.is_ok_and(|c| c.windows_input == WindowsInput::RawInput)
}

fn open_source(args: &[String]) -> Result<(Box<dyn PadSource>, bool), String> {
    let raw = use_raw_input(args);
    println!("Reading controllers with {} (read-only).", source::source_name(raw));
    Ok((source::open(raw)?, raw))
}

fn list() -> i32 {
    let mut any = false;
    println!("XInput (Xbox and XInput-compatible controllers):");
    for i in 0..xinput::SLOTS {
        if xinput::read(i).is_some() {
            any = true;
            let kind = xinput::subtype(i).map(xinput::subtype_name).unwrap_or("controller");
            println!("  XInput #{}  {kind}", i + 1);
        }
    }
    let hid = input::rawinput::list_devices();
    println!("Raw Input (HID controllers, including PlayStation):");
    for d in &hid {
        any = true;
        println!("  {}", d.name());
    }
    if !any {
        println!("No controller found. Plug one in (USB, Bluetooth or a dongle).");
        return 1;
    }
    println!();
    println!("Buttons Windows reports to programs: A B X Y (Cross Circle Square Triangle), LB RB, View Menu");
    println!("(Share / Options), L3 R3, D-pad, LT RT. Not reported: Share on Xbox, the Xbox / PS button, back paddles.");
    println!("XInput is the default. Choose Raw Input in cds (Settings) for PlayStation and other HID controllers.");
    0
}

/// Lit tous les emplacements une fois ; renvoie les appuis (emplacement, code).
fn presses(pads: &dyn PadSource, last: &mut [Option<PadState>]) -> Vec<(u32, u16)> {
    let mut out = Vec::new();
    for i in 0..pads.slots() {
        let now = pads.read(i);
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

fn monitor(args: &[String]) -> Result<i32, String> {
    let secs = seconds(args, 30);
    let (pads, _) = open_source(args)?;
    println!("Press buttons for {secs} s…");
    let mut last = vec![None; pads.slots() as usize];
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        for (slot, code) in presses(pads.as_ref(), &mut last) {
            println!("{}  {}", pads.name(slot), key_name(code));
        }
        sleep(POLL);
    }
    Ok(0)
}

fn background_check(args: &[String]) -> Result<i32, String> {
    let secs = seconds(args, 25);
    let (pads, raw) = open_source(args)?;
    println!("Background reading test ({secs} s).");
    println!("1. Click ANOTHER window now (your browser, the desktop…), so this console is not in front.");
    println!("2. Press buttons on the controller several times (A, B, R3…).");
    println!("3. Come back here at the end.");
    println!();
    // SAFETY: simples lectures de poignées de fenêtres.
    let console = unsafe { GetConsoleWindow() };
    let mut last = vec![None; pads.slots() as usize];
    let (mut front, mut back) = (0u32, 0u32);
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        let p = presses(pads.as_ref(), &mut last);
        // SAFETY: lecture de la fenêtre au premier plan.
        let focused = unsafe { GetForegroundWindow() } == console;
        if focused {
            front += p.len() as u32;
        } else {
            back += p.len() as u32;
        }
        sleep(POLL);
    }
    println!("Presses seen while this console was in front:    {front}");
    println!("Presses seen while ANOTHER window was in front:  {back}");
    if back >= BACKGROUND_PRESSES_NEEDED {
        println!("PASSED: the controller is read in the background. cds-daemon can work while you play.");
        Ok(0)
    } else if front > 0 {
        let next = if raw {
            "Report this result."
        } else {
            "Try Raw Input: cds-probe background-check --rawinput (then choose it in cds, Settings)."
        };
        println!("FAILED: Windows gives neutral data to programs without the focus. {next}");
        Ok(2)
    } else {
        println!("INCONCLUSIVE: no press seen at all. Is the controller plugged in (cds-probe list)? Try again, pressing while another window is in front.");
        Ok(1)
    }
}

/// Un emplacement en mode test : même chaîne que le service, sans exécution.
struct TestSlot {
    last: PadState,
    adapter: EvdevAdapter,
    engine: Engine,
}

fn gestures_test(args: &[String]) -> Result<i32, String> {
    let secs = seconds(args, 60);
    let (path, cfg) = load_config();
    let cfg = cfg.map_err(|e| format!("{e}\nFix it in cds first (or: cds config reset)."))?;
    let (pads, _) = open_source(args)?;
    println!("TEST MODE — configuration: {}", path.display());
    println!("Nothing is executed: recognised gestures are only displayed. The game would also receive these presses.\n");
    let (keys, abs) = (xinput::keys(), xinput::axes());
    let mut usable = 0;
    for sc in &cfg.shortcuts {
        let note = if !cfg.is_active(sc) {
            "  (disabled)"
        } else if !matches!(sc.action, config::Action::FocusApp(_) | config::Action::BackToGame) {
            "  (not available on Windows: no virtual desktops)"
        } else if !sc.gesture.available(&keys, &abs) {
            "  (button not reported on Windows)"
        } else {
            usable += 1;
            ""
        };
        println!("  {} → {}{note}", sc.gesture.describe(), cfg.describe_action(&sc.action));
    }
    if usable == 0 {
        return Err("no shortcut can be tested here: add one in cds (Shortcuts or Apps tab).".into());
    }
    println!("\nYour turn for {secs} s: make your gestures.\n");

    let t0 = Instant::now();
    let mut slots: Vec<Option<TestSlot>> = (0..pads.slots()).map(|_| None).collect();
    let end = t0 + Duration::from_secs(secs);
    while Instant::now() < end {
        let now = t0.elapsed().as_millis() as u64;
        for i in 0..pads.slots() {
            let state = pads.read(i);
            let slot = &mut slots[i as usize];
            let mut outputs: Vec<Output> = Vec::new();
            match (state, slot.as_mut()) {
                (Some(state), Some(s)) => {
                    let events: Vec<EvdevEvent> = xinput::diff(s.last, state)
                        .iter()
                        .map(|e| EvdevEvent { time_ms: now, type_: e.type_, code: e.code, value: e.value })
                        .collect();
                    s.last = state;
                    for input in s.adapter.convert(&events, now) {
                        outputs.extend(s.engine.feed(input));
                    }
                    outputs.extend(s.engine.tick(now));
                }
                (Some(state), None) => {
                    let (adapter, engine, notes) = cfg.engine_for(&keys, &abs, |_| Some((0, 255)));
                    println!("[+] {}", pads.name(i));
                    for n in notes {
                        println!("    {n}");
                    }
                    *slot = Some(TestSlot { last: state, adapter, engine });
                }
                (None, Some(_)) => {
                    *slot = None;
                    println!("[-] controller {} lost", i + 1);
                }
                (None, None) => {}
            }
            for out in outputs {
                println!("{}", describe_output(&cfg, &out, &pads.name(i)));
            }
        }
        sleep(POLL);
    }
    Ok(0)
}

/// D'où vient la copie installée : clone git (mise à jour par `cds update`) ou installateur.
fn install_source() -> String {
    use platform::update;
    match (update::installed(), update::source_dir()) {
        (Ok((version, _)), Ok(dir)) => format!("git clone {} — {version}", dir.display()),
        (Ok((version, _)), Err(e)) => format!("git ({version}), but: {e}"),
        (Err(_), _) => "installer or zip (updated by running a newer installer)".into(),
    }
}

fn report(args: &[String]) -> Result<i32, String> {
    let (path, cfg) = load_config();
    let log = platform::log_path(std::env::var_os("LOCALAPPDATA").map(PathBuf::from).as_deref())
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| tail(&t, REPORT_LOG_LINES))
        .unwrap_or_default();
    let r = WinReport {
        version: env!("CARGO_PKG_VERSION").into(),
        windows: platform::windows_version(),
        service_running: platform::is_running(),
        autostart: platform::autostart_enabled(),
        config_path: path.display().to_string(),
        config: cfg,
        xinput: (0..xinput::SLOTS)
            .filter(|&i| xinput::read(i).is_some())
            .map(|i| (i, xinput::subtype(i).map(xinput::subtype_name).unwrap_or("controller").to_string()))
            .collect(),
        hid: input::rawinput::list_devices().iter().map(|d| d.name()).collect(),
        install_source: install_source(),
        log_tail: log,
    };
    let text = render(&r);
    match flag_value(args, "--output").or_else(|| flag_value(args, "-o")) {
        Some(file) => {
            std::fs::write(&file, &text).map_err(|e| format!("cannot write {file}: {e}"))?;
            println!("Report saved to {file}. You can send it as is.");
        }
        None => print!("{text}"),
    }
    Ok(0)
}

pub fn run(args: Vec<String>) -> i32 {
    let result = match args.first().map(String::as_str) {
        Some("list") => Ok(list()),
        Some("monitor") => monitor(&args),
        Some("background-check") => background_check(&args),
        Some("gestures") => gestures_test(&args),
        Some("report") => report(&args),
        Some("help" | "-h" | "--help") | None => {
            print!("{USAGE}");
            Ok(0)
        }
        Some(other) => Err(format!("unknown command \"{other}\".\n\n{USAGE}")),
    };
    result.unwrap_or_else(|e| {
        eprintln!("error: {e}");
        1
    })
}
