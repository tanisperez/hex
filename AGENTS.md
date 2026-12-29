# AGENTS.md

Guidance for AI agents working on Hex.

The rules shared by every Rust desktop app are imported below. This file only adds what is specific
to Hex, and wins where the two differ.

@~/.claude/rust/RULES.md

## Project

Hex is a light hex editor for **Linux and Windows** (not macOS), written in Rust with `gpui-kit` and
telaio. It is a bit like HxD, and it reads EBCDIC.

The design is an Artifact: https://claude.ai/artifact/3nA39LqVvCnjK7wYqMRYza. Its owner edits it:
read the live page before changing it or writing UI, never a local copy.

## Decisions taken (2026-12-29)

- Name **Hex**, binary and package `hex`, app id `codes.tanis.hex`, prefix `HEX_`.
- **Hex edits, and nothing changes in the file until it is saved.** The changes live in memory over the
  file (`hex-core/src/edit.rs`). Up to 16 MB of changes that do not move anything are written over it;
  the rest writes another file that takes its name. A `.bak` that is there is never replaced.
- 20 encodings in three groups: the most common ones, EBCDIC and others. The preferred page of EBCDIC
  is 1145, Spain with €.
- Opening a file never guesses in silence: one that looks like EBCDIC gets a notice with a button. Only
  a BOM chooses the encoding.
- **Graphite** is the default theme: its grays leave the color to the bytes. The icon is a hexagon with
  "01" on an amber tile.
- English, Spanish, Galician and Italian.
- `gpui-kit` stays at the version telaio pins. `cargo tree -d --depth 0 | grep gpui` prints nothing.
- Website: https://hex.tanis.codes, from Ollada's: `site/`, in English, with the amber of the icon as
  its accent. It serves `install.sh`.
- Only a tarball with the install script on Linux, and the installer and the portable zip on Windows.
- No installer makes Hex the default application of anything. On Windows, "Open with Hex" in the menu of
  every file is an option that starts unchecked.

## Architecture

See `docs/architecture.md`. In short: `hex-core` (no IO), `hex-file` (reads and saves files, no gpui), `hex-cli`,
and `hex-app` with `state/` and `views/`.

## Rules

- `render` never touches the disk, and does no work in proportion to the size of the file. Only the
  bytes on screen are drawn.
- Nothing blocks the window: reading, searching, the checksums and long copies go to a background
  thread, and stop when nobody waits for them.
- An idle window does no work.
- A file can change or shrink while it is open. What cannot be read is an error on screen, never bytes
  that are made up.
- The bytes are painted (`views/paint.rs`), not laid out: one element for each byte would be too slow.
- The names, the paths and the content of the files never go to the log.
- The tables of the encodings (`hex-core/src/tables.rs`) are generated with iconv. They are not edited
  by hand.

## Dependencies to watch

Few read what a file has: `memchr` for the search, and `crc32fast`, `md-5`, `sha1` and `sha2` for the
checksums. MD5 and SHA-1 only identify a file, nothing trusts them.

## Testing

- `HEX_LOG=debug` raises the level of the log, which is in `~/.local/state/hex/`.
- `HEX_OPEN` starts in a part of the app: `records`, `find`, `replace`, `insert`, `fill`, `go-to`,
  `information`, `encodings`, or `settings-appearance`, `-view`, `-text`, `-editing`, `-shortcuts` and `-about`.
- An app under test runs with its own `XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME` and
  `XDG_DATA_HOME`.
- In the headless sway a window is active only while a keyboard is there, that is, while `wtype` runs.
  What happens when the window gets the focus needs a `keys` before.
- `site/screenshots/CUSTOMERS.DAT` is a made-up file for the tests and the screenshots: EBCDIC 1145, 1,204
  records of 80 bytes with COMP-3 numbers. Nobody in it exists.
- A change the user sees updates `site/docs-src/pages/` in the same commit, and `make docs` passes.
- `packaging/linux/test-install.sh` tests the install script without network.

## Commands

`make` lists them. Before a task is done: `make format`, `make lint` and `make test`.
