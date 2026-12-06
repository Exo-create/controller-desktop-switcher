# Localization

`cds` (the settings window and the command line) is available in English and French. The Console tab uses the same translated command definitions as the command line, so its help and suggestions follow the language too; only clap's own words ("Usage:", its error sentences) stay in English, as on the command line. The service (`cds-daemon`, `cds-service`) and `cds-probe` print technical logs and reports in English on purpose: they are what users paste into bug reports. The one thing the service shows the user, the emergency switch notification, follows the cds language (setting, or the system language through `platform::locale`, the same detection as `cds`): its four texts are in `crates/daemon/src/notice.rs`, in English and French, since the service does not load Fluent.

## How it works

- Library: [`fluent-bundle`](https://crates.io/crates/fluent-bundle) (Project Fluent). Fluent handles plurals and grammar in the translation file itself, so the code never contains `if n == 1` or language tests.
- Files: `crates/tui/locales/en.ftl` (reference) and `crates/tui/locales/fr.ftl`. They are embedded in the binary at build time (`include_str!`): nothing to install, nothing to read at start-up.
- Code: `t!("key")` returns a `&'static str` (formatted once per language, then kept: memory is bounded by the number of keys); `t!("key", name = value, n = 3)` returns a `String`. See `crates/tui/src/i18n.rs`.
- Language: `[interface] language = "auto" | "en" | "fr"`. Auto follows the system (Linux: gettext order `LANGUAGE` → `LC_ALL` → `LC_MESSAGES` → `LANG` → `/etc/locale.conf`; Windows: preferred UI languages through `sys-locale`), English if the system language is not available. The language is applied before every frame and every event, so a change in Settings shows at once.
- Fallback: a key missing from `fr.ftl` is shown in English. A raw key is never shown (tests forbid missing English keys).

## Writing keys

- Keys are grouped by context: `tab-`, `hint-` (bottom bar), `key-` (keyboard key names), `setting-`, `choice-`, `notice-`, `question-`, `button-`, `help-`, `cli-`…
- Bottom-bar labels may have a `.short` attribute, used when the terminal is narrow:

  ```ftl
  hint-add-app = add app
      .short = add
  ```

- A key inside a sentence is written between backquotes; it is drawn as a key, and each language keeps its own word order:

  ```ftl
  apps-empty-how = Open Discord, your browser… then press `a` and pick its window.
  ```

  Key names `Enter`, `Esc`, `Space`, `Tab` are written in English in the file and shown translated (`Entrée`, `Échap`…).
- Plurals use Fluent selectors (French treats 0 and 1 as singular):

  ```ftl
  question-delete-app = { $n ->
      [0] Delete { $name }?
      [one] Delete { $name } and its shortcut?
     *[other] Delete { $name } and its { $n } shortcuts?
  }
  ```

- A continuation line must not start with `.`, `*` or `[` (Fluent reads them as syntax).
- Do not translate controller button names (R3, View, Menu, D-pad, A/B/X/Y) or command names (`cds update`).
- French: "vous", short sentences, typographic spaces before `:` `?` `;` and guillemets « ».

## Checks

`cargo test -p cds-tui i18n` runs:

- both files parse without errors, have no duplicate key, and have exactly the same keys;
- every `t!("…")` used in `crates/tui/src` exists in `en.ftl`;
- detection rules (LANGUAGE, LC_*, `C` locale, `/etc/locale.conf`, unsupported languages);
- runtime switching, plurals, English fallback, no Unicode isolation marks.

Other tests render the whole window in French, check that settings texts stay within their length limits in every language, and that the French bottom bar never overflows.

## Adding a language

1. Copy `en.ftl` to `<code>.ftl` (for example `de.ftl`) and translate every value (keep the keys and `{ $variables }`).
2. In `crates/tui/src/i18n.rs`: add a `Lang` variant, its `source()` (`include_str!`), `tag()`, `index()`, add it to `Lang::ALL`, to `lang_of()` and to `decimal()` if it writes decimals differently.
3. In `crates/config/src/lib.rs`: add the choice to `Language` (`De = "de"`); in `crates/tui/src/settings.rs`: add it to the Language choices (its name in its own language) and in `app.rs` to the "Auto (…)" name.
4. Run `cargo test -p cds-tui`; the key-equality test lists any key you missed. Check lengths with `cargo test -p cds-tui texts_stay_short`.
