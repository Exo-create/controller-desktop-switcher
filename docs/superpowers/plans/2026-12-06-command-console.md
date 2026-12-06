# Command console Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** an integrated cds command console and menu parity, on one command executor shared by the CLI, the console and the TUI buttons.

**Architecture:** clap tree = the only command definition; `commands.rs` = the only executor, writing tagged lines to an `Out`; `console.rs` = console state and pure logic; `app.rs` / `ui.rs` = keys and rendering.

**Tech Stack:** Rust, clap 4, ratatui 0.30, Fluent.

**Spec:** `docs/superpowers/specs/2026-12-06-command-console-design.md`

## Global Constraints

- Passive controller input only: no grab, no injection (`crates/input/tests/no_grab.rs` must keep passing).
- The console runs cds commands only; never `sh`, `cmd` or arbitrary programs (only the existing siblings `cds-daemon`, `cds-probe`, and `journalctl` for logs).
- Program output and docs in English, French translation in `fr.ftl`; code comments in French.
- No `unwrap` in production paths; the TUI never blocks on a command.
- MSRV 1.88; `cargo fmt --check`, clippy `-D warnings`, all tests green.

## Review Focus

1. Quotes and spaces in the console input (`action focus_app "My App"`): expected one argument `My App`; an unclosed quote is an explained error, never a panic.
2. Typing `cds status` in the console: the leading `cds` is ignored.
3. Esc while `logs -f` runs: the child process stops, the console stays usable.
4. A console command that changes the configuration while the TUI has unsaved changes: the existing "changed elsewhere" notice appears, nothing is lost silently.
5. A narrow terminal (40 columns): the console still shows input, suggestions and output.

---

### Task 1: Output sinks and the shared executor

**Files:** Create `crates/tui/src/output.rs`, `crates/tui/src/commands.rs`; Modify `crates/tui/src/cli.rs`, `crates/tui/src/main.rs`.

**Interfaces (produces):**
- `output::Tone { Plain, Ok, Warn, Bad, Dim, Heading }`, `output::Line { spans: Vec<(Tone, String)> }` with `Line::plain/ok/warn/bad/dim/heading(text)` and `Line::row(label, value_spans)`.
- `trait Out { fn line(&mut self, line: Line); }`; `TermOut` (stdout, colours unless not a terminal or `NO_COLOR`); `BufOut(pub Vec<Line>)`; `Line::text()` (plain text, for tests).
- `commands::Ctx { pub config_path: PathBuf, pub service: &dyn Service, pub cancel: Arc<AtomicBool> }`.
- `commands::Class { Read, Config, Service, Destructive, Terminal }`, `commands::class(&Cmd) -> Class`, `commands::console_hidden(&Cmd) -> bool` (`ui`, `completions`).
- `commands::run(&Cmd, &Ctx, &mut dyn Out) -> Result<i32, String>`: every command except `Terminal` ones (update install, ui, completions); `config reset` here means confirmed.
- `commands::update_check(dev: bool, &Ctx, &mut dyn Out) -> Result<Option<(PathBuf, Channel)>, String>` (shared by `update --check`, `update`, and the CLI install path).
- Child processes (`cds-daemon check|action`, `cds-probe report`, `journalctl`) stream their lines into `Out`, stop when `cancel` is set.

- [ ] Tests first (`commands::tests`, temp config dir, fake service): `config path` prints the path; `config show` prints defaults when the file is missing; `config updates auto` then `config channel dev` change the file; `config reset` writes defaults and keeps `.bak`; `class(config reset) == Destructive`, `class(update --check) == Read`, `class(update) == Terminal`; `status` with a fake service shows its state row.
- [ ] Implement; `cli::run` becomes: Terminal commands as today, Destructive asks unless `--yes`, all others `commands::run(cmd, &Ctx::real(), &mut TermOut)`.
- [ ] `cargo test`, clippy; manual `cds status`, `cds config show`, `cds update --check` look unchanged.
- [ ] Commit.

### Task 2: Console core

**Files:** Create `crates/tui/src/console.rs`.

**Interfaces (produces):**
- `tokenize(&str) -> Result<Vec<String>, String>`: spaces, `"…"`, `'…'`, backslash escape; error on unclosed quote.
- `enum Parsed { Empty, Help(Vec<String>), Clear, Run { cmd: Cmd, line: String }, Error(Vec<Line>) }`, `parse(&str) -> Parsed` (leading `cds` ignored; hidden commands refused with an explanation; clap errors rendered without ANSI, "did you mean" kept).
- `help_lines(path: &[String]) -> Result<Vec<Line>, String>` from `render_long_help` of the subcommand.
- `suggest(input: &str, cursor: usize) -> (usize /*start of word*/, Vec<Candidate>)` using `complete::candidates`, console-hidden commands removed.
- `History { entries, pos }` with `push`, `up(current)`, `down()`, `load(path)`, `save(path)` (200 max, no duplicates in a row, no empty lines).
- `Console { input: TextInput, output: Vec<Line> (2000 max), scroll, history, suggestion: Option<usize>, job: Option<Job> }`.

- [ ] Tests: tokenize (quotes, escapes, unclosed); parse (`status`, `cds status`, `stauts` → error mentioning `status`, `completions bash` refused, `help config`, `clear`); suggest (`""` → commands without `ui`/`completions`, `config ` → its subcommands, `action ` → actions of this OS, `action focus_app ` → app names); history (up/down, bound, persistence round trip).
- [ ] Implement, test, commit.

### Task 3: Background jobs

**Files:** Modify `crates/tui/src/console.rs`, `crates/tui/src/output.rs` (`ChanOut`).

**Interfaces:** `Job::spawn(cmd: Cmd, ctx_factory) -> Job` (thread, `mpsc` of `JobMsg::{Line(Line), Done(Result<i32,String>)}`, cancel flag); `Job::poll(&mut self, out: &mut Vec<Line>) -> Option<Result<i32,String>>`; `Job::cancel()`; `Job::cancellable() -> bool` (Read class only).

- [ ] Tests: a job writes lines then finishes; cancel stops a long-running read command (fake via a test-only command closure); lines arrive in order.
- [ ] Implement, test, commit.

### Task 4: Console tab in the TUI

**Files:** Modify `app.rs`, `ui.rs`, `main.rs`, `widgets.rs`, `locales/*.ftl`.

**Interfaces:** `Tab::Console`; `App::console: Console`; `App::console_run(line: &str)` (switches to the console, parses, confirms Destructive with a new `Confirm::Command`, spawns jobs, `Effect::RunInTerminal(Cmd)` for Terminal commands); `App::poll_console()` called each loop turn; `Click::Suggestion(usize)`.

- [ ] Tests (app/ui): `:` opens the console from any tab; typing and Enter runs `config path` and shows the path; ↑ recalls it; Tab completes `con` → `config `; `?` shows help for `config`; Esc empties the input, then goes back to the previous tab; `config reset` asks first; `update` gives `Effect::RunInTerminal`; screen shows prompt, suggestions with descriptions, output colours; click on a suggestion inserts it; 40-column screen still shows input.
- [ ] main.rs: `RunInTerminal`: leave the TUI, run `cli::run`, wait for Enter, re-enter (update success reopens cds).
- [ ] Commit.

### Task 5: Menu parity

**Files:** Modify `app.rs`, `ui.rs`, `settings.rs`, `locales/*.ftl`.

- [ ] About: tool buttons (check configuration, look for updates, update now, diagnostic report → file in the home folder, show logs, show configuration), clickable, each calling `console_run` with its command line.
- [ ] Shortcuts: `t` tests the selected shortcut: builds `action <name> [value]` and runs it through the executor; result as a notice.
- [ ] Parity test: the About "show configuration" button and typing `config show` produce the same lines; `t` on a shortcut produces the same command line as typing it.
- [ ] Commit.

### Task 6: Docs and verification

- [ ] USER_GUIDE (Console section, parity table), ARCHITECTURE (`commands`, `output`, `console`), TESTING (console checks), LOCALIZATION if needed.
- [ ] Real run in a pty: console screens, history across restarts, logs follow + Esc (with a fake journal if needed), narrow terminal.
- [ ] fmt, clippy, tests, push, CI green on Linux and Windows.
