//! What is done with the bytes selected: copying them, saving them in a file and looking for them.

use std::io;
use std::path::Path;

use gpui_kit::component::notification::Notification;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::copy::{self, CopyFormat};
use hex_file::{ExportError, export};
use rust_i18n::t;

use crate::actions::*;
use crate::state::launch::name_of;

use super::editing::text_mark;
use super::opening::reason;
use super::root::AppView;

/// The largest selection that is copied, and the largest that is searched.
pub(super) const MAX_COPY: u64 = 16 << 20;
pub(super) const MAX_NEEDLE: u64 = 1024;

/// The notification that something is copied.
struct Copied;

impl AppView {
    /// The actions that only work with bytes on screen.
    pub(super) fn copy_actions(
        &self,
        viewer: Stateful<Div>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        viewer
            .on_action(cx.listener(|this, _: &CopyHex, window, cx| {
                this.copy_as(CopyFormat::Hex, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CopyText, window, cx| {
                this.copy_as(CopyFormat::Text, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CopyBase64, window, cx| {
                this.copy_as(CopyFormat::Base64, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CopyC, window, cx| {
                this.copy_as(CopyFormat::CArray, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CopyRust, window, cx| {
                this.copy_as(CopyFormat::RustArray, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CopyOffset, window, cx| {
                if let Some(document) = this.document() {
                    let offset = copy::offset(document.selection.first(), this.settings.uppercase);
                    this.put_in_clipboard(offset, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FindSelection, window, cx| {
                this.with_selection(MAX_NEEDLE, window, cx, |view, bytes, window, cx| {
                    view.find_bytes(&bytes, window, cx)
                })
            }))
            .on_action(
                cx.listener(|this, _: &SaveSelection, window, cx| this.save_selection(window, cx)),
            )
    }

    /// Copies a text and says so.
    pub(super) fn put_in_clipboard(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        // Several copies in a row show one notification, not a pile over the inspector.
        let done = Notification::info(t!("copy.done").into_owned()).id::<Copied>();
        window.push_notification(done, cx);
    }

    pub(super) fn copy_hex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.copy_as(CopyFormat::Hex, window, cx);
    }

    fn copy_as(&mut self, format: CopyFormat, window: &mut Window, cx: &mut Context<Self>) {
        let Some(encoding) = self.document().map(|document| document.encoding) else {
            return;
        };
        let uppercase = self.settings.uppercase;
        self.with_selection(MAX_COPY, window, cx, move |_, bytes, window, cx| {
            // Some megabytes take a moment to write as text.
            let text =
                cx.background_spawn(async move { copy::copy(&bytes, format, encoding, uppercase) });
            cx.spawn_in(window, async move |this, cx| {
                let text = text.await;
                let _ = this.update_in(cx, |view, window, cx| {
                    // Pasted anywhere, these digits are bytes.
                    view.copied = (format == CopyFormat::Hex).then(|| text_mark(&text));
                    view.put_in_clipboard(text, window, cx)
                });
            })
            .detach();
        });
    }

    /// Reads the bytes selected and goes on with them.
    fn with_selection(
        &mut self,
        most: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Vec<u8>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(document) = self.document().filter(|document| document.has_bytes()) else {
            return;
        };
        let Some(source) = document.snapshot() else {
            return;
        };
        let selected = document.selected();
        let count = selected.end - selected.start;
        if count == 0 {
            return;
        }
        if count > most {
            let text = t!("copy.too_large").into_owned();
            window.push_notification(Notification::warning(text), cx);
            return;
        }
        let read = cx.background_spawn(async move { source.read(selected.start, count as usize) });
        cx.spawn_in(window, async move |this, cx| {
            let bytes: io::Result<Vec<u8>> = read.await;
            let _ = this.update_in(cx, |view, window, cx| match bytes {
                Ok(bytes) => then(view, bytes, window, cx),
                Err(error) => complain(&reason(&error), window, cx),
            });
        })
        .detach();
    }

    fn save_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.document().filter(|document| document.has_bytes()) else {
            return;
        };
        let Some(source) = document.snapshot() else {
            return;
        };
        let selection = document.selected();
        if selection.is_empty() {
            return;
        }
        let directory = document
            .path
            .parent()
            .unwrap_or(Path::new(""))
            .to_path_buf();
        let name = format!(
            "{}-{}.bin",
            name_of(&document.path),
            copy::offset(selection.start, self.settings.uppercase)
        );
        let asked = cx.prompt_for_new_path(&directory, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(target))) = asked.await else {
                return;
            };
            let name = name_of(&target);
            let saved = cx
                .background_spawn(async move {
                    export(
                        &source,
                        selection.start,
                        selection.end - selection.start,
                        &target,
                    )
                })
                .await;
            let _ = this.update_in(cx, |_, window, cx| match saved {
                Ok(()) => {
                    let text = t!("save.done", name = name).into_owned();
                    window.push_notification(Notification::success(text), cx);
                }
                Err(ExportError::SameFile) => complain(&t!("save.same_file"), window, cx),
                Err(ExportError::Io(error)) => {
                    log::warn!("a selection cannot be saved: {error}");
                    complain(&reason(&error), window, cx)
                }
            });
        })
        .detach();
    }
}

fn complain(text: &str, window: &mut Window, cx: &mut App) {
    window.push_notification(Notification::error(text.to_string()), cx);
}
