# Architecture

Hex is a Cargo workspace. Only `hex-app` knows about windows: the other crates have no gpui and are
tested without one.

```
hex-app       window, views and state
 ├─ hex-cli      command line: --help, --version, what to open
 ├─ hex-file     reads a file by parts and saves it: bytes, changes, search, map, checksums
 └─ hex-core     encodings, values, offsets, rows, copies, edits (no IO)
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

## Editing

The file on the disk does not change until it is saved. `Edits` (`hex-core/src/edit.rs`) says what the
document is now, as a list of spans: parts of the file, and bytes that were added.

1. The user opens `CUSTOMERS.DAT`, of 96,320 bytes. `Edits` has one span: the whole file.
2. Typing `C3` at the offset 32 in Overwrite makes three: bytes 0 to 31 of the file, `C3`, and the file
   from the byte 33.
3. `Snapshot::read` puts together the bytes of a range from those spans. The bytes on screen, the search,
   the map, the checksums and the copies all read from a `Snapshot`, so they see the changes.
4. Undo goes back to the list of before. Filling a gigabyte is one span with the bytes that repeat.

`state/typing.rs` tells what each key does to the bytes, without a window, and `views/editing.rs` applies
it.

## Saving

`Buffer::plan` takes what has to be written, and `SavePlan::save` writes it in the background
(`hex-file/src/save.rs`):

- **Nothing has moved, and 16 MB or less have changed**: only those places are written, over the same
  file. If a write fails, the ones already done go back to what they were. One byte in a disk image of
  40 GB takes no time.
- **Anything else**: the whole file is written beside the first one with another name (`.PID.part`) and
  then it takes its name. Its permissions stay, and a link still points to it. The devices of `/dev` are
  never replaced.

Before the first save after opening, the file is copied to `.bak`, unless it is over 1 GB or there is one
already: the oldest copy is the one that matters. If the copy fails, nothing is saved. If the file changed
on the disk since it was opened, nothing is saved either.

The spans point to the file as it was opened. Saving over it changes those bytes, so `Buffer` keeps the
ones that were there: undo still works after a save.

## The map

The strip beside the bytes is the scrollbar. `hex_file::sample` reads up to 64 KB of each of 512 parts of
the file and notes which kind of byte has the most. The results of a search and the changes are marks over
it.

## Search, checksums and copies

`hex_file::search` reads the file in blocks, one after another, and stops at 10,000 results. Each result
keeps the bytes around it, so the list never reads the disk. Changing the query drops the `Running` of
the search, and the thread stops at its next block. The information dialog works the same way, and
calculates the four checksums and the histogram in one reading.

A copy has a limit of 16 MB. A larger selection can be saved to a file, which is written under another
name and renamed at the end.

## A file that changes

The bytes on screen are the ones of the file as it was opened. When the window gets the focus, the size
and the date on the disk are compared with the ones noted. If they differ, a notice offers to reload, or
to save the changes with another name.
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
| `NAME.bak` | beside the file | the original, on the first save |
| `hex.log` | `~/.local/state/hex`, `%LOCALAPPDATA%\Hex\logs` | the log, rotated at 5 MB, 10 files |
