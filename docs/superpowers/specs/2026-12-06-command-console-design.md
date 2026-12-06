# Command console and CLI / TUI parity: design

Approved by the user on 2026-12-06 ("ok sur c"), with the request to keep the code evolutive and free of duplication between the CLI and the integrated console.

## Intent

Everything the external CLI (`cds <command>`) can do must be reachable from the TUI: through menus and buttons for beginners, and through an integrated **command console** for advanced users. Each feature is implemented once and triggered from any interface.

Non-goals: a system shell (the console only runs cds commands, never OS commands); new commands invented to fill a list (`controller scan/list/info` do not exist and are not added: the Dashboard and `cds-probe` cover controllers).

Anti-goals: anything that blocks the TUI during a long operation; a console that feels like a terminal opened inside the terminal; duplicated help texts; any change to passive controller input (no grab, no injection).

## Inventory (before)

| Feature | CLI | TUI |
| --- | --- | --- |
| status | `status` | Dashboard |
| start / stop / restart | `start` `stop` `restart` | Dashboard `t` `r` |
| check configuration and detection | `check` | none |
| run one action now | `action` | none |
| logs | `logs [-f] [-n]` | Dashboard activity (recent lines only) |
| look for / install updates | `update [--check] [--dev]` | only when cds opens |
| config path / show | `config path` `config show` | path in About; show: none |
| reset configuration | `config reset` | Settings `R` (in memory) |
| update mode / channel | `config updates` `config channel` | Settings |
| diagnostic report | `report [-o]` | none |
| shell completion script | `completions` | not relevant |

## Approaches considered

- **A, console only:** fast to build, but beginners must learn commands. Rejected alone.
- **B, menus only:** every command becomes a button; no power-user path, and output-heavy commands (check, report, logs) fit badly in fixed panels. Rejected alone.
- **C, hybrid (picked):** menus for discovery, a console tab for advanced use, one command system underneath. TUI tool buttons run the same command line as the console, so their output appears in the console and teaches the command.

## Architecture

One definition, one executor, several front ends.

1. **Definition: the existing clap tree** (`cli::command()`, translated with Fluent). It already drives the CLI parser, the help and shell completion (`complete.rs`). The console parses its input with the same tree (`try_get_matches_from`), shows the same help (`render_long_help`), and suggests with the same engine (`complete::candidates`). No second command table.
2. **Executor: `commands.rs`.** Every command's business logic moves out of `cli.rs` into `commands::run(&Cmd, &Ctx, &mut dyn Out)`. Commands never print and never ask: they write tagged lines (`Tone`: plain, ok, warn, bad, dim, heading) to an `Out`, and receive confirmations already resolved. `Ctx` carries the configuration path, the service (the existing `Service` trait, faked in tests) and a cancel flag.
3. **Output: `output.rs`.** `Out` trait with three sinks: terminal (ANSI colours, `NO_COLOR`), buffer (tests), channel (console job running on a thread).
4. **Classes: `commands::class(&Cmd)`**, the single place that says what a command is: `Read`, `Config`, `Service`, `Destructive` (asks for confirmation unless `--yes`), `Terminal` (needs the real terminal: installing an update asks for the sudo password; `ui` and `completions` make no sense in the console and are hidden there). The CLI and the console both use it.
5. **Console: `console.rs`** (state and pure logic) + rendering in `ui.rs` + keys in `app.rs`. Fifth tab "Console", also opened from any tab with `:`.
   - Input with movable cursor (existing `TextInput`), live suggestions with short descriptions (current platform only, app names from the configuration), Tab completes (common prefix, then cycles), mouse click inserts a suggestion.
   - History: ↑/↓, kept between sessions in the state folder (200 lines at most).
   - `help`, `help <command…>`, `?` = help for the command being typed, `clear`. A leading `cds` is accepted and ignored.
   - Errors explained; clap's "did you mean" suggestion kept.
   - Long commands run on a thread; output streams in; spinner; Esc stops a command that is safe to stop (logs follow, check, report, action: child processes that only read or are one-shot); the TUI never blocks.
   - Destructive commands use the existing confirmation dialog.
   - `update` (install) suspends the TUI, runs the CLI path in the real terminal (password prompt), then reopens cds, like the update offered when cds opens.
   - Esc with nothing running and an empty input goes back to the previous tab.
6. **Menu parity.** Settings → About gets tool buttons (keys and clicks): check configuration, look for updates, update now, diagnostic report, show logs, show configuration. Each one runs its command line in the console. Shortcuts gets `t` to test the selected shortcut's action now (command `action …`, result as a notice).

Configuration changes made by a console command reach the TUI through the existing reload of a file changed elsewhere.

## Left to the builder

Exact key letters of the About tools (no clash with the Settings keys), console layout proportions, wording of the new texts (EN and FR).
