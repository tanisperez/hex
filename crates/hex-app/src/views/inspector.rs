//! The inspector: what the bytes from the cursor are worth. A click on a value writes another one,
//! or copies it when the keys change nothing.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::{
    ByteOrder, Change, Field, Section, Span, Value, WriteError, can_write, value, write,
};
use rust_i18n::t;
use telaio_ui::components::{HoverInput, MenuEntries, MenuItem, ScrollbarOverlay};

use crate::actions::VALUE_FIELD;
use crate::state::format;
use crate::state::typing::Edit;
use crate::theme::PaletteExt;
use crate::theme::metrics::{
    HEADER_BUTTON_HEIGHT, HEADER_HEIGHT, PANEL_LABEL_WIDTH, PANEL_PADDING, PANEL_ROW_HEIGHT,
    PANEL_SECTION_HEIGHT, PANEL_WIDTH, RADIUS_SM,
};

use super::find::shown_bytes;
use super::root::AppView;

/// The height of the field of a value.
const VALUE_FIELD_HEIGHT: f32 = 26.0;

/// A value that is being written.
pub(super) struct ValueEdit {
    field: Field,
    input: Entity<InputState>,
    _events: Subscription,
}

fn title(section: Section) -> SharedString {
    match section {
        Section::Byte => t!("inspector.byte"),
        Section::Integers => t!("inspector.integers"),
        Section::Floats => t!("inspector.floats"),
        Section::Mainframe => t!("inspector.mainframe"),
        Section::Date => t!("inspector.date"),
    }
    .into_owned()
    .into()
}

fn label(field: Field) -> SharedString {
    match field {
        Field::Binary => t!("inspector.binary"),
        Field::Character => t!("inspector.character"),
        Field::Int8 => "Int8".into(),
        Field::UInt8 => "UInt8".into(),
        Field::Int16 => "Int16".into(),
        Field::UInt16 => "UInt16".into(),
        Field::Int32 => "Int32".into(),
        Field::UInt32 => "UInt32".into(),
        Field::Int64 => "Int64".into(),
        Field::UInt64 => "UInt64".into(),
        Field::Float32 => "Float32".into(),
        Field::Float64 => "Float64".into(),
        Field::FloatIbm => t!("inspector.float_ibm"),
        Field::Packed => "COMP-3".into(),
        Field::Zoned => t!("inspector.zoned"),
        Field::Unix32 => t!("inspector.unix32"),
    }
    .into_owned()
    .into()
}

pub(super) fn order_name(order: ByteOrder) -> &'static str {
    match order {
        ByteOrder::Little => "Little endian",
        ByteOrder::Big => "Big endian",
    }
}

impl AppView {
    pub(super) fn toggle_order(&mut self, cx: &mut Context<Self>) {
        let setting = self.settings.byte_order;
        if let Some(document) = self.document() {
            self.set_order(document.order(setting).other(), cx);
        }
    }

    fn set_order(&mut self, order: ByteOrder, cx: &mut Context<Self>) {
        if let Some(document) = self.document_mut() {
            document.order = Some(order);
            // A number is searched in this order.
            self.sync_search(cx);
            cx.notify();
        }
    }

    pub(super) fn render_inspector(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let Some(document) = self.document() else {
            return div().into_any_element();
        };
        let order = document.order(self.settings.byte_order);
        let mut rows = v_flex().pb(px(PANEL_PADDING));
        for section in Section::ALL {
            rows = rows.child(
                h_flex()
                    .h(px(PANEL_SECTION_HEIGHT))
                    .pt(px(8.0))
                    .px(px(PANEL_PADDING))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.fg_muted)
                    .child(title(section)),
            );
            for field in section.fields() {
                let found = document.at_cursor().map(|(text, cursor)| {
                    value(*field, text, cursor, document.number_bytes(), order)
                });
                rows = rows.child(match &self.value_edit {
                    Some(edit) if edit.field == *field => {
                        self.render_value_field(edit, cx).into_any_element()
                    }
                    _ => self.render_value(*field, found, cx).into_any_element(),
                });
            }
        }
        panel(&palette)
            .id("inspector")
            .child(
                panel_header(&palette)
                    .pr(px(8.0))
                    .child(panel_title(t!("inspector.title").into_owned()))
                    .child(self.render_order(order, cx)),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("inspector-values")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.panel_scroll)
                            .child(rows),
                    )
                    .child(ScrollbarOverlay::new(&self.panel_scroll)),
            )
            .into_any_element()
    }

    /// Opens the field of a value, with what it is worth now.
    fn edit_value(
        &mut self,
        field: Field,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
        let events = cx.subscribe_in(&input, window, |view, _, event, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => view.write_value(window, cx),
            // Another window in front is not leaving the field: it is still there on the way back.
            InputEvent::Blur if window.is_window_active() => {
                view.value_edit = None;
                cx.notify();
            }
            _ => {}
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.value_edit = Some(ValueEdit {
            field,
            input,
            _events: events,
        });
        cx.notify();
    }

    /// Where the bytes of the value that is written go, and which ones they are.
    fn value_bytes(&self, edit: &ValueEdit, cx: &App) -> Result<(u64, Vec<u8>), WriteError> {
        let document = self.document().ok_or(WriteError::NotValue)?;
        let (text, cursor) = document.at_cursor().ok_or(WriteError::NotValue)?;
        let written = edit.input.read(cx).value();
        let order = document.order(self.settings.byte_order);
        let selected = document.number_bytes();
        let (back, bytes) = write(edit.field, &written, text, cursor, selected, order)?;
        let at = match edit.field {
            Field::Packed | Field::Zoned => document.selected().start,
            _ => document.selection.cursor - back as u64,
        };
        match at + bytes.len() as u64 <= document.len() {
            true => Ok((at, bytes)),
            false => Err(WriteError::TooLarge),
        }
    }

    fn write_value(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(edit), Some(target)) = (&self.value_edit, self.target()) else {
            return;
        };
        let Ok((at, bytes)) = self.value_bytes(edit, cx) else {
            return;
        };
        self.value_edit = None;
        self.focus.focus(window, cx);
        let change = Change::new(at, bytes.len() as u64, Span::new(&bytes));
        self.edit(
            Edit {
                change,
                selection: target.selection,
            },
            cx,
        );
    }

    fn render_value_field(
        &self,
        edit: &ValueEdit,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let bytes = self.value_bytes(edit, cx);
        let (color, help) = match &bytes {
            Ok((_, bytes)) => {
                let bytes = shown_bytes(bytes, self.settings.uppercase);
                let help = t!("inspector.writes", bytes = bytes);
                (palette.fg_muted, help.into_owned())
            }
            Err(WriteError::NotValue) => (palette.danger, t!("inspector.not_value").into_owned()),
            Err(WriteError::TooLarge) => (palette.danger, t!("inspector.too_large").into_owned()),
            Err(WriteError::NotInEncoding(char)) => {
                let error = hex_core::PatternError::NotInEncoding(*char);
                (palette.danger, self.explain(&error))
            }
        };
        v_flex()
            .key_context(VALUE_FIELD)
            .my(px(4.0))
            .mx(px(PANEL_PADDING))
            .gap(px(6.0))
            .child(
                h_flex()
                    .child(
                        div()
                            .flex_none()
                            .w(px(PANEL_LABEL_WIDTH))
                            .text_size(px(12.0))
                            .text_color(palette.fg_muted)
                            .child(label(edit.field)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(cx.theme().mono_font_family.clone())
                            .child(
                                HoverInput::new(
                                    "inspector-field",
                                    &edit.input,
                                    Input::new(&edit.input).h(px(VALUE_FIELD_HEIGHT)),
                                )
                                .invalid(bytes.is_err()),
                            ),
                    ),
            )
            .child(
                div()
                    .pl(px(PANEL_LABEL_WIDTH))
                    .text_size(px(12.0))
                    .text_color(color)
                    .child(help),
            )
    }

    fn render_order(&self, order: ByteOrder, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let weak = cx.weak_entity();
        Button::new("inspector-order")
            .ghost()
            .h(px(HEADER_BUTTON_HEIGHT))
            .px(px(8.0))
            .rounded(px(RADIUS_SM))
            .text_color(palette.accent_text)
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(order_name(order)),
            )
            .dropdown_caret(true)
            .tooltip(super::keys::with_hint(
                t!("action.byte_order"),
                &crate::actions::ToggleByteOrder,
                cx,
            ))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
                [ByteOrder::Little, ByteOrder::Big]
                    .into_iter()
                    .fold(MenuEntries::new(), |entries, choice| {
                        let weak = weak.clone();
                        entries.item(
                            MenuItem::handler(order_name(choice), move |_, cx| {
                                let _ = weak.update(cx, |view, cx| view.set_order(choice, cx));
                            })
                            .checked(choice == order),
                        )
                    })
                    .render(menu, window, cx)
            })
    }

    fn render_value(
        &self,
        field: Field,
        found: Option<Value>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let mono = cx.theme().mono_font_family.clone();
        let subtle = palette.fg_subtle;
        let text = found.as_ref().and_then(format::value);
        let copied = found.as_ref().and_then(format::plain);
        let shown = match (&found, &text) {
            // The bytes are still being read.
            (None, _) => String::new(),
            (Some(Value::Control), _) => t!("inspector.control").into_owned(),
            (Some(Value::OutOfTable), _) => t!("inspector.out_of_table").into_owned(),
            (_, Some(text)) => text.clone(),
            (_, None) => t!("inspector.invalid").into_owned(),
        };
        // Which character it is, or which table says it.
        let detail = match (&found, self.document()) {
            (Some(Value::Character(char)), Some(document)) => {
                Some(match document.encoding.is_unicode() {
                    true => format!("U+{:04X}", u32::from(*char)),
                    false => document.encoding.name().to_string(),
                })
            }
            _ => None,
        };
        let (hover, pressed) = (palette.hover, palette.pressed);
        let copies = copied.is_some();
        // What the bytes are not yet can be written when they are the ones selected.
        let edits = self.target().is_some()
            && can_write(field)
            && match &found {
                None => false,
                Some(Value::Invalid) => matches!(field, Field::Packed | Field::Zoned),
                Some(_) => true,
            };
        let now = copied.clone().unwrap_or_default();
        h_flex()
            .id(("inspector-value", field as usize))
            .h(px(PANEL_ROW_HEIGHT))
            .mx(px(6.0))
            .px(px(8.0))
            .rounded(px(RADIUS_SM))
            .when(edits, |row| {
                row.cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .active(move |style| style.bg(pressed))
                    .tooltip(|window, cx| {
                        tooltip::Tooltip::new(t!("inspector.edit").into_owned()).build(window, cx)
                    })
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.edit_value(field, now.clone(), window, cx)
                    }))
            })
            .when_some(copied.filter(|_| !edits), |row, text| {
                row.cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .active(move |style| style.bg(pressed))
                    .tooltip(|window, cx| {
                        tooltip::Tooltip::new(t!("inspector.copy").into_owned()).build(window, cx)
                    })
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.put_in_clipboard(text.clone(), window, cx)
                    }))
            })
            .child(
                div()
                    .flex_none()
                    .w(px(PANEL_LABEL_WIDTH))
                    .text_size(px(12.0))
                    .text_color(palette.fg_muted)
                    .child(label(field)),
            )
            .child(
                h_flex()
                    .min_w_0()
                    .gap(px(8.0))
                    .font_family(mono)
                    .text_size(px(12.5))
                    .whitespace_nowrap()
                    .when(!copies, |value| value.text_color(subtle))
                    .child(div().min_w_0().truncate().child(shown))
                    .children(
                        detail.map(|detail| div().flex_none().text_color(subtle).child(detail)),
                    ),
            )
    }

    /// The icon of the button that shows the inspector.
    pub(super) fn inspector_icon() -> IconName {
        IconName::PanelRight
    }
}

/// A panel at the right of the bytes.
pub(super) fn panel(palette: &crate::theme::Palette) -> Div {
    v_flex()
        .flex_none()
        .w(px(PANEL_WIDTH))
        .min_h_0()
        .bg(palette.surface)
        .border_l_1()
        .border_color(palette.border)
}

pub(super) fn panel_header(palette: &crate::theme::Palette) -> Div {
    h_flex()
        .flex_none()
        .h(px(HEADER_HEIGHT))
        .pl(px(PANEL_PADDING))
        .border_b_1()
        .border_color(palette.border)
}

pub(super) fn panel_title(title: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .font_weight(FontWeight::SEMIBOLD)
        .child(title.into())
}
