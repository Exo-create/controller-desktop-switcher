# Development

## Requirements

- Rust **1.88** or newer (`rust-version` in `Cargo.toml`), with `rustfmt` and `clippy`.
- Linux for day-to-day work. The Windows build is checked by CI. Cross-compiling locally (`--target x86_64-pc-windows-msvc`) also works if you have that target and a linker.
- Optional: `cargo-audit` (`cargo install cargo-audit --locked`).

## Everyday commands

```bash
cargo fmt --all                                         # format (rustfmt.toml: width 140)
cargo test --workspace --locked                         # all tests
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo audit --deny warnings                             # dependency advisories
cargo build --release --locked
bash packaging/test-install-handover.sh                 # install.sh hands over to a changed install.sh (normal user)
```

Run without installing:

```bash
./target/release/cds-daemon --dry-run      # foreground; gestures are logged, nothing is executed
./target/release/cds                       # settings interface
./target/release/cds help                  # command line
./target/release/cds __complete --current=st --    # what Tab would propose after "cds st"
./target/release/cds-probe list
```

## Conventions

- Program output and documentation in English. Code comments may be in French.
- Never add an API that grabs, writes to or emulates input devices, or injects input: `crates/input/tests/no_grab.rs` will fail. A legitimate exception (only the log file today) must carry `// no_grab: allowed (reason)` on the same line.
- Platform code stays behind `cfg(unix)` / `cfg(windows)` in `wm`, `input`, `platform`, `daemon` and the TUI's `system*.rs`. Logic that can be tested without a system goes in `gestures`, `config` or `wm::focus`.
- Configuration limits and timings are named constants, not literals.
- No `unwrap` / `expect` in production paths unless the invariant is local and obvious.

## Continuous integration

`.github/workflows/ci.yml`, on every push to `main` and on `v*` tags:

| Job | Does |
| --- | --- |
| `linux` | `cargo fmt --check`, tag matches `Cargo.toml` (on tags), tests, clippy `-D warnings`, `install.sh` handover test |
| `audit` | `cargo audit --deny warnings` |
| `windows` | tests, clippy, release build, `install.ps1` handover test, **`install.ps1` end to end** (GNU build with MinGW removed from `PATH`, like a machine that only has rustup, install, `cds status`, `cds update --check`, PowerShell 7 and 5.1 completion, uninstall), portable zip, Inno Setup installer; uploads the artifact `controller-desktop-switcher-windows` |
| `release` | when the `Cargo.toml` version has no release yet (or on a `v*` tag pushed by hand): creates the tag and the GitHub release with the installer and the portable zip |

Third-party actions are pinned to commit hashes. Update them deliberately.

## Packaging

- **Arch / Omarchy:** `packaging/arch/PKGBUILD` builds from the local checkout (`makepkg -si`, wrapped by `install.sh`). `check()` runs the tests. `pkgver()` derives the version from `Cargo.toml` and the git history.
- **Arch completion scripts** are generated at package time by `cds completions bash|zsh|fish`.
- **Installation scripts change too.** `install.sh` and `install.ps1` first check out the version to install; if that version has a different script, they run the new one with `--here` / `-Here` (no second checkout) so the steps are always those of the version being installed. `packaging/test-install-handover.sh` / `.ps1` check it on a throwaway repository (CI runs both). A user's first update runs the script of the version they have, so a new script must still be started correctly by that handover: keep `--here`/`-Here`, `--update`/`-Update` and `--no-open`/`-NoOpen`.
- **Windows:** `packaging/windows/cds.iss` (Inno Setup 6), per-user, no administrator rights, optional user `Path` entry. Built in CI with `ISCC /DAppVersion=<version>`. Most users install with `install.ps1` instead (build from the clone, GNU toolchain); CI runs it end to end on Windows.

## Releasing

Users follow **releases** by default: `install.sh`, `install.ps1` and `cds update` install the highest tag `vX.Y.Z` (pre-releases such as `v1.0.0-rc1` are ignored) and never go back to an older version. The development channel (`--dev`, `cds config channel dev`) follows every commit of `main`. Work happens on `main`; a release is a tag on `main`.

1. Update `version` in the root `Cargo.toml` and run `cargo build` so `Cargo.lock` follows. The stable channel compares the release tag with the version compiled into `cds`.
2. Run every check above. Run the relevant hardware checks in [TESTING.md](TESTING.md) and record the results in [RESULTS.md](RESULTS.md).
3. Commit and push to `main`. That is all: when CI passes on a commit whose version has no tag yet, its `release` job creates the tag `v<version>` on that commit and publishes the GitHub release with the Windows installer and the portable zip (release notes generated from the commits; a version with `-`, such as `1.0.0-rc1`, is marked as a pre-release and ignored by the stable channel). From then on, `cds update` offers it to everyone on the stable channel.

Pushing a commit without changing the version publishes nothing. Pushing a tag `v<version>` by hand also works (it must match `Cargo.toml`, CI checks it).

To try local changes without a release: `./install.sh --here` (or `.\install.ps1 -Here`).

## Texts and translations

Every text shown by `cds` lives in `crates/tui/locales/en.ftl` and `fr.ftl`, used through `t!("key")`. Add a key to both files (the tests fail otherwise) and read [LOCALIZATION.md](LOCALIZATION.md) for the conventions. Colours and symbols come from `theme.rs` through the components of `widgets.rs`: pages never choose a colour or a glyph themselves. A clickable element registers itself with `widgets::hit` while it is drawn and acts through an existing key or action.

