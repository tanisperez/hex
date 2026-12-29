//! The dialog that fills the selection with some bytes, a text or bytes without a pattern.

use std::hash::{BuildHasher as _, Hasher as _, RandomState};

use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::pattern::{self, PatternKind};
use hex_core::{Span, copy};
use rust_i18n::t;
use telaio_app::number::format_integer;
use telaio_ui::components::{
    ModalPlacement, PrimaryButton, SecondaryButton, SegmentedControl, SegmentedItem, framed_dialog,
    modal_body, modal_footer, modal_header_with_icon, text_field,
};

use crate::theme::PaletteExt;
use crate::theme::metrics::MODAL_WIDTH_DEFAULT;

use super::find::shown_bytes;
use super::root::AppView;

/// What the selection is filled with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FillKind {
    Hex,
    Text,
    Random,
}

pub(super) struct Fill {
    kind: FillKind,
    input: Entity<InputState>,
    _typed: Subscription,
}

impl AppView {
    pub(super) fn ask_fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let some = self.target().is_some()
            && self
                .document()
                .is_some_and(|document| !document.selected().is_empty());
        if !some || window.has_active_dialog(cx) {
            return;
        }
        let Some(encoding) = self.document().map(|document| document.encoding) else {
            return;
        };
        let filler = self.settings.filler.bytes(encoding);
        let value = shown_bytes(&filler, self.settings.uppercase);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let typed = cx.observe(&input, |_, _, cx| cx.notify());
        self.fill = Some(Fill {
            kind: FillKind::Hex,
            input: input.clone(),
            _typed: typed,
        });
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, window, _| {
            let (content, enter) = (view.clone(), view.clone());
            let dialog = dialog.on_ok(move |_, window, cx| {
                enter.update(cx, |view, cx| view.fill_selection(window, cx));
                false
            });
            framed_dialog(
                dialog,
                MODAL_WIDTH_DEFAULT,
                None,
                ModalPlacement::DEFAULT,
                window,
                move |_, cx| content.update(cx, |view, cx| view.render_fill(cx)),
            )
        });
        window.defer(cx, move |window, cx| {
            input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
        });
    }

    /// The bytes that are repeated, or why there are none.
    fn filling(&self, fill: &Fill, cx: &App) -> Result<Vec<u8>, String> {
        let Some(document) = self.document() else {
            return Ok(Vec::new());
        };
        let kind = match fill.kind {
            FillKind::Random => return Ok(Vec::new()),
            FillKind::Hex => PatternKind::Hex,
            FillKind::Text => PatternKind::Text,
        };
        let text = fill.input.read(cx).value();
        let order = document.order(self.settings.byte_order);
        pattern::parse(&text, kind, document.encoding, order).map_err(|error| self.explain(&error))
    }

    fn fill_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(fill), Some(target)) = (&self.fill, self.target()) else {
            return;
        };
        let Ok(bytes) = self.filling(fill, cx) else {
            return;
        };
        let random = fill.kind == FillKind::Random;
        let edit = target.fill(|len| match random {
            // The seed of a hash map: the standard library has no other source of chance.
            true => Span::random(RandomState::new().build_hasher().finish(), len),
            false => Span::repeated(&bytes, 0, len),
        });
        // Nothing written yet.
        let Some(edit) = edit else {
            return;
        };
        self.fill = None;
        window.close_dialog(cx);
        self.focus.focus(window, cx);
        self.edit(edit, cx);
    }

    fn render_fill(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let (Some(fill), Some(document)) = (&self.fill, self.document()) else {
            return div().into_any_element();
        };
        let bytes = self.filling(fill, cx);
        let random = fill.kind == FillKind::Random;
        let ready = random || bytes.as_ref().is_ok_and(|bytes| !bytes.is_empty());
        let selected = document.selected();
        let count = format_integer(selected.end - selected.start);
        let offset = |value| copy::offset(value, self.settings.uppercase);
        let (from, to) = (
            offset(selected.start),
            offset(selected.end.saturating_sub(1)),
        );
        let (color, text) = match &bytes {
            Err(why) => (palette.danger, why.clone()),
            Ok(_) if random => (
                palette.fg_muted,
                t!("fill.random", count = count, from = from, to = to).into_owned(),
            ),
            Ok(bytes) if bytes.is_empty() => (palette.fg_muted, t!("fill.empty").into_owned()),
            Ok(bytes) => (
                palette.fg_muted,
                t!(
                    "fill.repeats",
                    bytes = shown_bytes(bytes, self.settings.uppercase),
                    count = count,
                    from = from,
                    to = to
                )
                .into_owned(),
            ),
        };
        let weak = cx.weak_entity();
        let kinds = [
            (FillKind::Hex, t!("find.hex")),
            (FillKind::Text, t!("find.text")),
            (FillKind::Random, t!("fill.kind.random")),
        ]
        .into_iter()
        .fold(
            SegmentedControl::new("fill-kind"),
            |control, (kind, label)| {
                let weak = weak.clone();
                control.item(
                    SegmentedItem::new(label.into_owned())
                        .selected(kind == fill.kind)
                        .on_click(move |window, cx| {
                            let _ = weak.update(cx, |view, cx| {
                                if let Some(fill) = &mut view.fill {
                                    fill.kind = kind;
                                    fill.input.update(cx, |input, cx| input.focus(window, cx));
                                    cx.notify();
                                }
                            });
                        }),
                )
            },
        );
        v_flex()
            .child(modal_header_with_icon(
                IconName::PaintBucket,
                palette.fg_muted,
                t!("action.fill"),
                cx,
            ))
            .child(
                modal_body()
                    .child(h_flex().gap(px(10.0)).child(kinds).when(!random, |row| {
                        row.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(cx.theme().mono_font_family.clone())
                                .child(text_field(&fill.input, cx)),
                        )
                    }))
                    .child(div().text_color(color).child(text))
                    .when(!random, |body| {
                        body.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(palette.fg_muted)
                                .child(t!("fill.help").into_owned()),
                        )
                    }),
            )
            .child(
                modal_footer(cx)
                    .child(
                        SecondaryButton::new("fill-cancel", t!("action.cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        PrimaryButton::new("fill-ok", t!("fill.confirm"))
                            .disabled(!ready)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.fill_selection(window, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }
}
