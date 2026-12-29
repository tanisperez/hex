//! Small pieces that several views share.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::IconButton;

use crate::theme::Palette;
use crate::theme::metrics::{HEADER_BUTTON_HEIGHT, RADIUS_SM, TITLE_BUTTON, TITLE_BUTTON_ICON};

/// A thin line between groups of controls.
pub(super) fn divider(height: f32, palette: &Palette) -> Div {
    div()
        .flex_none()
        .w(px(1.0))
        .h(px(height))
        .bg(palette.border)
}

pub(super) fn title_button(id: &'static str, icon: IconName) -> IconButton {
    IconButton::new(id, icon)
        .box_size(TITLE_BUTTON)
        .icon_size(TITLE_BUTTON_ICON)
}

/// What can be done about what a notice says.
pub(super) fn notice_button(
    id: &'static str,
    label: impl Into<SharedString>,
    color: Hsla,
) -> Button {
    Button::new(id)
        .ghost()
        .h(px(HEADER_BUTTON_HEIGHT))
        .px(px(8.0))
        .rounded(px(RADIUS_SM))
        .text_color(color)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(label.into()))
}

/// The button that takes away what is said about a file.
pub(super) fn notice_close() -> IconButton {
    IconButton::new("notice-close", IconName::X).tooltip(t!("action.close"))
}

/// Wraps a control so the mouse reaches it: the whole title bar is a window drag area, and on
/// Windows the system would take the clicks.
pub(super) fn no_drag(control: impl IntoElement) -> Div {
    div().flex_none().occlude().child(control)
}
