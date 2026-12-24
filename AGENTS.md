# Agent guide for SoulMarket

SoulMarket is a plugin for [Soulshale](https://github.com/hthoene/soulshale), a Minecraft Java server,
ported from [ChestShop](https://github.com/ChestShop-authors/ChestShop-3). Before you change anything,
read the guide
[Building plugins with an AI agent](https://github.com/hthoene/soulshale/blob/dev/docs/plugins-agents.md).
It explains owners and threads, where to look up events and functions, and the rules below with examples.

## This plugin

- Kind: native (Rust, edition 2024, toolchain in `rust-toolchain.toml`)
- Oldest Soulshale release supported: `v0.1.0-beta.39+mc26.4.1` (the SDK is pinned to it in `Cargo.toml`)
- Build: `cargo build --release`; package: `scripts/package.sh`
- Test: `cargo test` for the logic; on a local server with
  [soulshale-bots](https://github.com/hthoene/soulshale-bots)

## Code rules

- Everything in the repository is in English; only `lang/` holds translations, English always among them.
- At most 400 lines per file and 80 per function (tests do not count).
- Before every handover: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- No `unwrap`, `expect` or `panic` outside tests; return errors and log them readably.
- Never block the server: files, databases and the network go to the background. The one exception is the
  trade journal, one short line that has to be written before money moves (and rewritten when it reaches
  64 KiB or a write failed).
- No credentials in code, no dead code, no copied blocks.
- Dependencies only when really needed, with a fitting licence and a fixed version; `Cargo.lock` is committed.
  After a change of dependencies or toolchain run `scripts/third-party-licenses.py`.
- Unit tests for all logic, and a run on a test server with two worlds and players.

## Layout

| Place | Job |
|---|---|
| `src/lib.rs` | Start and registration |
| `src/config.rs` | Typed settings with defaults and `config-version` |
| `src/logic/` | Rules without server calls, fully testable; it uses nothing else of the plugin |
| `src/events/`, `src/commands/`, `src/menus/` | The connection to the game, one job per file |
| `src/trade/` | One click at a shop: checks, money, journal, items, messages |
| `src/storage.rs` | Saving and loading |
| `src/access.rs` | What protection plugins are asked about a chest |
| `src/notices.rs` | What owners are told, now or at their next join |
| `src/record.rs` | The server log of trades and removed shops |
| `src/seen.rs` | What hoppers found out about containers |
| `src/placeholders.rs` | The placeholders |

A new feature gets a file of its own. A new message goes into `lang/en_us.json` and `lang/de_de.json`; tests
compare them with each other and with the keys the code names. A shop's data is on its sign
(`soulmarket:shop`): keep its format readable for old shops.

One `unsafe` block exists, in `src/state.rs`, to read a world's name; add no other.

## Rules

- **Look it up, don't guess.** Check every API in the SDK source or `cargo doc --open`; do not
  assume a Paper API exists.
- **No main thread.** Callbacks run on the owner of their subject with a context valid only
  during the call. Never block in a callback; files, databases and HTTP go to
  `scheduler::run_async`, and back to the game with `scheduler::run_on`.
- **Release your own locks before calling into the server.** A call may wait for another
  world's thread.
- **No panics on input.** Return `Result`; no `unwrap` or `expect` on anything from players,
  commands, configs, files or packets. Check lengths and ranges.
- **No dupes.** Take items or money first, check that it worked, then give, in the same
  callback. Lock menu buttons with `LockedSlots`.
- **Hot paths stay cheap.** Resolve keys in `load`, no allocations or lookups in frequent
  handlers, no O(n²), no polling. Use `threading = "concurrent"` (WASM: `"per-owner"`) for
  frequent events.
- **Texts in the player's language.** Ship `lang/<locale>.json` (Minecraft's language file
  format) and send `Component::translatable("myplugin.key")`: the server renders the plugin's
  own keys per player. Item names and lore stay untranslated (as on Paper): render those with
  `translations::pattern`.
- **Least rights.** Permission nodes with safe defaults; WASM `permissions` only what is used.
- **Clean and extensible.** One job per module, config in a typed struct with defaults and a
  `config-version`, pure logic without SDK calls (unit-tested), extension points as plugin events
  and services (standard contracts first).
- **Compatibility.** SemVer for the plugin, a changelog entry per release; keep the SDK pinned to
  the oldest supported Soulshale release.
- **Keep the docs true.** README: commands, permissions, config keys, events and services for
  addons, supported Soulshale versions.

## Before a release

Run the checklist in
[Before publishing](https://github.com/hthoene/soulshale/blob/dev/docs/plugins-agents.md#10-before-publishing).
To list the plugin on [soulshale.org/plugins](https://soulshale.org/plugins): public GitHub
repository, topic `soulshale-plugin`, a short description.
