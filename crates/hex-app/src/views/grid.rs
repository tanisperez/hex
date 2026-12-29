//! The bytes of the file, with the bar over them and the map at their right.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::MenuArea;
use telaio_ui::components::scrollbar::across_overlay;

use crate::actions::*;
use crate::theme::metrics::HEADER_HEIGHT;
use crate::theme::{BytePalette, PaletteExt};

use super::document::Document;
use super::paint::{Geometry, Painter};
use super::root::AppView;

/// How far the button of the encoding goes out of the text under it, so its letters line up.
const ENCODING_OUT: f32 = 8.0;

impl AppView {
    /// Everything between the bars of the window.
    pub(super) fn render_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.document().is_some_and(Document::shows_bytes) {
            let viewer = div()
                .id("viewer")
                .key_context(VIEWER)
                .track_focus(&self.focus)
                .flex_1()
                .min_h_0()
                .flex()
                .child(self.render_no_bytes(cx));
            // An empty file can go back to what it was, and start to insert.
            return self.edit_actions(viewer, cx).into_any_element();
        }
        let panel = match (self.find.open, self.settings.show_inspector) {
            (true, _) if self.shows_results() => Some(self.render_results(cx)),
            (_, true) => Some(self.render_inspector(cx)),
            _ => None,
        };
        h_flex()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .child(self.render_grid(window, cx))
            .child(self.render_map(cx))
            .children(panel)
            .into_any_element()
    }

    fn render_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((geometry, layout)) = self.geometry() else {
            return div().into_any_element();
        };
        let palette = cx.palette();
        let area = self.area.get();
        if let Some(document) = self.document_mut() {
            document.follow_rows(&layout);
            let (left, width) = match geometry {
                Geometry::Hex(hex) => (0.0, hex.width()),
                Geometry::Records(records) => (records.bytes_left(), records.bytes_width()),
            };
            let place = Bounds::from_corners(
                point(area.left() + px(left), area.top()),
                area.bottom_right(),
            );
            document.across.fit(place, width);
        }
        let Some(document) = self.document() else {
            return div().into_any_element();
        };
        let seen = layout.range(document.top);
        let left = document.across.left();
        let across = document.across.clone();
        let records = document.records;
        let painter = Rc::new(Painter {
            geometry,
            layout,
            top: document.top,
            left,
            piece: document.piece.clone(),
            encoding: document.encoding,
            selection: document.selection,
            side: document.side,
            hits: self.hits_in(&seen),
            insert: document.is_inserting(),
            half: document.half,
            changed: match document.buffer() {
                Some(buffer) if self.settings.mark_changes => buffer.edits.changed(seen.clone()),
                _ => Vec::new(),
            },
            colors: palette.bytes(self.settings.color_theme),
            palette: (*palette).clone(),
            font: font(cx.theme().mono_font_family.clone()),
            font_size: self.settings.hex_font_size,
            uppercase: self.settings.uppercase,
            offsets: self.settings.offsets,
            colored: self.settings.color_bytes,
        });
        self.read_missing(seen, cx);

        let header = {
            let painter = painter.clone();
            let label = match records {
                true => t!("grid.record"),
                false => t!("grid.offset"),
            };
            let (label_x, encoding_x) = match geometry {
                Geometry::Hex(hex) => (hex.offset_x() - left, Some(hex.text_x(0) - left)),
                Geometry::Records(records) => (records.number_x(), None),
            };
            div()
                .relative()
                .flex_none()
                .h(px(HEADER_HEIGHT))
                .overflow_hidden()
                .border_b_1()
                .border_color(palette.border)
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, (), window, cx| painter.paint_header(bounds, window, cx),
                    )
                    .absolute()
                    .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(label_x))
                        .h_full()
                        .flex()
                        .items_center()
                        .text_size(px(12.0))
                        .text_color(palette.fg_muted)
                        .child(label.into_owned()),
                )
                .children(encoding_x.map(|x| {
                    h_flex()
                        .absolute()
                        .left(px(x - ENCODING_OUT))
                        .h_full()
                        .child(self.render_encoding_header(cx))
                }))
        };

        let (keys, view) = (self.focus.clone(), cx.entity());
        let weak = cx.weak_entity();
        let bytes = MenuArea::new("bytes-menu", move |menu, window, cx| match weak.upgrade() {
            Some(view) => {
                let (entries, focus) = {
                    let view = view.read(cx);
                    (view.byte_menu(), view.focus.clone())
                };
                entries.render(menu.action_context(focus), window, cx)
            }
            None => menu,
        })
        .size_full()
        .child(
            div()
                .id("bytes")
                .relative()
                .size_full()
                .overflow_hidden()
                .cursor_text()
                .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                .on_mouse_down(MouseButton::Right, cx.listener(Self::press))
                .on_scroll(cx.listener(|this, event, _, cx| this.turn_wheel(event, cx)))
                .child(follow_place(&self.area, cx))
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, (), window, cx| {
                            let input = ElementInputHandler::new(bounds, view.clone());
                            window.handle_input(&keys, input, cx);
                            painter.paint(bounds, window, cx)
                        },
                    )
                    .absolute()
                    .size_full(),
                ),
        );

        v_flex()
            .id("viewer")
            .key_context(VIEWER)
            .track_focus(&self.focus)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .on_action(
                cx.listener(|this, action: &Move, _, cx| this.step(action.step, action.extend, cx)),
            )
            .on_action(cx.listener(|this, _: &SwitchSide, _, cx| this.switch_side(cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .map(|viewer| self.copy_actions(viewer, window, cx))
            .map(|viewer| self.edit_actions(viewer, cx))
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(bytes)
                    .when(across.overflows(), |rows| {
                        rows.child(across_overlay(&across, "across", &palette))
                    }),
            )
            .into_any_element()
    }
}

/// Keeps in `place` where its parent is drawn, and draws again when it is somewhere else: what goes
/// inside depends on it.
pub(super) fn follow_place(
    place: &Rc<Cell<Bounds<Pixels>>>,
    cx: &Context<AppView>,
) -> impl IntoElement + use<> {
    let (place, weak) = (place.clone(), cx.weak_entity());
    canvas(
        move |bounds, _, cx| {
            if place.replace(bounds) != bounds {
                cx.defer(move |cx| {
                    let _ = weak.update(cx, |_, cx| cx.notify());
                });
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}
