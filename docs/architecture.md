# Architecture

Hex is a Cargo workspace. Only `hex-app` knows about windows: the other crates have no gpui and are
tested without one.

```
hex-app       window, views and state
 ├─ hex-cli      command line: --help, --version, what to open
 ├─ hex-file     reads a file by parts: bytes, search, map, checksums, export
 └─ hex-core     encodings, values, offsets, rows, copies (no IO)
```

`telaio-ui` gives the design system and the common components, and `telaio-app` the application shell
(language, logs, window).

## The window

`AppView` (`views/root.rs`) holds the state of the window, with one `Document` for each tab. Every other
module of `views/` adds one part of it: the title bar, the bytes, the map, the inspector, the search,
each dialog. The state without views lives in `state/` and is unit tested.

## Showing a file

1. The user opens `backup.img`, of 40 GB. `Source::open` notes its size and its date, and reads nothing.
2. The window has room for 28 rows of 16 bytes. `Layout` says which bytes those are.
3. `state/pages.rs` asks for them with 512 KB before and after. They are read in the background and
   stay in one `Piece`.
4. Scrolling to 128 KB from an end of the piece asks for the next one, before it is needed.
5. A jump far away, with the map or with an offset, shows the offsets at once and the bytes when they
   arrive.

Each frame paints only the rows on screen (`views/paint.rs`), on a canvas. Each different byte and color
is shaped once in each frame. The horizontal scroll and the vertical one are numbers of the document, not
of gpui: 40 GB in rows of 22 pixels are more pixels than a float can count.

A character of UTF-8 takes several bytes: its first byte shows it and the others show nothing.

## Encodings

`Encoding` has 20 of them. The ones of one byte are tables of 256 characters, generated from iconv
(`tables.rs`). `Text::decode` tells what a byte is: a character and how many bytes it takes, a byte
without a character, or the rest of the one before.

`detect.rs` looks at the first bytes when a file opens. A BOM chooses UTF-8 or UTF-16. When most of the
bytes are letters, digits and spaces in EBCDIC, and clearly fewer in ASCII, a notice offers to read it so.

## The map

The strip beside the bytes is the scrollbar. `hex_file::sample` reads up to 64 KB of each of 512 parts of
the file and notes which kind of byte has the most. The results of a search are marks over it.

## Search, checksums and copies

`hex_file::search` reads the file in blocks, one after another, and stops at 10,000 results. Each result
keeps the bytes around it, so the list never reads the disk. Changing the query drops the `Running` of
the search, and the thread stops at its next block. The information dialog works the same way, and
calculates the four checksums and the histogram in one reading.

A copy has a limit of 16 MB. A larger selection can be saved to a file, which is written under another
name and renamed at the end.

## A file that changes

The bytes on screen are the ones of the file as it was opened. When the window gets the focus, the size
and the date on the disk are compared with the ones noted. If they differ, a notice offers to reload.
Reading past the end of a file that shrank is an error, and the window says so.

## The updater

`state/update.rs` holds who Hex is for `telaio-update`, and `views/update.rs` puts its button in the
title bar. It exists only in the builds of the releases (`HEX_UPDATER=github`).

## Files Hex writes

| File | Where | What |
| --- | --- | --- |
| `settings.toml` | config folder (`~/.config/hex`, `%APPDATA%\hex`) | every setting |
| `records.toml` | config folder | the record length of the last 200 files where it was changed |
| `window.toml` | config folder | the size of the window and whether it was maximized |
| `hex.log` | `~/.local/state/hex`, `%LOCALAPPDATA%\Hex\logs` | the log, rotated at 5 MB, 10 files |
