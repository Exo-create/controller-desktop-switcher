// Tests de console.rs (module `tests`), compilés seulement pour les tests.
#![cfg(test)]

use super::*;

fn dynamic() -> Dynamic {
    Dynamic {
        actions: crate::cli::actions().iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
        apps: vec!["Discord".into(), "My App".into()],
    }
}

fn names(list: &[Entry]) -> Vec<&str> {
    list.iter().map(|e| e.insert.as_str()).collect()
}

fn list(before: &str) -> Vec<Entry> {
    entries(before, &dynamic(), &History::default()).1
}

#[test]
fn words_quotes_and_escapes() {
    assert_eq!(tokenize("action focus_app \"My App\"").unwrap(), ["action", "focus_app", "My App"]);
    assert_eq!(tokenize("  status  ").unwrap(), ["status"]);
    assert_eq!(tokenize("report -o 'C:\\Users\\me\\r.txt'").unwrap(), ["report", "-o", "C:\\Users\\me\\r.txt"]);
    assert_eq!(tokenize("report -o C:\\Users\\me").unwrap()[2], "C:\\Users\\me", "Windows paths keep their backslashes");
    assert_eq!(tokenize(r#"say \"hi\" a\ b"#).unwrap(), ["say", "\"hi\"", "a b"]);
    assert_eq!(tokenize(r#"x "a""b""#).unwrap(), ["x", "ab"]);
    assert!(tokenize("action focus_app \"My App").unwrap_err().contains("quote"));
    assert_eq!(quote("My App"), "\"My App\"");
    assert_eq!(quote("Discord"), "Discord");
    assert_eq!(tokenize(&format!("x {}", quote("a \"b\""))).unwrap(), ["x", "a \"b\""], "quote and tokenize agree");
}

#[test]
fn lines_are_parsed_with_the_cli_definition() {
    crate::i18n::set(crate::i18n::Lang::En);
    assert_eq!(parse("status"), Parsed::Run(Cmd::Status));
    assert_eq!(parse("cds status"), Parsed::Run(Cmd::Status), "a leading cds is ignored");
    assert_eq!(parse("   "), Parsed::Empty);
    assert_eq!(parse("help config"), Parsed::Help(vec!["config".into()]));
    assert_eq!(parse("config --help"), Parsed::Help(vec!["config".into()]));
    assert_eq!(parse("clear"), Parsed::Clear);
    assert_eq!(parse("action focus_app \"My App\""), Parsed::Run(Cmd::Action { action: "focus_app".into(), value: Some("My App".into()) }));
    match parse("stauts") {
        Parsed::Show(lines) => {
            let text: String = lines.iter().map(Line::text).collect::<Vec<_>>().join("\n");
            assert!(text.contains("status") && text.contains("help"), "typo: suggestion and console hint\n{text}");
            assert!(!text.contains("--help'"), "no CLI-only hint\n{text}");
        }
        other => panic!("{other:?}"),
    }
    match parse("completions bash") {
        Parsed::Show(lines) => assert!(lines[0].text().contains("terminal"), "{lines:?}"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(parse("logs -n abc"), Parsed::Show(_)), "bad value: explained error");
}

#[test]
fn help_comes_from_the_definitions() {
    crate::i18n::set(crate::i18n::Lang::En);
    let all: String = help_lines(&[]).unwrap().iter().map(|l| l.text() + "\n").collect();
    for name in ["status", "config", "update", "help", "clear"] {
        assert!(all.contains(name), "{name} missing\n{all}");
    }
    assert!(
        !all.contains("completions") && !all.lines().any(|l| l.trim_start().starts_with("ui ")),
        "terminal-only commands hidden\n{all}"
    );
    let config: String = help_lines(&["config".into()]).unwrap().iter().map(|l| l.text() + "\n").collect();
    assert!(config.contains("reset") && config.contains("channel"), "{config}");
    assert!(help_lines(&["nope".into()]).unwrap_err().contains("nope"));
    crate::i18n::set(crate::i18n::Lang::Fr);
    let aide: String = help_lines(&[]).unwrap().iter().map(|l| l.text() + "\n").collect();
    assert!(aide.contains("Effacer"), "French help\n{aide}");
    crate::i18n::set(crate::i18n::Lang::En);
}

#[test]
fn question_mark_finds_the_closest_help() {
    crate::i18n::set(crate::i18n::Lang::En);
    let reset: String = help_for_input("config reset --y").iter().map(|l| l.text() + "\n").collect();
    assert!(reset.contains("--yes"), "{reset}");
    let action: String = help_for_input("cds action focus_app Disc").iter().map(|l| l.text() + "\n").collect();
    assert!(action.contains("back_to_game"), "positional values: help of the command\n{action}");
    let all: String = help_for_input("").iter().map(|l| l.text() + "\n").collect();
    assert!(all.contains("clear"));
}

#[test]
fn every_command_is_listed_then_the_list_narrows() {
    crate::i18n::set(crate::i18n::Lang::En);
    let all = list("");
    let n = names(&all);
    for name in ["status", "start", "stop", "restart", "check", "logs", "report", "config", "update", "action", "help", "clear"] {
        assert!(n.contains(&name), "{name} listed with nothing typed: {n:?}");
    }
    assert!(!n.contains(&"completions") && !n.contains(&"ui"), "{n:?}");
    let groups: Vec<Group> = all.iter().map(|e| e.group).collect();
    assert!(groups.windows(2).all(|w| w[0] <= w[1]), "grouped: {groups:?}");
    // La forme dit s'il y a des paramètres ou des sous-commandes.
    let form = |name: &str| all.iter().find(|e| e.insert == name).unwrap().form.clone();
    assert_eq!(form("logs"), "logs [-f] [-n N]");
    assert_eq!(form("config"), "config ›");
    assert_eq!(form("action"), "action <action> [app|number]");
    assert_eq!(form("status"), "status");
    // En tapant : la liste se réduit ; l'explication compte aussi (« journal » n'existe
    // pas, « gestures » est dans l'explication de logs).
    assert_eq!(names(&list("con")), ["config"]);
    assert_eq!(names(&list("sta")), ["status", "start", "restart"], "starts with, then contains");
    assert_eq!(names(&list("gestures"))[0], "logs", "found in the explanation");
    assert!(list("zzz").is_empty());
}

#[test]
fn forms_are_coloured_by_meaning() {
    let tones = |f: &str| form_spans(f).into_iter().filter(|(t, _)| *t != Tone::Plain).collect::<Vec<_>>();
    assert_eq!(
        tones("action <action> [app|number]"),
        [(Tone::Command, "action".into()), (Tone::Required, "<action>".into()), (Tone::Optional, "[app|number]".into())]
    );
    assert_eq!(
        tones("logs [-f] [-n N]"),
        [(Tone::Command, "logs".into()), (Tone::Optional, "[-f]".into()), (Tone::Optional, "[-n".into()), (Tone::Optional, "N]".into())],
        "a value inside brackets stays optional"
    );
    assert_eq!(tones("config ›")[1].0, Tone::Command);
    assert_eq!(tones("-f, --follow")[0].0, Tone::Optional);
}

#[test]
fn next_words_follow_the_command_tree() {
    crate::i18n::set(crate::i18n::Lang::En);
    let (start, sub) = entries("config ", &dynamic(), &History::default());
    assert_eq!(start, 7);
    assert_eq!(names(&sub), ["path", "show", "reset", "updates", "channel"]);
    assert!(sub.iter().all(|e| !e.help.is_empty()), "each suggestion is explained");
    let reset = sub.iter().find(|e| e.insert == "reset").unwrap();
    assert_eq!(reset.form, "reset [-y]");
    let actions = names(&list("action ")).join(" ");
    assert!(actions.contains("focus_app") && actions.contains("back_to_game"), "{actions}");
    assert_eq!(names(&list("action focus_app ")), ["Discord", "My App"], "apps from the configuration");
    assert_eq!(names(&list("action focus_app \"My")), ["My App"], "inside a quote");
    assert_eq!(names(&list("logs ")), ["--follow", "--lines"], "options of the command");
    assert_eq!(names(&list("logs -f ")), ["--lines"], "options already typed are not offered again");
    assert!(list("logs -n ").is_empty(), "a value is being typed");
    assert_eq!(names(&list("cds sta"))[0], "status", "a leading cds is ignored");
    assert_eq!(names(&list("help con")), ["config"]);
    // Entrée fait-elle quelque chose une fois la proposition prise ?
    let runs = |before: &str, name: &str| list(before).iter().find(|e| e.insert == name).unwrap().runs;
    assert!(runs("", "status") && runs("", "logs") && runs("", "help"));
    assert!(!runs("", "config") && !runs("", "action"), "they need more");
    assert!(runs("config ", "show") && runs("action ", "back_to_game") && !runs("action ", "focus_app"));
}

#[test]
fn recent_commands_come_first() {
    crate::i18n::set(crate::i18n::Lang::En);
    let mut h = History::default();
    for l in ["status", "config show", "logs -f", "config show"] {
        h.push(l);
    }
    let (_, all) = entries("", &dynamic(), &h);
    let recent: Vec<&str> = all.iter().filter(|e| e.group == Group::Recent).map(|e| e.insert.as_str()).collect();
    assert_eq!(recent, ["config show", "logs -f", "status"], "most recent first, no duplicate");
    assert!(all[0].whole_line && all[0].runs);
    let (_, conf) = entries("con", &dynamic(), &h);
    assert_eq!(names(&conf), ["config show", "config"], "recent matches too");
}

#[test]
fn grey_text_is_exactly_what_tab_adds() {
    crate::i18n::set(crate::i18n::Lang::En);
    let mut c = Console::new(None, dynamic());
    assert_eq!(c.ghost().as_deref(), Some("status"), "empty line: the first command, in grey");
    c.accept();
    assert_eq!(c.input.text, "status ");
    c.input = TextInput::new("lo");
    c.refresh();
    assert_eq!(c.ghost().as_deref(), Some("gs"));
    c.accept();
    assert_eq!(c.input.text, "logs ");
    c.input = TextInput::new("action focus_app My");
    c.refresh();
    assert_eq!(c.ghost().as_deref(), Some(" App"), "{:?}", c.ghost());
    c.accept();
    assert_eq!(c.input.text, "action focus_app \"My App\" ", "quoted when needed");
    c.input = TextInput::new("config ");
    c.refresh();
    c.select(true);
    assert_eq!(c.selected().unwrap().insert, "show");
    c.accept();
    assert_eq!(c.input.text, "config show ");
}

#[test]
fn enter_runs_or_goes_to_the_next_step() {
    crate::i18n::set(crate::i18n::Lang::En);
    let mut c = Console::new(None, dynamic());
    c.input = TextInput::new("con");
    c.refresh();
    assert_eq!(c.enter(), Submit::Done, "config needs more: nothing runs");
    assert_eq!(c.input.text, "config ", "and its subcommands are listed");
    assert_eq!(names(&c.entries), ["path", "show", "reset", "updates", "channel"]);
    c.select(true);
    assert_eq!(c.enter(), Submit::Run(Cmd::Config { command: crate::cli::ConfigCmd::Show }), "Enter on show runs it");
    c.input = TextInput::new("status");
    c.refresh();
    assert_eq!(c.enter(), Submit::Run(Cmd::Status), "a typed command runs");
    c.input = TextInput::new("lo");
    c.refresh();
    assert!(matches!(c.enter(), Submit::Run(Cmd::Logs { .. })), "Enter takes the suggestion and runs it");
    c.input = TextInput::new("action");
    c.refresh();
    assert_eq!(c.submit(), Submit::Done);
    assert!(c.output.last().unwrap().text().contains("Not finished"), "unfinished: explained, not an error");
    assert_eq!(c.input.text, "action ", "kept to finish it");
}

#[test]
fn details_show_parameters_values_and_what_it_changes() {
    crate::i18n::set(crate::i18n::Lang::En);
    let text = |path: &[&str]| -> String {
        details(&path.iter().map(std::string::ToString::to_string).collect::<Vec<_>>(), &dynamic())
            .iter()
            .map(|l| l.text() + "\n")
            .collect()
    };
    let logs = text(&["logs"]);
    assert!(logs.contains("logs [-f] [-n N]") && logs.contains("--follow") && logs.contains("default 40"), "{logs}");
    assert!(!logs.contains("false"), "no default shown for a simple flag\n{logs}");
    assert!(logs.contains("Only reads"), "{logs}");
    let action = text(&["action"]);
    assert!(
        action.contains("<action>") && action.contains("required") && action.contains("[app|number]") && action.contains("optional"),
        "{action}"
    );
    assert!(action.contains("next_workspace") || cfg!(windows), "accepted values listed\n{action}");
    assert!(action.contains("Acts on"), "{action}");
    assert!(action.contains("Example:") && action.contains("action focus_app Discord"), "examples from the CLI help\n{action}");
    let config = text(&["config"]);
    assert!(config.contains("Choose:") && config.contains("reset"), "{config}");
    assert!(text(&["config", "reset"]).contains("Hard to undo"));
    assert!(text(&["update"]).contains("terminal"));
    assert!(text(&["help"]).contains("help ["));
}

#[test]
fn history_is_bounded_and_kept() {
    let mut h = History::default();
    for l in ["status", "status", "", "logs"] {
        h.push(l);
    }
    assert_eq!(h.entries, ["status", "logs"], "no empty line, no repeat in a row");
    for i in 0..MAX_HISTORY + 20 {
        h.push(&format!("c{i}"));
    }
    assert_eq!(h.entries.len(), MAX_HISTORY);
    let path = std::env::temp_dir().join(format!("cds-history-{}", std::process::id())).join(HISTORY_FILE);
    h.save(&path);
    assert_eq!(History::load(&path).entries, h.entries, "kept between sessions");
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn submit_routes_each_kind_of_command() {
    crate::i18n::set(crate::i18n::Lang::En);
    let mut c = Console::new(None, dynamic());
    c.input = TextInput::new("config path");
    assert_eq!(c.submit(), Submit::Run(Cmd::Config { command: crate::cli::ConfigCmd::Path }));
    assert_eq!(c.output.last().unwrap().text(), "› config path", "the command is echoed");
    c.input = TextInput::new("config reset");
    assert!(matches!(c.submit(), Submit::Confirm(_)), "destructive: confirmed first");
    c.input = TextInput::new("config reset --yes");
    assert!(matches!(c.submit(), Submit::Run(_)));
    c.input = TextInput::new("update");
    assert!(matches!(c.submit(), Submit::Terminal(_)), "the install needs the terminal");
    c.input = TextInput::new("help");
    assert_eq!(c.submit(), Submit::Done);
    assert!(c.output.iter().any(|l| l.text().contains("clear")));
    c.input = TextInput::new("clear");
    c.submit();
    assert!(c.output.is_empty());
    assert_eq!(c.history.entries.last().map(String::as_str), Some("clear"));
}

#[test]
fn jobs_stream_finish_and_stop() {
    crate::i18n::set(crate::i18n::Lang::En);
    let mut c = Console::new(None, dynamic());
    let factory = || -> CtxFactory {
        Box::new(|| {
            let dir = std::env::temp_dir().join(format!("cds-job-{}", std::process::id()));
            let _ = std::fs::create_dir_all(&dir);
            Ok(Ctx {
                config_path: dir.join("config.toml"),
                service: Box::<crate::commands::tests::FakeService>::default(),
                cancel: Arc::default(),
            })
        })
    };
    c.start(Cmd::Config { command: crate::cli::ConfigCmd::Path }, crate::i18n::Lang::En, factory());
    let mut finished = None;
    for _ in 0..200 {
        if let (_, Some(ok)) = c.poll() {
            finished = Some(ok);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(finished, Some(true));
    assert!(c.output.last().unwrap().text().ends_with("config.toml"), "{:?}", c.output);
    assert!(c.job.is_none());
    // Une commande qui agit ne s'arrête pas en route.
    let job = Job::spawn(Cmd::Start, String::new(), crate::i18n::Lang::En, factory());
    assert!(!job.cancel(), "starting the service is never stopped half-way");
}
