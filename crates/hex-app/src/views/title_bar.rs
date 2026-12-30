//! The title bar: the app, opening a file, the two views in the middle and the tools.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{
    SegmentedControl, SegmentedItem, no_drag, title_button, vertical_divider,
};

use crate::actions::*;
use crate::theme::PaletteExt;
use crate::theme::metrics::{LOGO_SIZE, RADIUS_MD, TITLE_BAR_HEIGHT, TITLE_BUTTON_SIZE};

use super::keys::with_hint;
use super::logo::logo;
use super::root::AppView;

/// As telaio's icon buttons beside it.
const DISABLED: f32 = 0.45;

impl AppView {
    pub(super) fn render_title_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = cx.palette();
        let bytes = self.has_bytes();
        let open = Button::new("title-open")
            .ghost()
            .h(px(TITLE_BUTTON_SIZE))
            .px_2()
            .rounded(px(RADIUS_MD - 2.0))
            .text_color(palette.fg)
            .icon(
                Icon::new(IconName::FolderOpen)
                    .small()
                    .text_color(palette.fg_muted),
            )
            .child(t!("action.open").into_owned())
            .tooltip(with_hint(t!("action.open_file"), &OpenFile, cx))
            .on_click(cx.listener(|this, _, _, cx| this.ask_to_open(cx)));
        let target = self.target().is_some();
        let edits = self.document().and_then(|document| document.buffer());
        let edits = edits.map(|buffer| &buffer.edits);
        let dirty = self
            .document()
            .is_some_and(|document| document.is_dirty() && document.busy.is_none());
        let save = Button::new("title-save")
            .ghost()
            .h(px(TITLE_BUTTON_SIZE))
            .px_2()
            .rounded(px(RADIUS_MD - 2.0))
            .text_color(palette.fg)
            .icon(
                Icon::new(IconName::Save)
                    .small()
                    .text_color(palette.fg_muted),
            )
            .child(t!("action.save").into_owned())
            .tooltip(with_hint(t!("action.save"), &Save, cx))
            .disabled(!dirty)
            // Its own color would stay as it is.
            .when(!dirty, |button| button.opacity(DISABLED))
            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)));
        let undo = title_button("title-undo", IconName::Undo2)
            .tooltip(with_hint(t!("action.undo"), &Undo, cx))
            .disabled(!target || !edits.is_some_and(|edits| edits.can_undo()))
            .on_click(cx.listener(|this, _, _, cx| this.step_back(true, cx)));
        let redo = title_button("title-redo", IconName::Redo2)
            .tooltip(with_hint(t!("action.redo"), &Redo, cx))
            .disabled(!target || !edits.is_some_and(|edits| edits.can_redo()))
            .on_click(cx.listener(|this, _, _, cx| this.step_back(false, cx)));
        let editable = edits.is_some();
        let bar = telaio_app::window::title_bar(window, cx)
            // Without this, the button of Linux closes the window and nothing asks before.
            .on_close_window(cx.listener(|view, _, window, cx| {
                if view.should_close(window, cx) {
                    window.remove_window();
                }
            }))
            .h(px(TITLE_BAR_HEIGHT))
            .child(
                h_flex()
                    .size_full()
                    .items_center()
                    .gap(px(4.0))
                    .child(logo(LOGO_SIZE))
                    .child(
                        div()
                            .ml(px(4.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(hex_cli::IDENTITY.name),
                    )
                    .child(vertical_divider(16.0, &palette).ml(px(8.0)).mr(px(4.0)))
                    .child(no_drag(open))
                    .when(editable, |bar| {
                        bar.child(no_drag(save))
                            .child(no_drag(undo))
                            .child(no_drag(redo))
                    })
                    .child(div().flex_1())
                    .children(self.render_update_button(cx).map(no_drag))
                    .child(no_drag(
                        title_button("title-find", IconName::Search)
                            .tooltip(with_hint(t!("action.find"), &Find, cx))
                            .selected(self.find.open && bytes)
                            .disabled(!bytes)
                            .on_click(cx.listener(|this, _, window, cx| match this.find.open {
                                true => this.close_find(window, cx),
                                false => this.open_find(window, cx),
                            })),
                    ))
                    .child(no_drag(
                        title_button("title-go-to", IconName::CornerDownRight)
                            .tooltip(with_hint(t!("action.go_to"), &GoToOffset, cx))
                            .disabled(!bytes)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.ask_offset(window, cx)),
                            ),
                    ))
                    .child(no_drag(
                        title_button("title-information", IconName::Info)
                            .tooltip(with_hint(t!("action.information"), &ShowInformation, cx))
                            .disabled(!bytes)
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.open_information(window, cx)
                                }),
                            ),
                    ))
                    .child(no_drag(
                        title_button("title-inspector", Self::inspector_icon())
                            .tooltip(with_hint(t!("action.inspector"), &ShowInspector, cx))
                            .selected(self.settings.show_inspector && bytes)
                            .disabled(!bytes)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_inspector(cx))),
                    ))
                    .child(no_drag(
                        title_button("title-settings", IconName::Settings)
                            .tooltip(with_hint(t!("settings.title"), &OpenSettings, cx))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_settings(window, cx)),
                            ),
                    ))
                    .child(div().w(px(2.0))),
            );
        if !bytes {
            return bar.into_any_element();
        }
        // Centered on the whole window: the bar lays its controls out beside the window buttons,
        // so centering inside it would be off by half their width.
        div()
            .relative()
            .w_full()
            .flex_none()
            .child(bar)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(no_drag(self.render_views(cx))),
            )
            .into_any_element()
    }

    /// The two ways to see the bytes.
    fn render_views(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let records = self.document().is_some_and(|document| document.records);
        let weak = cx.weak_entity();
        [(false, t!("mode.hex")), (true, t!("mode.records"))]
            .into_iter()
            .fold(
                SegmentedControl::new("views"),
                |control, (choice, label)| {
                    let weak = weak.clone();
                    control.item(
                        SegmentedItem::new(label.into_owned())
                            .selected(choice == records)
                            .on_click(move |_, cx| {
                                let _ = weak.update(cx, |view, cx| view.show_records(choice, cx));
                            }),
                    )
                },
            )
    }
}
