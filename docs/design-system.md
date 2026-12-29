# Design system

The design lives in an [Artifact](https://claude.ai/artifact/3nA39LqVvCnjK7wYqMRYza). Visual changes
start there, and the live page is read before writing code. This page holds what the code needs.

## Rules

- Colors only from `cx.palette()` and `palette.bytes(..)`. The themes come from telaio; **Graphite** is
  the default one.
- Sizes only from `telaio_ui::metrics` and `theme/metrics.rs`.
- Every control has a hover and an active state, and every region that can overflow scrolls.

## Colors of the bytes

`theme/bytes.rs` adds them to the palette, and it is the only place with colors of its own. The kind of a
byte depends on the encoding: `40` is a space in EBCDIC and `@` in ASCII.

| Kind | What it is | Color |
| --- | --- | --- |
| Text | ASCII letters, digits and signs | the text of the theme |
| Accents and symbols | any other character, or a byte out of the table | orange |
| Control | control codes | blue |
| Filler | `00` and spaces | gray |

The cursor is a full cell on the side with the focus and an outline on the other. The current result of a
search has its own yellow, and the other results a fainter one. What has changed and is not saved has a green
line under it and a faint green behind, in the bytes, in the text and in the map (`success`). When
inserting, the cursor is a line before the byte.

## Sizes

| Part | Size |
| --- | --- |
| Title bar | 40 |
| Tabs | 36 |
| Header of the columns | 32 |
| Search bar | 44 |
| Replace bar | 40 |
| Notice | 38 |
| Inspector and results | 320 |
| Map | 16 |
| Status bar | 30 |
| Menu of modes | 316 |

In a narrow window the bytes of each row go down by eights until they fit, and the status bar leaves out
the decimal offset. Records never change their length: they scroll sideways.

## Icon

A hexagon with "01" on an amber tile (`packaging/icons/hex.svg`). The PNG files and `hex.ico` come from
it.

## Dialogs

A dialog as tall as its content uses `ModalPlacement::DEFAULT`, a tenth from the top: centered, it
would start in the middle of the window.
