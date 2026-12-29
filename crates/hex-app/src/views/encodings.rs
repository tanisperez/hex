//! Choosing how the bytes are read as text.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::{Encoding, Group, Text};
use rust_i18n::t;
use telaio_ui::components::{
    MenuGroup, MenuRow, SearchableMenu, SearchableMenuEvent, SearchableMenuState,
};

use crate::theme::PaletteExt;
use crate::theme::metrics::{HEADER_BUTTON_HEIGHT, RADIUS_SM, STATUS_CONTROL_HEIGHT};

use super::keys::with_hint;
use super::root::AppView;

/// How many bytes each encoding shows in the menu.
const SAMPLE: u64 = 12;

/// Where an encoding is used, in the language of the app. `None` when the name says it all.
pub(super) fn place(encoding: Encoding) -> Option<String> {
    let place = match encoding {
        Encoding::Ascii | Encoding::Utf8 | Encoding::Utf16Be => return None,
        Encoding::Utf16Le => t!("encoding.windows_java"),
        Encoding::Windows1252 | Encoding::Dos850 => t!("encoding.western_europe"),
        Encoding::Iso8859_1 => "Latin 1".into(),
        Encoding::Ibm1145 => t!("encoding.spain_euro"),
        Encoding::Ibm037 | Encoding::Dos437 => t!("encoding.united_states"),
        Encoding::Ibm500 => t!("encoding.international"),
        Encoding::Ibm1047 => "z/OS Unix".into(),
        Encoding::Ibm273 => t!("encoding.germany"),
        Encoding::Ibm280 => t!("encoding.italy"),
        Encoding::Ibm297 => t!("encoding.france"),
        Encoding::Ibm285 => t!("encoding.united_kingdom"),
        Encoding::Iso8859_15 => t!("encoding.latin9_euro"),
        Encoding::Windows1250 => t!("encoding.central_europe"),
        Encoding::Windows1251 => t!("encoding.cyrillic"),
        Encoding::MacRoman => t!("encoding.old_mac"),
    };
    Some(place.into_owned())
}

/// `1145, Spain, with €`.
pub(super) fn long_name(encoding: Encoding) -> String {
    match place(encoding) {
        Some(place) => format!("{}, {place}", encoding.name()),
        None => encoding.name().to_string(),
    }
}

impl AppView {
    pub(super) fn new_encoding_menus(
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Entity<SearchableMenuState>; 2] {
        [(); 2].map(|()| {
            let menu = cx.new(|cx| {
                SearchableMenuState::new(window, cx)
                    .ui_font(true)
                    .compact_rows(true)
                    .placeholder(t!("encoding.search"))
                    .empty_message(t!("encoding.none"))
            });
            cx.subscribe_in(&menu, window, |view, _, event, window, cx| match event {
                SearchableMenuEvent::Activate(id) => {
                    if let Some(encoding) = Encoding::parse(id) {
                        view.set_encoding(encoding, cx);
                    }
                    view.focus.focus(window, cx);
                }
                SearchableMenuEvent::Dismiss => view.focus.focus(window, cx),
                _ => {}
            })
            .detach();
            menu
        })
    }

    /// Gives the menus their rows, with the bytes from the cursor read in each encoding. It does
    /// nothing while they are the same.
    pub(super) fn fill_encoding_menus(&mut self, cx: &mut Context<Self>) {
        if !self
            .encoding_menus
            .iter()
            .any(|menu| menu.read(cx).is_open())
        {
            return;
        }
        let Some(document) = self.document() else {
            return;
        };
        let current = document.encoding;
        let first = document.selection.first();
        let range = first..(first + SAMPLE).min(document.len());
        let bytes = document.slice(range).unwrap_or_default().to_vec();
        let samples: Vec<String> = Encoding::ALL
            .into_iter()
            .map(|encoding| {
                let text = Text {
                    encoding,
                    bytes: &bytes,
                    offset: first,
                };
                let sample = text.flowing(0..bytes.len());
                format!("{}{sample}", if encoding == current { "*" } else { "" })
            })
            .collect();
        if samples == self.encoding_samples {
            return;
        }
        let palette = cx.palette();
        let groups: Vec<MenuGroup> = Group::ALL
            .into_iter()
            .map(|group| {
                let label = match group {
                    Group::Common => t!("encoding.common"),
                    Group::Ebcdic => "EBCDIC".into(),
                    Group::Other => t!("encoding.others"),
                };
                let rows = Encoding::ALL
                    .into_iter()
                    .zip(&samples)
                    .filter(|(encoding, _)| encoding.group() == group)
                    .map(|(encoding, sample)| {
                        let title = match place(encoding) {
                            Some(place) => format!("{}  {place}", encoding.name()),
                            None => encoding.name().to_string(),
                        };
                        let search = format!("{} {title}", encoding.full_name());
                        let on = encoding == current;
                        MenuRow::new(encoding.key(), title, IconName::Check)
                            .icon_color(match on {
                                true => palette.accent_text,
                                false => transparent_black(),
                            })
                            .meta(sample.trim_start_matches('*').to_string())
                            .search_text(search)
                    });
                MenuGroup::new(label.into_owned(), rows)
            })
            .collect();
        for menu in &self.encoding_menus {
            menu.update(cx, |menu, cx| menu.set_groups(groups.clone(), cx));
        }
        self.encoding_samples = samples;
    }

    pub(super) fn set_encoding(&mut self, encoding: Encoding, cx: &mut Context<Self>) {
        if let Some(document) = self.document_mut() {
            document.set_encoding(encoding);
            // The same text has other bytes now.
            self.sync_search(cx);
            cx.notify();
        }
    }

    pub(super) fn toggle_ebcdic(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.document() else {
            return;
        };
        let encoding = match document.encoding.is_ebcdic() {
            true => self.settings.encoding,
            false => self.settings.ebcdic,
        };
        self.set_encoding(encoding, cx);
    }

    /// Opens the menu that is on screen: the one over the text, or the one of the status bar.
    pub(super) fn choose_encoding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.document().filter(|document| document.has_bytes()) else {
            return;
        };
        let menu = self.encoding_menus[usize::from(document.records)].clone();
        menu.update(cx, |menu, cx| menu.open(window, cx));
        cx.notify();
    }

    fn encoding_name(&self) -> String {
        self.document()
            .map(|document| document.encoding.full_name())
            .unwrap_or_default()
    }

    /// The button over the text of the bytes.
    pub(super) fn render_encoding_header(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let trigger = Button::new("encoding-header")
            .ghost()
            .h(px(HEADER_BUTTON_HEIGHT))
            .px(px(8.0))
            .rounded(px(RADIUS_SM))
            .text_color(cx.palette().accent_text)
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.encoding_name()),
            )
            .dropdown_caret(true)
            .tooltip(with_hint(
                t!("action.encoding"),
                &crate::actions::ChooseEncoding,
                cx,
            ));
        SearchableMenu::new("encoding-header-menu", &self.encoding_menus[0])
            .anchor(Anchor::TopLeft)
            .trigger(trigger)
    }

    pub(super) fn render_encoding_status(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let trigger = Button::new("encoding-status")
            .ghost()
            .h(px(STATUS_CONTROL_HEIGHT))
            .px(px(7.0))
            .rounded(px(RADIUS_SM))
            .text_color(cx.palette().fg_muted)
            .child(div().text_size(px(11.5)).child(self.encoding_name()))
            .dropdown_caret(true)
            .tooltip(with_hint(
                t!("action.encoding"),
                &crate::actions::ChooseEncoding,
                cx,
            ));
        SearchableMenu::new("encoding-status-menu", &self.encoding_menus[1])
            .anchor(Anchor::BottomRight)
            .trigger(trigger)
    }
}
