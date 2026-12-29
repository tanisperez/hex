//! The status bar: where the cursor is and what is selected, how the bytes are shown, and the size.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::{copy, number};
use rust_i18n::t;
use telaio_app::number::format_integer;
use telaio_app::window::WindowCorners as _;
use telaio_ui::components::{MenuEntries, MenuItem};

use crate::state::format;
use crate::state::locale::plural;
use crate::state::settings::{Choice as _, Columns};
use crate::theme::metrics::{
    RADIUS_SM, STATUS_BAR_HEIGHT, STATUS_CONTROL_HEIGHT, STATUS_DETAILS_MIN_WINDOW,
};
use crate::theme::{Palette, PaletteExt};

use super::root::AppView;
use super::widgets::divider;

/// The lengths of the records of a mainframe that are usual: cards, prints and blocks.
const RECORD_LENGTHS: [u64; 9] = [80, 100, 120, 121, 132, 133, 256, 512, 1024];

impl AppView {
    pub(super) fn render_status_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = cx.palette();
        let wide = f32::from(window.viewport_size().width) >= STATUS_DETAILS_MIN_WINDOW;
        let bar = h_flex()
            .flex_none()
            .h(px(STATUS_BAR_HEIGHT))
            .items_center()
            .gap(px(2.0))
            .pl(px(14.0))
            .pr(px(6.0))
            .bg(palette.chrome)
            .window_bottom_corners(window, cx)
            .border_t_1()
            .border_color(palette.border)
            .text_size(px(11.5))
            .whitespace_nowrap()
            .text_color(palette.fg_muted);
        let Some(document) = self.document() else {
            return bar.into_any_element();
        };
        if !document.has_bytes() {
            return bar
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(document.path.display().to_string()),
                )
                .into_any_element();
        }
        let size = match document.records {
            true => {
                let count = document.len().div_ceil(document.record_length);
                plural("size.records", count as usize)
            }
            false => plural("size.bytes", document.len() as usize),
        };
        bar.child(
            h_flex()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .gap(px(14.0))
                .children(self.place_details(wide, cx)),
        )
        .child(match document.records {
            true => self.render_record_length(cx).into_any_element(),
            false => self.render_columns(cx).into_any_element(),
        })
        .child(self.render_encoding_status(cx))
        .child(divider(14.0, &palette).mx(px(4.0)))
        .child(div().px(px(7.0)).child(size))
        .when(wide, |bar| {
            bar.child(divider(14.0, &palette).mx(px(4.0))).child(
                h_flex()
                    .px(px(7.0))
                    .gap(px(5.0))
                    .child(Icon::new(IconName::Eye).with_size(px(13.0)))
                    .child(t!("status.read_only").into_owned()),
            )
        })
        .into_any_element()
    }

    fn place_details(&self, wide: bool, cx: &App) -> Vec<AnyElement> {
        let Some(document) = self.document() else {
            return Vec::new();
        };
        let selection = document.selection;
        let cursor = selection.cursor;
        let text = |text: String| div().flex_none().child(text).into_any_element();
        let offset = h_flex()
            .flex_none()
            .gap(px(4.0))
            .child(t!("status.offset").into_owned())
            .child(
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(copy::offset(cursor, self.settings.uppercase)),
            )
            .into_any_element();
        let mut details = match document.records {
            true => vec![
                text(
                    t!(
                        "status.record",
                        record = format_integer(cursor / document.record_length + 1),
                        column = format_integer(cursor % document.record_length + 1)
                    )
                    .into_owned(),
                ),
                offset,
            ],
            false => {
                let decimal = t!("status.decimal", offset = format_integer(cursor)).into_owned();
                let mut details = vec![offset];
                details.extend(wide.then(|| text(decimal)));
                details
            }
        };
        if !selection.is_single() {
            let count = format_integer(selection.count());
            // In the records the inspector may be closed, and the number is what one looks for.
            let value = document
                .records
                .then(|| number::packed(document.number_bytes()))
                .flatten();
            details.push(text(
                match value {
                    Some(value) => t!(
                        "status.selected_number",
                        count = count,
                        value = format::integer(value)
                    ),
                    None => t!("status.selected", count = count),
                }
                .into_owned(),
            ));
        }
        details
    }

    fn render_columns(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        let current = self.settings.columns;
        let shown = self
            .geometry()
            .map_or(16, |(geometry, _)| geometry.per_row());
        status_button("status-columns", &cx.palette())
            .child(t!("status.per_row", count = shown).into_owned())
            .dropdown_caret(true)
            .tooltip(t!("settings.columns"))
            .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, window, cx| {
                Columns::ALL
                    .iter()
                    .fold(MenuEntries::new(), |entries, (choice, _)| {
                        let (weak, choice) = (weak.clone(), *choice);
                        let label = match choice.count() {
                            Some(count) => count.to_string(),
                            None => t!("settings.automatic").into_owned(),
                        };
                        entries.item(
                            MenuItem::handler(label, move |_, cx| {
                                let _ = weak.update(cx, |view, cx| {
                                    view.settings.columns = choice;
                                    view.save_settings(cx);
                                    cx.notify();
                                });
                            })
                            .checked(choice == current),
                        )
                    })
                    .render(menu, window, cx)
            })
    }

    fn render_record_length(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        let current = self.document().map_or(0, |document| document.record_length);
        status_button("status-record-length", &cx.palette())
            .child(plural("status.per_record", current as usize))
            .dropdown_caret(true)
            .tooltip(t!("record_length.title"))
            .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, window, cx| {
                let asks = weak.clone();
                RECORD_LENGTHS
                    .into_iter()
                    .fold(MenuEntries::new(), |entries, length| {
                        let weak = weak.clone();
                        entries.item(
                            MenuItem::handler(format_integer(length), move |_, cx| {
                                let _ = weak.update(cx, |view, cx| {
                                    view.set_record_length(length, cx);
                                });
                            })
                            .checked(length == current),
                        )
                    })
                    .separator()
                    .item(
                        MenuItem::handler(t!("record_length.choose"), move |window, cx| {
                            let _ = asks.update(cx, |view, cx| view.ask_record_length(window, cx));
                        })
                        .checked(!RECORD_LENGTHS.contains(&current)),
                    )
                    .render(menu, window, cx)
            })
    }
}

fn status_button(id: &'static str, palette: &Palette) -> Button {
    Button::new(id)
        .ghost()
        .h(px(STATUS_CONTROL_HEIGHT))
        .px(px(7.0))
        .rounded(px(RADIUS_SM))
        .text_size(px(11.5))
        .text_color(palette.fg_muted)
}
