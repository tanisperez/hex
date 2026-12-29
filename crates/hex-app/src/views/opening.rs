//! Opening files, reading them again and what is said about them over the bytes.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::{Encoding, detect};
use hex_file::{Buffer, FileError, Running, Snapshot, Source, sample};
use rust_i18n::t;
use telaio_ui::components::{EmptyState, PrimaryButton, SecondaryButton};

use crate::state::format;
use crate::state::launch::{absolute, name_of};
use crate::state::pages::{Piece, wanted};
use crate::state::settings::OpenAs;
use crate::state::typing::Mode;
use crate::theme::PaletteExt;
use crate::theme::metrics::NOTICE_HEIGHT;

use super::document::{Content, Document, Notice};
use super::root::AppView;
use super::widgets::{notice_button, notice_close};

/// How much of a file is looked at to know its encoding.
const SAMPLE: usize = 64 << 10;

/// A file as it was read for the first time, or again.
struct Opened {
    buffer: Buffer,
    /// Whether the system lets it be written.
    writable: bool,
    piece: Piece,
    mark: Option<Encoding>,
    /// How much of it reads as EBCDIC, when it looks like it.
    ebcdic: Option<f64>,
}

/// Blocking.
fn open(path: &Path, seen: std::ops::Range<u64>) -> Result<Opened, FileError> {
    let source = Source::open(path)?;
    let writable = source.can_write();
    let buffer = Buffer::new(source);
    let source = buffer.snapshot();
    let first = source.read(0, SAMPLE)?;
    // The same part that was on screen, so a file read again does not blink.
    let start = seen.start.min(source.len());
    let count = (seen.end.max(start) - start) as usize;
    let bytes = match (start, count <= first.len()) {
        (0, true) => first[..count].to_vec(),
        _ => source.read(start, count)?,
    };
    Ok(Opened {
        piece: Piece {
            offset: start,
            bytes: bytes.into(),
        },
        mark: detect::mark(&first),
        ebcdic: detect::ebcdic(&first),
        writable,
        buffer,
    })
}

fn message(error: &FileError) -> String {
    match error {
        FileError::Io(error) => reason(error),
        FileError::Folder => t!("error.folder").into_owned(),
        FileError::NotSeekable => t!("error.not_seekable").into_owned(),
    }
}

/// Why something could not be read or written, in the words of the system.
pub(super) fn reason(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::UnexpectedEof => t!("error.shorter").into_owned(),
        _ => error.to_string(),
    }
}

impl AppView {
    pub(super) fn ask_to_open(&mut self, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(t!("open.title").into_owned().into()),
        });
        cx.spawn(async move |this, cx| match asked.await {
            Ok(Ok(Some(paths))) => {
                let _ = this.update(cx, |view, cx| view.open_paths(paths, cx));
            }
            Ok(Err(error)) => log::warn!("the system could not ask for a file: {error}"),
            _ => {}
        })
        .detach();
    }

    /// Opens each file in its tab. One that is already open only comes to the front.
    pub(super) fn open_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        for path in absolute(&paths, Path::new("")) {
            let open = self.documents.iter().position(|other| other.path == path);
            self.active = match open {
                Some(index) => index,
                None => {
                    let length = self.lengths.length(&path);
                    let length = length.unwrap_or(self.settings.record_length as u32);
                    let encoding = match self.settings.open_as {
                        OpenAs::Ebcdic => self.settings.ebcdic,
                        _ => self.settings.encoding,
                    };
                    let id = self.next_id;
                    self.next_id += 1;
                    self.documents.push(Document::new(
                        id,
                        path,
                        encoding,
                        length.into(),
                        self.settings.mode,
                    ));
                    self.read_file(self.documents.len() - 1, true, cx);
                    self.documents.len() - 1
                }
            };
        }
        self.tab_changed(cx);
    }

    /// Reads the file on screen again.
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        if self.document().is_some() {
            self.read_file(self.active, false, cx);
        }
    }

    fn read_file(&mut self, index: usize, first: bool, cx: &mut Context<Self>) {
        let detects = self.settings.open_as == OpenAs::Detect;
        let document = &mut self.documents[index];
        let (id, path) = (document.id, document.path.clone());
        let seen = match first {
            true => wanted(0..0, 0..1, u64::MAX).unwrap_or_default(),
            false => document.piece.range(),
        };
        let read = cx.background_spawn(async move { open(&path, seen) });
        document.opening = Some(cx.spawn(async move |this, cx| {
            let opened = read.await;
            let _ = this.update(cx, |view, cx| {
                let Some(document) = view.documents.iter_mut().find(|other| other.id == id) else {
                    return;
                };
                document.opening = None;
                document.notice = None;
                document.search = None;
                document.busy = None;
                document.reading = None;
                document.reading_near = None;
                document.near = Piece::default();
                match opened {
                    Ok(opened) => {
                        document.piece = opened.piece;
                        document.selection = document.selection.within(opened.buffer.len());
                        document.half = None;
                        document.content = Content::Ready(opened.buffer);
                        if first && !opened.writable {
                            document.mode = Mode::ReadOnly;
                        }
                        if first && detects {
                            match opened.mark {
                                Some(mark) => document.encoding = mark,
                                None => {
                                    document.notice = opened
                                        .ebcdic
                                        .filter(|_| !document.encoding.is_ebcdic())
                                        .map(Notice::Ebcdic)
                                }
                            }
                        }
                        read_map(document, Duration::ZERO, cx);
                    }
                    Err(error) => {
                        log::warn!("a file cannot be opened: {error}");
                        document.piece = Piece::default();
                        document.content = Content::Failed(message(&error));
                    }
                }
                view.sync_search(cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Asks the disk whether the files are still the ones on screen.
    pub(super) fn look_for_changes(&mut self, cx: &mut Context<Self>) {
        let sources: Vec<_> = self
            .documents
            .iter()
            // While it is being saved, it is Hex who changes it.
            .filter(|document| document.notice != Some(Notice::Changed) && document.busy.is_none())
            .filter_map(|document| Some((document.id, document.buffer()?.source().clone())))
            .collect();
        if sources.is_empty() {
            return;
        }
        let changed = cx.background_spawn(async move {
            sources
                .into_iter()
                .filter(|(_, source)| source.has_changed())
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let changed = changed.await;
            let _ = this.update(cx, |view, cx| {
                for (id, source) in changed {
                    let document = view.documents.iter_mut().find(|other| other.id == id);
                    // It may have been read again meanwhile.
                    if let Some(document) = document
                        && document
                            .buffer()
                            .is_some_and(|now| Arc::ptr_eq(now.source(), &source))
                    {
                        document.notice = Some(Notice::Changed);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// Reads the bytes that are missing on screen and around the cursor.
    pub(super) fn read_missing(&mut self, seen: std::ops::Range<u64>, cx: &mut Context<Self>) {
        let Some(document) = self.document_mut() else {
            return;
        };
        let Some(source) = document.snapshot() else {
            return;
        };
        let id = document.id;
        let covers = |reading: &Option<(std::ops::Range<u64>, Task<()>)>,
                      needed: &std::ops::Range<u64>| {
            reading
                .as_ref()
                .is_some_and(|(range, _)| range.start <= needed.start && needed.end <= range.end)
        };
        if let Some(range) = wanted(document.piece.range(), seen.clone(), source.len())
            && !covers(&document.reading, &seen)
        {
            let task = read_piece(id, source.clone(), range.clone(), cx, |document, piece| {
                document.piece = piece;
                document.reading = None;
            });
            document.reading = Some((range, task));
        }
        let near = document.near_range();
        if document.slice(near.clone()).is_none() && !covers(&document.reading_near, &near) {
            let task = read_piece(id, source, near.clone(), cx, |document, piece| {
                document.near = piece;
                document.reading_near = None;
            });
            document.reading_near = Some((near, task));
        }
    }

    /// What is under the tabs when there are no bytes: nothing open, an empty file, or why not.
    pub(super) fn render_no_bytes(&self, cx: &mut Context<Self>) -> AnyElement {
        let empty = match self.document() {
            None => EmptyState::new(t!("empty.title"))
                .icon(IconName::Binary)
                .description(t!("empty.detail"))
                .action(
                    PrimaryButton::new("empty-open", t!("empty.open"))
                        .icon(IconName::FolderOpen)
                        .on_click(cx.listener(|this, _, _, cx| this.ask_to_open(cx))),
                ),
            Some(document) => match &document.content {
                Content::Opening => return div().flex_1().into_any_element(),
                Content::Failed(why) => {
                    EmptyState::new(t!("error.title", name = name_of(&document.path)))
                        .icon(IconName::TriangleAlert)
                        .description(why.clone())
                        .action(
                            SecondaryButton::new("error-retry", t!("error.retry"))
                                .icon(IconName::RefreshCw)
                                .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
                        )
                }
                Content::Ready(_) => EmptyState::new(t!("empty.file"))
                    .icon(IconName::Binary)
                    .description(t!("empty.file_detail")),
            },
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .child(empty)
            .into_any_element()
    }

    pub(super) fn render_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let palette = cx.palette();
        let document = self.document()?;
        let mut second = None;
        let (icon, color, background, text, button) = match document.notice? {
            Notice::Ebcdic(share) => (
                IconName::Info,
                palette.accent_text,
                palette.accent_subtle,
                t!("notice.ebcdic", share = format::percent(share)),
                notice_button(
                    "notice-ebcdic",
                    t!(
                        "notice.read_as",
                        encoding = self.settings.ebcdic.full_name()
                    ),
                    palette.accent_text,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_encoding(this.settings.ebcdic, cx);
                })),
            ),
            // Its changes and the ones of the disk cannot be together.
            Notice::Changed if document.is_dirty() => {
                second = Some(
                    notice_button("notice-save-as", t!("action.save_as"), palette.fg)
                        .on_click(cx.listener(|this, _, window, cx| this.save_as(window, cx))),
                );
                (
                    IconName::TriangleAlert,
                    palette.warning,
                    palette.warning_subtle,
                    t!(
                        "notice.conflict",
                        name = name_of(&document.path),
                        changes = format::unsaved(document.counts())
                    ),
                    notice_button("notice-reload", t!("notice.lose_mine"), palette.fg)
                        .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
                )
            }
            Notice::Changed => (
                IconName::TriangleAlert,
                palette.warning,
                palette.warning_subtle,
                t!("notice.changed", name = name_of(&document.path)),
                notice_button("notice-reload", t!("action.reload"), palette.fg)
                    .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
            ),
        };
        Some(
            h_flex()
                .id("notice")
                .role(Role::Status)
                .flex_none()
                .min_h(px(NOTICE_HEIGHT))
                .gap(px(10.0))
                .pl(px(16.0))
                .pr(px(8.0))
                .py(px(4.0))
                .bg(background)
                .border_b_1()
                .border_color(palette.border)
                .child(Icon::new(icon).with_size(px(15.0)).text_color(color))
                .child(div().flex_1().min_w_0().child(text.into_owned()))
                .child(button)
                .children(second)
                .child(notice_close().on_click(cx.listener(|this, _, _, cx| {
                    if let Some(document) = this.document_mut() {
                        document.notice = None;
                        cx.notify();
                    }
                })))
                .into_any_element(),
        )
    }
}

fn read_piece(
    id: u64,
    source: Snapshot,
    range: std::ops::Range<u64>,
    cx: &mut Context<AppView>,
    then: fn(&mut Document, Piece),
) -> Task<()> {
    let read = cx.background_spawn(async move {
        let bytes = source.read(range.start, (range.end - range.start) as usize)?;
        io::Result::Ok(Piece {
            offset: range.start,
            bytes: bytes.into(),
        })
    });
    cx.spawn(async move |this, cx| {
        let piece = read.await;
        let _ = this.update(cx, |view, cx| {
            let Some(document) = view.documents.iter_mut().find(|other| other.id == id) else {
                return;
            };
            match piece {
                Ok(piece) => then(document, piece),
                Err(error) => {
                    log::warn!("a file cannot be read: {error}");
                    document.reading = None;
                    document.reading_near = None;
                    document.content = Content::Failed(reason(&error));
                }
            }
            cx.notify();
        });
    })
}

/// Reads the map in the background, after a while when more changes may come. The one before stays
/// until then.
pub(super) fn read_map(document: &mut Document, after: Duration, cx: &mut Context<AppView>) {
    let Some(source) = document.snapshot() else {
        return;
    };
    let id = document.id;
    let running = Running::default();
    let progress = running.0.clone();
    let timer = cx.background_executor().timer(after);
    let read = cx.background_spawn(async move {
        timer.await;
        sample(&source, &progress)
    });
    let task = cx.spawn(async move |this, cx| {
        let map = read.await;
        let _ = this.update(cx, |view, cx| {
            let Some(document) = view.documents.iter_mut().find(|other| other.id == id) else {
                return;
            };
            match map {
                Ok(Some(map)) => {
                    document.map = map;
                    document.bands = None;
                }
                Ok(None) => {}
                Err(error) => log::warn!("the map of a file cannot be read: {error}"),
            }
            cx.notify();
        });
    });
    document.map_task = Some((running, task));
}
