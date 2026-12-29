//! The status bar: where the cursor is and what is selected, how the bytes are shown, and the size.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::{copy, number};
use rust_i18n::t;
use telaio_app::number::format_integer;
use telaio_app::window::WindowCorners as _;
use telaio_ui::components::{MenuEntries, MenuItem, rich_menu_width, vertical_divider};

use crate::state::format;
use crate::state::locale::plural;
use crate::state::settings::{Choice as _, Columns};
use crate::state::typing::Mode;
use crate::theme::metrics::{
    CHANGES_SQUARE, MODE_MENU_WIDTH, RADIUS_SM, STATUS_BAR_HEIGHT, STATUS_CONTROL_HEIGHT,
    STATUS_DETAILS_MIN_WINDOW,
};
use crate::theme::{Palette, PaletteExt};

use super::document::{Busy, Work};
use super::keys::with_hint;
use super::root::AppView;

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
        if !document.shows_bytes() {
            return bar
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(document.path.display().to_string()),
                )
                // An empty file has only a mode.
                .when(document.buffer().is_some(), |bar| {
                    bar.child(self.render_mode(cx))
                })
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
        .child(vertical_divider(14.0, &palette).mx(px(4.0)))
        .child(div().px(px(7.0)).child(size))
        .child(vertical_divider(14.0, &palette).mx(px(4.0)))
        .child(self.render_mode(cx))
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
        let changes = format::changes(document.counts());
        if document.is_dirty() && !changes.is_empty() {
            let palette = cx.palette();
            details.push(
                h_flex()
                    .flex_none()
                    .gap(px(6.0))
                    .text_color(palette.fg)
                    .child(
                        div()
                            .size(px(CHANGES_SQUARE))
                            .rounded(px(2.0))
                            .bg(palette.success),
                    )
                    .child(changes)
                    .into_any_element(),
            );
        }
        if let Some(Busy { work, running, .. }) = &document.busy {
            let share = running.0.done() as f64 / document.len().max(1) as f64;
            let share = format::percent(share.min(1.0));
            details.push(text(
                match work {
                    Work::Saving => t!("status.saving", share = share),
                    Work::Replacing => t!("status.replacing", share = share),
                }
                .into_owned(),
            ));
        }
        details
    }

    /// What the keys do, and the menu to change it.
    fn render_mode(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        let current = self
            .document()
            .map_or(Mode::default(), |document| document.mode);
        status_button("status-mode", &cx.palette())
            .icon(Icon::new(mode_icon(current)).with_size(px(13.0)))
            .child(mode_name(current))
            .dropdown_caret(true)
            .tooltip(with_hint(
                t!("mode.title"),
                &crate::actions::ToggleInsert,
                cx,
            ))
            .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
                Mode::ALL
                    .iter()
                    .fold(rich_menu_width(menu, MODE_MENU_WIDTH), |menu, (mode, _)| {
                        let weak = weak.clone();
                        menu.item(
                            mode_item(*mode, *mode == current).on_click(move |_, _, cx| {
                                let _ = weak.update(cx, |view, cx| view.set_mode(*mode, cx));
                            }),
                        )
                    })
            })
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

fn mode_icon(mode: Mode) -> IconName {
    match mode {
        Mode::Overwrite => IconName::Pencil,
        Mode::Insert => IconName::BetweenVerticalStart,
        Mode::ReadOnly => IconName::Eye,
    }
}

pub(super) fn mode_name(mode: Mode) -> String {
    match mode {
        Mode::Overwrite => t!("mode.overwrite"),
        Mode::Insert => t!("mode.insert"),
        Mode::ReadOnly => t!("mode.read_only"),
    }
    .into_owned()
}

/// A mode with what it does. telaio's `menu_described_item` has no mark for the one of now.
fn mode_item(mode: Mode, on: bool) -> PopupMenuItem {
    PopupMenuItem::element(move |_, cx| {
        let palette = cx.palette();
        let detail = match mode {
            Mode::Overwrite => t!("mode.overwrite_detail"),
            Mode::Insert => t!("mode.insert_detail"),
            Mode::ReadOnly => t!("mode.read_only_detail"),
        };
        h_flex()
            .flex_none()
            // Its own padding makes up for the one it takes from the item.
            .mx(px(-6.0))
            .w(px(MODE_MENU_WIDTH - 8.0))
            .items_start()
            .gap(px(9.0))
            .py(px(6.0))
            .px(px(6.0))
            .rounded(px(RADIUS_SM))
            .when(on, |row| row.bg(palette.accent_subtle))
            .child(
                div().mt(px(1.0)).flex_none().child(
                    Icon::new(mode_icon(mode))
                        .with_size(px(15.0))
                        .text_color(match on {
                            true => palette.accent_text,
                            false => palette.fg_muted,
                        }),
                ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .when(on, |name| name.text_color(palette.accent_text))
                            .child(mode_name(mode)),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(palette.fg_muted)
                            // A menu does not wrap its text.
                            .whitespace_normal()
                            .child(detail.into_owned()),
                    ),
            )
    })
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
