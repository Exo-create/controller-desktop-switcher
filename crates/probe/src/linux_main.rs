//! Point d'entrée Linux : analyse des arguments et sous-commandes.

#[path = "linux/check.rs"]
mod check;
#[path = "linux/describe.rs"]
mod describe;
#[path = "linux/gestures_cmd.rs"]
mod gestures_cmd;
#[path = "linux/identify.rs"]
mod identify;
#[path = "linux/monitor.rs"]
mod monitor;
#[path = "linux/procfs.rs"]
mod procfs;
#[path = "linux/report.rs"]
mod report;
#[path = "linux/session.rs"]
mod session;

use input::linux::{enumerate, inspect, resolve_device_arg, DeviceInfo};

const USAGE: &str = "\
cds-probe — controller diagnostics (read-only, nothing is executed)

USAGE
  cds-probe list [--all]             List controllers (--all: every input device)
  cds-probe info <device>            Details: name, maker, VID/PID, driver, connection, buttons
  cds-probe monitor <device>         Show events live (Ctrl+C to quit)
  cds-probe passive-check <device> [--seconds N]
                                     Check that reading is shared, never exclusive
  cds-probe identify <device> [--output file.toml]
                                     Wizard: press each button to identify it
  cds-probe gestures <device> [options]
                                     Test mode: recognise gestures without executing anything
  cds-probe report [--output file.txt]
                                     Full report to send for troubleshooting

<device>: a number (5), a node name (event5) or a path (/dev/input/event5).

OPTIONS FOR gestures
  --double CODE          double click (e.g. BTN_THUMBR, ABS_Z, 0x13e)
  --single CODE          single click
  --combo HOLD+CODE      hold HOLD, then press CODE (e.g. BTN_SELECT+BTN_THUMBR)
  --emergency A+B        emergency combo (default: BTN_SELECT+BTN_START when available)
  --delay MS             double-click delay, 150 to 600 (default 300)
Without --double/--single/--combo, default test shortcuts are used.
";

pub fn run(args: Vec<String>) -> i32 {
    let Some(cmd) = args.first().map(String::as_str) else {
        print!("{USAGE}");
        return 2;
    };
    let rest = &args[1..];
    let result = match cmd {
        "list" => {
            describe::print_list(&enumerate(), rest.iter().any(|a| a == "--all"));
            Ok(())
        }
        "info" => device(rest).map(|d| describe::print_info(&d)),
        "monitor" => device(rest).and_then(|d| monitor::run(&d)),
        "passive-check" => device(rest).and_then(|d| {
            let secs = flag_value(rest, "--seconds").and_then(|v| v.parse().ok()).unwrap_or(15);
            check::run(&d, secs)
        }),
        "identify" => device(rest).and_then(|d| identify::run(&d, flag_value(rest, "--output"))),
        "gestures" => device(rest).and_then(|d| gestures_cmd::run(&d, rest)),
        "report" => report::run(flag_value(rest, "--output")),
        "-h" | "--help" | "help" => {
            print!("{USAGE}");
            return 0;
        }
        other => Err(format!("unknown command \"{other}\".\n\n{USAGE}")),
    };
    match result {
        Ok(()) => 0,
        Err(msg) => {
            eprintln!("Error: {msg}");
            1
        }
    }
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(String::as_str)
}

/// Premier argument qui n'est ni une option ni la valeur d'une option.
fn device(args: &[String]) -> Result<DeviceInfo, String> {
    let mut skip_next = false;
    let arg = args.iter().find(|a| {
        if skip_next {
            skip_next = false;
            return false;
        }
        if a.starts_with("--") {
            skip_next = a != &"--all";
            return false;
        }
        true
    });
    let Some(arg) = arg else {
        return Err("which controller? (see \"cds-probe list\")".into());
    };
    let path = resolve_device_arg(arg);
    if !path.exists() {
        return Err(format!("{} does not exist. Run \"cds-probe list\" to see the controllers.", path.display()));
    }
    Ok(inspect(&path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(std::string::ToString::to_string).collect()
    }

    #[test]
    fn flag_values() {
        let a = s(&["5", "--seconds", "20"]);
        assert_eq!(flag_value(&a, "--seconds"), Some("20"));
        assert_eq!(flag_value(&a, "--output"), None);
    }

    #[test]
    fn device_argument_skips_option_values() {
        let a = s(&["--double", "BTN_THUMBR", "/dev/input/event_absent"]);
        let err = device(&a).unwrap_err();
        assert!(err.contains("event_absent"), "{err}");
        assert!(device(&s(&["--delay", "300"])).is_err());
    }

    #[test]
    fn unknown_command_is_an_error() {
        assert_eq!(run(s(&["whatever"])), 1);
        assert_eq!(run(s(&["help"])), 0);
        assert_eq!(run(vec![]), 2);
    }
}
