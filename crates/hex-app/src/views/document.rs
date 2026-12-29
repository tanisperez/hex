//! An open file: what is read of it and how it is shown.

use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::*;
use hex_core::layout::{Layout, Selection};
use hex_core::{ByteOrder, Change, Class, Counts, Encoding, Map, Text};
use hex_file::{Buffer, Running, Snapshot};
use telaio_ui::components::PaintedAcross;

use crate::state::geometry::Side;
use crate::state::pages::Piece;
use crate::state::settings::OrderChoice;
use crate::state::typing::{Half, Mode, Target};

use super::find::Search;

/// How many bytes the values of the inspector may need before and after the cursor.
const NEAR_BEFORE: u64 = 40;
const NEAR_AFTER: u64 = 80;
/// The longest selection that is read as a number.
const MAX_NUMBER: u64 = 31;

pub(super) enum Content {
    /// It is being opened for the first time.
    Opening,
    /// Why it cannot be read.
    Failed(String),
    Ready(Buffer),
}

/// The bar over the bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Notice {
    /// It looks like EBCDIC and is read as something else: how much of it, from 0 to 1.
    Ebcdic(f64),
    /// The file is not the one on screen anymore.
    Changed,
}

/// Long work that needs the bytes to stay as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Work {
    Saving,
    Replacing,
}

pub(super) struct Busy {
    pub work: Work,
    pub running: Running,
    pub _tick: Task<()>,
}

/// The kinds of the parts of the file, as its map draws them.
pub(super) type Bands = Rc<[(Class, usize)]>;

pub(super) struct Document {
    pub id: u64,
    pub path: PathBuf,
    pub content: Content,
    pub encoding: Encoding,
    /// The byte order that was chosen for this file, instead of the one of the settings.
    pub order: Option<ByteOrder>,
    /// Whether it shows as records.
    pub records: bool,
    pub record_length: u64,
    pub selection: Selection,
    pub side: Side,
    /// What the keys do.
    pub mode: Mode,
    /// The first digit of the byte at the cursor, while it waits for the second one.
    pub half: Option<Half>,
    pub busy: Option<Busy>,
    /// The first row on screen, with the part of it that is out.
    pub top: f64,
    /// The bytes that each row had when [`Self::top`] was set.
    pub per_row: u64,
    /// How far the bytes are moved to the left.
    pub across: PaintedAcross,
    /// The bytes around what is on screen.
    pub piece: Piece,
    pub reading: Option<(Range<u64>, Task<()>)>,
    /// The bytes around the cursor when it is far from what is on screen.
    pub near: Piece,
    pub reading_near: Option<(Range<u64>, Task<()>)>,
    pub map: Map,
    pub bands: Option<(Encoding, Bands)>,
    pub map_task: Option<(Running, Task<()>)>,
    pub notice: Option<Notice>,
    pub opening: Option<Task<()>>,
    pub search: Option<Search>,
}

impl Document {
    pub fn new(id: u64, path: PathBuf, encoding: Encoding, record_length: u64, mode: Mode) -> Self {
        Document {
            id,
            path,
            content: Content::Opening,
            encoding,
            order: None,
            records: false,
            record_length,
            selection: Selection::default(),
            side: Side::Hex,
            mode,
            half: None,
            busy: None,
            top: 0.0,
            per_row: 0,
            across: PaintedAcross::default(),
            piece: Piece::default(),
            reading: None,
            near: Piece::default(),
            reading_near: None,
            map: Map::default(),
            bands: None,
            map_task: None,
            notice: None,
            opening: None,
            search: None,
        }
    }

    pub fn buffer(&self) -> Option<&Buffer> {
        match &self.content {
            Content::Ready(buffer) => Some(buffer),
            _ => None,
        }
    }

    /// The bytes of now, to read them in the background.
    pub fn snapshot(&self) -> Option<Snapshot> {
        self.buffer().map(Buffer::snapshot)
    }

    pub fn len(&self) -> u64 {
        self.buffer().map_or(0, Buffer::len)
    }

    /// Whether there are bytes to move among.
    pub fn has_bytes(&self) -> bool {
        self.len() > 0
    }

    pub fn is_inserting(&self) -> bool {
        self.mode == Mode::Insert
    }

    /// Whether the bytes are on screen. An empty file has a place to insert the first one.
    pub fn shows_bytes(&self) -> bool {
        self.has_bytes() || (self.is_inserting() && self.buffer().is_some())
    }

    /// The offsets of the bytes selected. None after the last byte of the file.
    pub fn selected(&self) -> Range<u64> {
        self.selection.range(self.len())
    }

    /// Where the keys write. `None` when they do not.
    pub fn target(&self) -> Option<Target> {
        let writes = self.mode != Mode::ReadOnly && self.busy.is_none();
        self.buffer().filter(|_| writes).map(|buffer| Target {
            insert: self.is_inserting(),
            selection: self.selection,
            len: buffer.len(),
        })
    }

    pub fn is_dirty(&self) -> bool {
        self.buffer().is_some_and(|buffer| buffer.edits.is_dirty())
    }

    pub fn counts(&self) -> Counts {
        self.buffer()
            .map_or(Counts::default(), |buffer| buffer.edits.counts())
    }

    /// Shows some changes that are made already. `known` are the new bytes of the only one.
    pub fn show_changes(&mut self, changes: &[Change], known: Option<&[u8]>) {
        let Content::Ready(buffer) = &self.content else {
            return;
        };
        // What was being read is not the file of now.
        self.reading = None;
        self.reading_near = None;
        for piece in [&mut self.piece, &mut self.near] {
            *piece = match changes {
                [only] => piece.changed(only, buffer.edits.spans(), known),
                _ => Piece::default(),
            };
        }
    }

    pub fn order(&self, setting: OrderChoice) -> ByteOrder {
        self.order.unwrap_or_else(|| setting.order(self.encoding))
    }

    /// Keeps the first byte on screen when the rows have another length.
    pub fn follow_rows(&mut self, layout: &Layout) {
        if self.per_row != layout.per_row {
            let first = self.top.floor() * self.per_row as f64;
            self.top = (first / layout.per_row as f64).floor();
            self.per_row = layout.per_row;
        }
        self.top = layout.clamp(self.top);
    }

    /// Some bytes, when they are in memory.
    pub fn slice(&self, range: Range<u64>) -> Option<&[u8]> {
        slice([&self.piece, &self.near], range)
    }

    /// The bytes that the inspector reads.
    pub fn near_range(&self) -> Range<u64> {
        let cursor = self.selection.cursor;
        cursor.saturating_sub(NEAR_BEFORE)..cursor.saturating_add(NEAR_AFTER).min(self.len())
    }

    /// The text around the cursor and the place of the cursor in it.
    pub fn at_cursor(&self) -> Option<(Text<'_>, usize)> {
        let range = self.near_range();
        let cursor = (self.selection.cursor - range.start) as usize;
        let text = Text {
            encoding: self.encoding,
            offset: range.start,
            bytes: self.slice(range)?,
        };
        (cursor < text.bytes.len()).then_some((text, cursor))
    }

    /// The bytes selected, when they can be a number. A longer selection is none.
    pub fn number_bytes(&self) -> &[u8] {
        let selected = self.selected();
        if selected.is_empty() || selected.end - selected.start > MAX_NUMBER {
            return &[];
        }
        self.slice(selected).unwrap_or_default()
    }

    /// The map in the encoding of now. It is worked out once for each one.
    pub fn bands(&mut self) -> Bands {
        match &self.bands {
            Some((encoding, bands)) if *encoding == self.encoding => bands.clone(),
            _ => {
                let bands: Bands = self.map.bands(self.encoding).into();
                self.bands = Some((self.encoding, bands.clone()));
                bands
            }
        }
    }

    pub fn set_encoding(&mut self, encoding: Encoding) {
        self.encoding = encoding;
        if matches!(self.notice, Some(Notice::Ebcdic(_))) {
            self.notice = None;
        }
    }
}

/// Some bytes, when one of the pieces has all of them.
pub(super) fn slice(pieces: [&Piece; 2], range: Range<u64>) -> Option<&[u8]> {
    pieces
        .into_iter()
        .find_map(|piece| piece.slice(range.clone()))
}
