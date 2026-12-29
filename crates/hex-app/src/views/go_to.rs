//! The small dialogs that ask for a number: the offset to go to and the length of the records.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::{copy, offset};
use rust_i18n::t;
use telaio_app::number::format_integer;
use telaio_ui::components::{
    ModalPlacement, PrimaryButton, SecondaryButton, framed_dialog, modal_body, modal_footer,
    modal_header_with_icon, text_field,
};

use crate::state::locale::plural;
use crate::state::records;
use crate::state::settings::RECORD_LENGTH_RANGE;
use crate::theme::PaletteExt;
use crate::theme::metrics::MODAL_WIDTH_DEFAULT;

use super::find::shown_bytes;
use super::root::AppView;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Offset,
    RecordLength,
    /// How many bytes to insert at the cursor.
    Count,
}

/// The most bytes that are inserted at once.
const MAX_INSERTED: u64 = 1 << 40;

pub(super) struct Question {
    asked: Asked,
    input: Entity<InputState>,
    _typed: Subscription,
}

impl AppView {
    pub(super) fn ask_offset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(Asked::Offset, String::new(), window, cx);
    }

    pub(super) fn ask_record_length(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let length = self.document().map(|document| document.record_length);
        let length = length.map(|length| length.to_string()).unwrap_or_default();
        self.ask(Asked::RecordLength, length, window, cx);
    }

    pub(super) fn ask_count(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.target().is_some_and(|target| target.insert) {
            self.ask(Asked::Count, "16".into(), window, cx);
        }
    }

    fn ask(&mut self, asked: Asked, value: String, window: &mut Window, cx: &mut Context<Self>) {
        if !(self.has_bytes() || asked == Asked::Count) || window.has_active_dialog(cx) {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        // The line under the field says where it goes while it is written.
        let typed = cx.observe(&input, |_, _, cx| cx.notify());
        self.question = Some(Question {
            asked,
            input: input.clone(),
            _typed: typed,
        });
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, window, _| {
            let (content, enter) = (view.clone(), view.clone());
            let dialog = dialog.on_ok(move |_, window, cx| {
                enter.update(cx, |view, cx| view.answer(window, cx));
                false
            });
            framed_dialog(
                dialog,
                MODAL_WIDTH_DEFAULT,
                None,
                ModalPlacement::DEFAULT,
                window,
                move |_, cx| content.update(cx, |view, cx| view.render_question(cx)),
            )
        });
        window.defer(cx, move |window, cx| {
            input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
        });
    }

    /// The number written, when it is one.
    fn answered(&self, question: &Question, cx: &App) -> Option<u64> {
        let text = question.input.read(cx).value();
        let document = self.document()?;
        match question.asked {
            Asked::Offset => offset::parse(&text, document.selection.cursor, document.len()),
            Asked::RecordLength => {
                let length: u32 = text.trim().parse().ok()?;
                RECORD_LENGTH_RANGE
                    .contains(&(length as f32))
                    .then_some(length.into())
            }
            Asked::Count => {
                let count: u64 = text.trim().parse().ok()?;
                (1..=MAX_INSERTED).contains(&count).then_some(count)
            }
        }
    }

    fn answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = &self.question else {
            return;
        };
        let Some(number) = self.answered(question, cx) else {
            return;
        };
        let asked = question.asked;
        self.question = None;
        window.close_dialog(cx);
        self.focus.focus(window, cx);
        match asked {
            Asked::Offset => self.go(number, 1, cx),
            Asked::RecordLength => self.set_record_length(number, cx),
            Asked::Count => self.insert_filler(number, cx),
        }
    }

    fn insert_filler(&mut self, count: u64, cx: &mut Context<Self>) {
        let (Some(target), Some(document)) = (self.target(), self.document()) else {
            return;
        };
        let filler = self.settings.filler;
        if let Some(span) = filler.span(document.encoding, target.at(), count) {
            self.edit(target.insert(span), cx);
        }
    }

    pub(super) fn set_record_length(&mut self, length: u64, cx: &mut Context<Self>) {
        let Some(document) = self.document_mut() else {
            return;
        };
        document.record_length = length.max(1);
        document.across.set_left(0.0);
        let path = document.path.clone();
        self.lengths.set(&path, length as u32);
        let lengths = self.lengths.clone();
        cx.background_spawn(async move { records::save(&lengths) })
            .detach();
        cx.notify();
    }

    fn render_question(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let Some(question) = &self.question else {
            return div().into_any_element();
        };
        let number = self.answered(question, cx);
        let empty = question.input.read(cx).value().trim().is_empty();
        let (icon, title, help, button) = match question.asked {
            Asked::Offset => (
                IconName::CornerDownRight,
                t!("go_to.title"),
                t!("go_to.help"),
                t!("go_to.confirm"),
            ),
            Asked::RecordLength => (
                IconName::Rows3,
                t!("record_length.title"),
                t!("record_length.help"),
                t!("record_length.confirm"),
            ),
            Asked::Count => (
                IconName::BetweenVerticalStart,
                t!("action.insert_bytes"),
                t!("insert.help"),
                t!("insert.confirm"),
            ),
        };
        let place = match (question.asked, number, self.document()) {
            (_, None, _) if empty => None,
            (Asked::Offset, None, Some(document)) => Some((
                palette.danger,
                t!("go_to.invalid", last = format_integer(document.len() - 1)).into_owned(),
            )),
            (Asked::RecordLength, None, _) => Some((
                palette.danger,
                t!(
                    "record_length.invalid",
                    most = format_integer(*RECORD_LENGTH_RANGE.end() as u64)
                )
                .into_owned(),
            )),
            (Asked::Count, None, _) => Some((palette.danger, t!("insert.invalid").into_owned())),
            (Asked::Count, Some(_), Some(document)) => {
                let filler = self.settings.filler.bytes(document.encoding);
                let uppercase = self.settings.uppercase;
                let text = t!(
                    "insert.place",
                    bytes = shown_bytes(&filler, uppercase),
                    offset = copy::offset(document.selection.first(), uppercase)
                );
                Some((palette.fg_muted, text.into_owned()))
            }
            (Asked::Offset, Some(offset), Some(document)) => Some((
                palette.fg_muted,
                t!(
                    "go_to.place",
                    offset = format_integer(offset),
                    record = format_integer(offset / document.record_length + 1),
                    column = format_integer(offset % document.record_length + 1)
                )
                .into_owned(),
            )),
            (Asked::RecordLength, Some(length), Some(document)) => {
                let records = plural("size.records", document.len().div_ceil(length) as usize);
                let text = match document.len() % length {
                    0 => t!("record_length.exact", records = records),
                    rest => t!(
                        "record_length.rest",
                        records = records,
                        bytes = plural("size.bytes", rest as usize)
                    ),
                };
                Some((palette.fg_muted, text.into_owned()))
            }
            (_, _, None) => None,
        };
        v_flex()
            .child(modal_header_with_icon(icon, palette.fg_muted, title, cx))
            .child(
                modal_body()
                    .child(
                        div()
                            .font_family(cx.theme().mono_font_family.clone())
                            .child(text_field(&question.input, cx)),
                    )
                    .children(place.map(|(color, text)| div().text_color(color).child(text)))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(palette.fg_muted)
                            .child(help.into_owned()),
                    ),
            )
            .child(
                modal_footer(cx)
                    .child(
                        SecondaryButton::new("question-cancel", t!("action.cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        PrimaryButton::new("question-ok", button)
                            .disabled(number.is_none())
                            .on_click(cx.listener(|this, _, window, cx| this.answer(window, cx))),
                    ),
            )
            .into_any_element()
    }
}
