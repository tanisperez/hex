//! `AppView`: the state of the window and its frame. The other modules of `views` add its parts.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_app::update::Updater;
use telaio_app::window::WindowCorners as _;
use telaio_ui::components::SearchableMenuState;

use crate::actions::*;
use crate::state::launch::name_of;
use crate::state::records::{self, Records};
use crate::state::settings::Settings;
use crate::state::typing::Mode;
use crate::theme::PaletteExt;

use super::document::Document;
use super::fill::Fill;
use super::find::FindBar;
use super::go_to::Question;
use super::information::Information;
use super::inspector::ValueEdit;
use super::settings::{Category, SettingsPage};

/// What the pointer has taken.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Drag {
    /// The end of the selection.
    Select,
    /// The part of the map that is on screen, and how far from its top it was taken.
    Map(f32),
}

/// The window.
pub struct AppView {
    pub settings: Settings,
    pub(super) home: Option<PathBuf>,
    pub(super) focus: FocusHandle,

    pub(super) documents: Vec<Document>,
    pub(super) active: usize,
    pub(super) next_id: u64,
    /// The record length of each file.
    pub(super) lengths: Records,

    /// The place of the bytes and of the map, as they were drawn last.
    pub(super) area: Rc<Cell<Bounds<Pixels>>>,
    pub(super) map_area: Rc<Cell<Bounds<Pixels>>>,
    /// The width of a character of the bytes.
    pub(super) char_width: f32,
    pub(super) drag: Option<Drag>,
    pub(super) pointer: Point<Pixels>,
    /// Scrolls while the pointer selects out of the bytes.
    pub(super) auto_scroll: Option<Task<()>>,
    /// What the wheel has turned with Ctrl since the last change of size.
    pub(super) wheel: f32,
    /// Saves the size once the wheel stops.
    pub(super) size_saving: Option<Task<()>>,

    pub(super) find: FindBar,
    pub(super) question: Option<Question>,
    pub(super) fill: Option<Fill>,
    /// The value of the inspector that is being written.
    pub(super) value_edit: Option<ValueEdit>,
    /// The last text that was copied as bytes ([`super::editing::text_mark`]).
    pub(super) copied: Option<u64>,
    /// What a dead key or an input method has not finished.
    pub(super) composing: String,
    pub(super) information: Option<Information>,
    /// The menus of encodings: the one over the text and the one of the status bar.
    pub(super) encoding_menus: [Entity<SearchableMenuState>; 2],
    /// What the menus show, to fill them only when it changes.
    pub(super) encoding_samples: Vec<String>,
    pub(super) panel_scroll: ScrollHandle,
    pub(super) settings_page: SettingsPage,
    pub(super) updater: Entity<Updater>,
    title: String,
    _activation: Subscription,
    _focus_lost: Subscription,
}

impl AppView {
    /// `hook` is the part of the app to start in, for development.
    pub fn new(
        settings: Settings,
        paths: Vec<PathBuf>,
        hook: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // Another application may have changed the files.
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.look_for_changes(cx);
            }
        });
        // A dialog that a menu opened gives the focus back to the menu, which is gone: without this,
        // no key works until something is clicked.
        let focus_lost = cx.on_focus_lost(window, |this, window, cx| {
            if !window.has_active_dialog(cx) {
                this.focus.focus(window, cx);
            }
        });
        let mut view = Self {
            home: dirs::home_dir(),
            focus,
            documents: Vec::new(),
            active: 0,
            next_id: 0,
            lengths: records::load(),
            area: Rc::default(),
            map_area: Rc::default(),
            char_width: 0.0,
            drag: None,
            pointer: Point::default(),
            auto_scroll: None,
            wheel: 0.0,
            size_saving: None,
            find: FindBar::new(window, cx),
            question: None,
            fill: None,
            value_edit: None,
            copied: None,
            composing: String::new(),
            information: None,
            encoding_menus: Self::new_encoding_menus(window, cx),
            encoding_samples: Vec::new(),
            panel_scroll: ScrollHandle::new(),
            settings_page: SettingsPage::default(),
            updater: Self::new_updater(settings.check_updates, cx),
            title: String::new(),
            _activation: activation,
            _focus_lost: focus_lost,
            settings,
        };
        view.open_paths(paths, cx);
        if let Some(hook) = hook {
            // The window needs its root first.
            cx.on_next_frame(window, move |view, window, cx| {
                view.start_in(&hook, window, cx)
            });
        }
        view
    }

    /// Opens a part of the app at startup, asked by `HEX_OPEN`.
    fn start_in(&mut self, part: &str, window: &mut Window, cx: &mut Context<Self>) {
        match part {
            "records" => self.show_records(true, cx),
            "find" => self.open_find(window, cx),
            "replace" => self.open_replace(window, cx),
            "insert" => self.set_mode(Mode::Insert, cx),
            "fill" => self.ask_fill(window, cx),
            "go-to" => self.ask_offset(window, cx),
            "information" => self.open_information(window, cx),
            "encodings" => self.choose_encoding(window, cx),
            part => match Category::parse(part) {
                Some(category) => {
                    self.settings_page.category = category;
                    self.open_settings(window, cx);
                }
                None => log::warn!("HEX_OPEN={part} is not a part of the app"),
            },
        }
    }

    /// The file on screen.
    pub(super) fn document(&self) -> Option<&Document> {
        self.documents.get(self.active)
    }

    pub(super) fn document_mut(&mut self) -> Option<&mut Document> {
        self.documents.get_mut(self.active)
    }

    /// Whether there are bytes on screen.
    pub(super) fn has_bytes(&self) -> bool {
        self.document().is_some_and(Document::has_bytes)
    }

    /// Writes the settings in the background.
    pub(super) fn save_settings(&self, cx: &mut Context<Self>) {
        let settings = self.settings.clone();
        cx.background_spawn(async move { crate::state::settings::save_settings(&settings) })
            .detach();
    }

    pub(super) fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        self.settings.show_inspector = !self.settings.show_inspector;
        self.save_settings(cx);
        cx.notify();
    }

    /// Escape: it leaves the value of the inspector as it was, it closes the search, and then it leaves only the cursor selected.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.value_edit.take().is_some() {
            self.focus.focus(window, cx);
            cx.notify();
        } else if self.find.open {
            self.close_find(window, cx);
        } else {
            self.unselect(cx);
        }
    }

    fn update_title(&mut self, window: &mut Window) {
        let app = hex_cli::IDENTITY.name;
        let title = match self.document() {
            Some(document) => format!("{} - {app}", name_of(&document.path)),
            None => app.to_string(),
        };
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
    }

    /// Follows the pointer everywhere while it has something taken.
    fn render_drag(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        self.drag?;
        let (moved, dropped) = (cx.weak_entity(), cx.weak_entity());
        Some(
            canvas(
                |_, _, _| {},
                move |_, (), window, _| {
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let _ = moved.update(cx, |view, cx| match event.pressed_button {
                            Some(MouseButton::Left) => view.drag_to(event.position, cx),
                            // The button was let go outside the window.
                            _ => view.drop_drag(cx),
                        });
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            let _ = dropped.update(cx, |view, cx| view.drop_drag(cx));
                        }
                    });
                },
            )
            .absolute()
            .size_0(),
        )
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        log::trace!("render AppView");
        self.update_title(window);
        self.measure(window, cx);
        self.fill_encoding_menus(cx);
        let palette = cx.palette();
        v_flex()
            .id("app")
            .key_context("App")
            .relative()
            .size_full()
            .bg(palette.bg)
            .window_corners(window, cx)
            .text_color(palette.fg)
            .on_action(cx.listener(|this, _: &OpenFile, _, cx| this.ask_to_open(cx)))
            .on_action(
                cx.listener(|this, _: &CloseTab, window, cx| {
                    this.close_tab(this.active, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &NextTab, _, cx| this.go_to_tab(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousTab, _, cx| this.go_to_tab(-1, cx)))
            .on_action(cx.listener(|this, _: &Reload, window, cx| this.ask_reload(window, cx)))
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
            .on_action(cx.listener(|this, _: &SaveAs, window, cx| this.save_as(window, cx)))
            .on_action(cx.listener(|this, _: &Replace, window, cx| this.open_replace(window, cx)))
            .on_action(
                cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &OpenShortcuts, window, cx| this.open_shortcuts(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowInformation, window, cx| {
                this.open_information(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowInspector, _, cx| this.toggle_inspector(cx)))
            .on_action(cx.listener(|this, _: &ToggleRecords, _, cx| {
                let records = this.document().is_some_and(|document| document.records);
                this.show_records(!records, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleEbcdic, _, cx| this.toggle_ebcdic(cx)))
            .on_action(
                cx.listener(|this, _: &ChooseEncoding, window, cx| {
                    this.choose_encoding(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ToggleByteOrder, _, cx| this.toggle_order(cx)))
            .on_action(cx.listener(|this, _: &GoToOffset, window, cx| this.ask_offset(window, cx)))
            .on_action(cx.listener(|this, _: &Find, window, cx| this.open_find(window, cx)))
            .on_action(cx.listener(|this, _: &FindNext, window, cx| this.next_hit(1, window, cx)))
            .on_action(
                cx.listener(|this, _: &FindPrevious, window, cx| this.next_hit(-1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.dismiss(window, cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.change_size(1.0, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.change_size(-1.0, cx)))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| this.reset_size(cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.open_paths(paths.paths().to_vec(), cx)
            }))
            .child(self.render_title_bar(window, cx))
            .when(!self.documents.is_empty(), |app| {
                app.child(self.render_tabs(cx))
            })
            .children(self.render_notice(cx))
            .when(self.find.open && self.has_bytes(), |app| {
                app.child(self.render_find_bar(window, cx))
                    .when(self.find.replacing, |app| {
                        app.child(self.render_replace_bar(cx))
                    })
            })
            .child(self.render_content(window, cx))
            .when(!self.documents.is_empty(), |app| {
                app.child(self.render_status_bar(window, cx))
            })
            .children(self.render_drag(cx))
    }
}
