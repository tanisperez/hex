//! The Settings modal (`Ctrl+,`). Every control applies its change at once and saves it.

use gpui_kit::assets::IconName;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use hex_core::Encoding;
use rust_i18n::t;
use telaio_ui::components::{
    GhostButton, LabeledRow, NumberStepper, SearchableSelect, SecondaryButton, SectionHeading,
    SegmentedControl, SegmentedItem, SelectHandle, SelectOption, SettingsCategory, SettingsLayout,
    ThemeCard, ThemePicker, on_pick, pick, select_state, set_options, settings_dialog, switch_halo,
};
use telaio_ui::fonts::font_options;

use crate::state::launch;
use crate::state::locale::{self, LanguageChoice};
use crate::state::settings::{
    self, Choice, Filler, HEX_FONT_SIZE_RANGE, OffsetStyle, OpenAs, OrderChoice,
    RECORD_LENGTH_RANGE, Settings, ThemeChoice, UI_FONT_SIZE_RANGE, UI_FONT_SIZE_STEP,
};
use crate::theme::{self, BytePalette, PaletteExt};

use super::encodings::long_name;
use super::logo::logo;
use super::root::AppView;
use super::status_bar::mode_name;

const ABOUT_ICON: f32 = 48.0;
const SELECT_WIDTH: f32 = 210.0;
const BUNDLED_FONT: &str = "Geist";

/// The parts of the modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Category {
    #[default]
    Appearance,
    View,
    Text,
    Editing,
    Shortcuts,
    About,
}

impl Category {
    const ALL: [Category; 6] = [
        Category::Appearance,
        Category::View,
        Category::Text,
        Category::Editing,
        Category::Shortcuts,
        Category::About,
    ];

    fn icon(self) -> IconName {
        match self {
            Category::Appearance => IconName::Palette,
            Category::View => IconName::Binary,
            Category::Text => IconName::Type,
            Category::Editing => IconName::Pencil,
            Category::Shortcuts => IconName::Keyboard,
            Category::About => IconName::Info,
        }
    }

    fn label(self) -> SharedString {
        let label = match self {
            Category::Appearance => t!("settings.category.appearance"),
            Category::View => t!("settings.category.view"),
            Category::Text => t!("settings.category.text"),
            Category::Editing => t!("settings.category.editing"),
            Category::Shortcuts => t!("settings.category.shortcuts"),
            Category::About => t!("settings.category.about"),
        };
        label.into_owned().into()
    }

    /// The part a debug hook asks for: `settings-about`.
    pub(super) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "settings" | "settings-appearance" => Category::Appearance,
            "settings-view" => Category::View,
            "settings-text" => Category::Text,
            "settings-editing" => Category::Editing,
            "settings-shortcuts" => Category::Shortcuts,
            "settings-about" => Category::About,
            _ => return None,
        })
    }
}

/// What the modal needs while it is open.
#[derive(Default)]
pub(super) struct SettingsPage {
    pub category: Category,
    scroll: ScrollHandle,
    selects: Option<Selects>,
}

struct Selects {
    language: SelectHandle,
    font: SelectHandle,
    ebcdic: SelectHandle,
    encoding: SelectHandle,
    installed: Vec<String>,
    _picked: [Subscription; 4],
}

impl AppView {
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        self.settings_page.scroll.set_offset(Point::default());
        self.settings_page.selects = Some(self.new_selects(window, cx));
        let weak = cx.weak_entity();
        window.open_dialog(cx, move |dialog, window, _| {
            let weak = weak.clone();
            settings_dialog(dialog, window, move |_, cx| {
                weak.upgrade().map_or_else(
                    || div().into_any_element(),
                    |view| view.update(cx, |view, cx| view.render_settings(cx)),
                )
            })
        });
    }

    fn new_selects(&self, window: &mut Window, cx: &mut Context<Self>) -> Selects {
        let installed = cx.text_system().all_font_names();
        let key = language_key(self.settings.language);
        let language = select_state(languages(), Some(key), false, window, cx);
        let font = select_state(
            fonts(&installed, &self.settings.ui_font),
            Some(&self.settings.ui_font),
            true,
            window,
            cx,
        );
        let language_picked = on_pick(&language, window, cx, |view, key, window, cx| {
            if let Some(choice) = LanguageChoice::parse(key) {
                locale::apply(locale::resolve(choice));
                view.change(window, cx, |settings| settings.language = choice);
                view.relabel_selects(window, cx);
            }
        });
        let font_picked = on_pick(&font, window, cx, |view, name, window, cx| {
            let name = name.to_string();
            view.change(window, cx, |settings| settings.ui_font = name);
        });
        let ebcdic = select_state(
            encodings(true),
            Some(self.settings.ebcdic.key()),
            false,
            window,
            cx,
        );
        let encoding = select_state(
            encodings(false),
            Some(self.settings.encoding.key()),
            false,
            window,
            cx,
        );
        let ebcdic_picked = on_pick(&ebcdic, window, cx, |view, key, window, cx| {
            if let Some(page) = Encoding::parse(key) {
                view.change(window, cx, |settings| settings.ebcdic = page);
            }
        });
        let encoding_picked = on_pick(&encoding, window, cx, |view, key, window, cx| {
            if let Some(encoding) = Encoding::parse(key) {
                view.change(window, cx, |settings| settings.encoding = encoding);
            }
        });
        Selects {
            language,
            font,
            ebcdic,
            encoding,
            installed,
            _picked: [language_picked, font_picked, ebcdic_picked, encoding_picked],
        }
    }

    /// The lists in the language of now, with the values of now.
    fn relabel_selects(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(selects) = &self.settings_page.selects {
            let font = &self.settings.ui_font;
            set_options(&selects.language, languages(), false, window, cx);
            let key = language_key(self.settings.language);
            pick(&selects.language, key, window, cx);
            let options = fonts(&selects.installed, font);
            set_options(&selects.font, options, true, window, cx);
            pick(&selects.font, font, window, cx);
            set_options(&selects.ebcdic, encodings(true), false, window, cx);
            pick(&selects.ebcdic, self.settings.ebcdic.key(), window, cx);
            set_options(&selects.encoding, encodings(false), false, window, cx);
            pick(&selects.encoding, self.settings.encoding.key(), window, cx);
        }
    }

    /// Changes the settings, applies them to everything that reads them and saves them.
    fn change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Settings),
    ) {
        change(&mut self.settings);
        theme::apply_settings(cx, &self.settings);
        telaio_ui::ThemeChoice::from(self.settings.theme).apply(Some(window), cx);
        let check = self.settings.check_updates;
        self.updater
            .update(cx, |updater, cx| updater.set_check_setting(check, cx));
        // A number is searched in the byte order of the settings.
        self.sync_search(cx);
        self.save_settings(cx);
        cx.refresh_windows();
        cx.notify();
    }

    fn reset_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |settings| {
            // What the modal does not show is not reset by it.
            *settings = Settings {
                log_level: settings.log_level,
                show_inspector: settings.show_inspector,
                ..Settings::default()
            }
        });
        locale::apply(locale::resolve(self.settings.language));
        self.relabel_selects(window, cx);
    }

    fn render_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let category = self.settings_page.category;
        let sections = match category {
            Category::Appearance => self.appearance_sections(cx),
            Category::View => self.view_sections(cx),
            Category::Text => self.text_sections(cx),
            Category::Editing => self.editing_sections(cx),
            Category::Shortcuts => self.shortcut_sections(cx),
            Category::About => self.about_sections(cx),
        };
        let selected = Category::ALL
            .iter()
            .position(|other| *other == category)
            .unwrap_or(0);
        let weak = cx.weak_entity();
        let path = settings::settings_path();
        let shown = path
            .as_deref()
            .map(|path| launch::short(path, self.home.as_deref()))
            .unwrap_or_default();
        let mono = cx.theme().mono_font_family.clone();
        SettingsLayout::new("settings")
            .title(t!("settings.title"))
            .categories(
                Category::ALL
                    .map(|category| SettingsCategory::new(category.icon(), category.label())),
            )
            .selected(selected)
            .on_select(move |index, _, cx| {
                let _ = weak.update(cx, |view, cx| {
                    if let Some(category) = Category::ALL.get(index) {
                        view.settings_page.category = *category;
                        view.settings_page.scroll.set_offset(Point::default());
                        cx.notify();
                    }
                });
            })
            .scroll_handle(self.settings_page.scroll.clone())
            .heading(category.label())
            .sections(sections)
            .footer(
                div()
                    .font_family(mono)
                    .text_size(px(11.5))
                    .text_color(cx.palette().fg_muted)
                    .max_w(px(240.0))
                    .truncate()
                    .child(shown),
                h_flex()
                    .gap(px(8.0))
                    .child(
                        GhostButton::new("settings-reset", t!("settings.reset")).on_click(
                            cx.listener(|view, _, window, cx| view.reset_settings(window, cx)),
                        ),
                    )
                    .children(path.map(|path| {
                        SecondaryButton::new("settings-file", t!("settings.open_file"))
                            .icon(IconName::ExternalLink)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                // A first run has not written it yet.
                                settings::save_settings(&view.settings);
                                cx.open_with_system(&path);
                            }))
                    })),
            )
            .into_any_element()
    }

    fn appearance_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = &self.settings;
        let cards = [
            (ThemeChoice::System, "theme-system"),
            (ThemeChoice::Light, "theme-light"),
            (ThemeChoice::Dark, "theme-dark"),
        ]
        .map(|(choice, id)| {
            ThemeCard::new(id, choice.into())
                .selected(choice == settings.theme)
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.change(window, cx, |settings| settings.theme = choice)
                }))
        });
        let weak = cx.weak_entity();
        let picker = ThemePicker::new("settings-color-theme", settings.color_theme).on_select(
            move |theme, window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    view.change(window, cx, |settings| settings.color_theme = theme)
                });
            },
        );
        let size = self
            .stepper(
                "settings-font-size",
                settings.ui_font_size,
                cx,
                |s, value| s.ui_font_size = value,
            )
            .step(UI_FONT_SIZE_STEP)
            .range(*UI_FONT_SIZE_RANGE.start(), *UI_FONT_SIZE_RANGE.end())
            .format(|value| format!("{value} px"));
        let mut rows = section(None);
        if let Some(selects) = &self.settings_page.selects {
            rows = rows
                .child(
                    LabeledRow::new(
                        t!("settings.language"),
                        SearchableSelect::new("settings-language", &selects.language)
                            .width(SELECT_WIDTH),
                    )
                    .description(t!("settings.language_detail")),
                )
                .child(LabeledRow::new(
                    t!("settings.font"),
                    SearchableSelect::new("settings-font", &selects.font).width(SELECT_WIDTH),
                ));
        }
        rows = rows.child(LabeledRow::new(t!("settings.font_size"), size));
        if cfg!(target_os = "linux") {
            rows = rows.child(LabeledRow::new(
                t!("settings.rounded_corners"),
                self.toggle("rounded-corners", settings.rounded_corners, cx, |s, on| {
                    s.rounded_corners = on
                }),
            ));
        }
        vec![
            section(Some(t!("settings.mode").into()))
                .child(h_flex().gap(px(12.0)).children(cards))
                .into_any_element(),
            section(Some(t!("settings.color_theme").into()))
                .child(picker)
                .into_any_element(),
            rows.into_any_element(),
        ]
    }

    fn view_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = &self.settings;
        let colors = cx.palette().bytes(settings.color_theme);
        let columns = self.choices(
            "settings-columns",
            settings.columns,
            |choice| match choice.count() {
                Some(count) => count.to_string(),
                None => t!("settings.automatic").into_owned(),
            },
            |s, choice| s.columns = choice,
            cx,
        );
        let grouping = self.choices(
            "settings-grouping",
            settings.grouping,
            |choice| match choice.count() {
                Some(count) => count.to_string(),
                None => t!("settings.grouping.none").into_owned(),
            },
            |s, choice| s.grouping = choice,
            cx,
        );
        let offsets = self.choices(
            "settings-offsets",
            settings.offsets,
            |choice| {
                match choice {
                    OffsetStyle::Hex => t!("settings.offsets.hex"),
                    OffsetStyle::Decimal => t!("settings.offsets.decimal"),
                }
                .into_owned()
            },
            |s, choice| s.offsets = choice,
            cx,
        );
        let size = self
            .stepper(
                "settings-hex-font-size",
                settings.hex_font_size,
                cx,
                |s, value| s.hex_font_size = value,
            )
            .step(1.0)
            .range(*HEX_FONT_SIZE_RANGE.start(), *HEX_FONT_SIZE_RANGE.end())
            .format(|value| format!("{value} px"));
        // The names of the kinds of bytes, each in its color.
        let kinds = [
            (colors.text, t!("class.text")),
            (colors.other, t!("class.symbols")),
            (colors.control, t!("class.control")),
            (colors.dim, t!("class.filler_short")),
        ]
        .map(|(color, name)| div().text_color(color).child(name.into_owned()));
        let color_bytes = h_flex()
            .justify_between()
            .gap(px(20.0))
            .child(
                v_flex()
                    .gap(px(3.0))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(t!("settings.color_bytes").into_owned()),
                    )
                    .child(h_flex().gap(px(10.0)).text_size(px(12.0)).children(kinds)),
            )
            .child(
                self.toggle("color-bytes", settings.color_bytes, cx, |s, on| {
                    s.color_bytes = on
                }),
            );
        vec![
            section(None)
                .child(
                    LabeledRow::new(t!("settings.columns"), columns)
                        .description(t!("settings.columns_detail")),
                )
                .child(
                    LabeledRow::new(t!("settings.grouping"), grouping)
                        .description(t!("settings.grouping_detail")),
                )
                .child(
                    LabeledRow::new(t!("settings.offsets"), offsets)
                        .description(t!("settings.offsets_detail")),
                )
                .child(color_bytes)
                .child(
                    LabeledRow::new(
                        t!("settings.map"),
                        self.toggle("map", settings.show_map, cx, |s, on| s.show_map = on),
                    )
                    .description(t!("settings.map_detail")),
                )
                .child(
                    LabeledRow::new(
                        t!("settings.uppercase"),
                        self.toggle("uppercase", settings.uppercase, cx, |s, on| {
                            s.uppercase = on
                        }),
                    )
                    .description(t!("settings.uppercase_detail")),
                )
                .child(
                    LabeledRow::new(t!("settings.hex_font_size"), size)
                        .description(t!("settings.hex_font_size_detail")),
                )
                .into_any_element(),
        ]
    }

    fn text_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = &self.settings;
        let other = settings.encoding.name();
        let open_as = self.choices(
            "settings-open-as",
            settings.open_as,
            |choice| match choice {
                OpenAs::Detect => t!("settings.open_as.detect").into_owned(),
                OpenAs::Encoding => other.to_string(),
                OpenAs::Ebcdic => "EBCDIC".to_string(),
            },
            |s, choice| s.open_as = choice,
            cx,
        );
        let order = self.choices(
            "settings-byte-order",
            settings.byte_order,
            |choice| match choice {
                OrderChoice::Automatic => t!("settings.automatic").into_owned(),
                OrderChoice::Little => "Little".to_string(),
                OrderChoice::Big => "Big".to_string(),
            },
            |s, choice| s.byte_order = choice,
            cx,
        );
        let length = self
            .stepper(
                "settings-record-length",
                settings.record_length,
                cx,
                |s, value| s.record_length = value,
            )
            .step(1.0)
            .range(*RECORD_LENGTH_RANGE.start(), *RECORD_LENGTH_RANGE.end())
            .format(|value| format!("{value}"));
        let mut rows = section(None).child(
            LabeledRow::new(t!("settings.open_as"), open_as)
                .description(t!("settings.open_as_detail")),
        );
        if let Some(selects) = &self.settings_page.selects {
            rows = rows
                .child(
                    LabeledRow::new(
                        t!("settings.ebcdic"),
                        SearchableSelect::new("settings-ebcdic", &selects.ebcdic)
                            .width(SELECT_WIDTH),
                    )
                    .description(t!("settings.ebcdic_detail")),
                )
                .child(
                    LabeledRow::new(
                        t!("settings.encoding"),
                        SearchableSelect::new("settings-encoding", &selects.encoding)
                            .width(SELECT_WIDTH),
                    )
                    .description(t!("settings.encoding_detail")),
                );
        }
        vec![
            rows.child(
                LabeledRow::new(t!("settings.byte_order"), order)
                    .description(t!("settings.byte_order_detail")),
            )
            .child(
                LabeledRow::new(t!("settings.record_length"), length)
                    .description(t!("settings.record_length_detail")),
            )
            .into_any_element(),
        ]
    }

    fn editing_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = &self.settings;
        let mode = self.choices(
            "settings-mode",
            settings.mode,
            mode_name,
            |s, choice| s.mode = choice,
            cx,
        );
        let filler = self.choices(
            "settings-filler",
            settings.filler,
            |choice| match choice {
                Filler::Zero => "00".to_string(),
                Filler::Space => t!("settings.filler.space").into_owned(),
            },
            |s, choice| s.filler = choice,
            cx,
        );
        vec![
            section(None)
                .child(
                    LabeledRow::new(t!("settings.edit_mode"), mode)
                        .description(t!("settings.edit_mode_detail")),
                )
                .child(
                    LabeledRow::new(
                        t!("settings.backup"),
                        self.toggle("backup", settings.backup, cx, |s, on| s.backup = on),
                    )
                    .description(t!("settings.backup_detail")),
                )
                .child(
                    LabeledRow::new(
                        t!("settings.mark_changes"),
                        self.toggle("mark-changes", settings.mark_changes, cx, |s, on| {
                            s.mark_changes = on
                        }),
                    )
                    .description(t!("settings.mark_changes_detail")),
                )
                .child(
                    LabeledRow::new(t!("settings.filler"), filler)
                        .description(t!("settings.filler_detail")),
                )
                .into_any_element(),
        ]
    }

    fn shortcut_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            section(None)
                .child(
                    LabeledRow::new(
                        t!("action.shortcuts"),
                        SecondaryButton::new("settings-shortcuts", t!("settings.see_shortcuts"))
                            .icon(IconName::Keyboard)
                            .on_click(cx.listener(|view, _, window, cx| {
                                window.close_dialog(cx);
                                view.open_shortcuts(window, cx);
                            })),
                    )
                    .description(t!("settings.shortcuts_detail")),
                )
                .into_any_element(),
        ]
    }

    fn about_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let platform = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
        let mono = cx.theme().mono_font_family.clone();
        let palette = cx.palette();
        let header = telaio_app::about::header_with_logo(
            &hex_cli::display_identity(),
            &platform,
            &palette,
            &mono,
            logo(ABOUT_ICON).into_any_element(),
        );
        let mut sections = vec![header];
        if self.updater.read(cx).enabled() {
            let check = self.toggle("check-updates", self.settings.check_updates, cx, |s, on| {
                s.check_updates = on
            });
            let now = SecondaryButton::new("check-now", t!("about.check_now"))
                .icon(IconName::RefreshCw)
                .on_click(cx.listener(|view, _, window, cx| view.check_for_updates(window, cx)));
            sections.push(
                section(Some(t!("about.updates").into()))
                    .child(LabeledRow::new(t!("about.check"), check))
                    .child(LabeledRow::new(t!("about.look"), now))
                    .into_any_element(),
            );
        }
        sections.push(
            div()
                .text_color(palette.fg_muted)
                .child(t!("about.detail"))
                .into_any_element(),
        );
        sections
    }

    /// A switch that sets one field.
    fn toggle(
        &self,
        id: &'static str,
        on: bool,
        cx: &mut Context<Self>,
        set: fn(&mut Settings, bool),
    ) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        switch_halo(
            SharedString::from(format!("{id}-halo")),
            Switch::new(id).checked(on).on_click(move |on, window, cx| {
                let on = *on;
                let _ = weak.update(cx, |view, cx| {
                    view.change(window, cx, |settings| set(settings, on))
                });
            }),
            &cx.palette(),
        )
    }

    /// A number that sets one field.
    fn stepper(
        &self,
        id: &'static str,
        value: f32,
        cx: &mut Context<Self>,
        set: fn(&mut Settings, f32),
    ) -> NumberStepper {
        let weak = cx.weak_entity();
        NumberStepper::new(id, value).on_change(move |value, window, cx| {
            let _ = weak.update(cx, |view, cx| {
                view.change(window, cx, |settings| set(settings, value))
            });
        })
    }

    /// The values of a setting side by side.
    fn choices<T: Choice>(
        &self,
        id: &'static str,
        current: T,
        label: impl Fn(T) -> String,
        set: fn(&mut Settings, T),
        cx: &mut Context<Self>,
    ) -> SegmentedControl {
        T::ALL
            .iter()
            .fold(SegmentedControl::new(id), |control, (choice, _)| {
                let (weak, choice) = (cx.weak_entity(), *choice);
                control.item(
                    SegmentedItem::new(label(choice))
                        .selected(choice == current)
                        .on_click(move |window, cx| {
                            let _ = weak.update(cx, |view, cx| {
                                view.change(window, cx, |settings| set(settings, choice))
                            });
                        }),
                )
            })
    }
}

fn section(title: Option<SharedString>) -> Div {
    v_flex()
        .gap(px(14.0))
        .children(title.map(SectionHeading::new))
}

fn language_key(choice: LanguageChoice) -> &'static str {
    choice.language().map_or("auto", |language| language.code())
}

fn languages() -> Vec<SelectOption> {
    LanguageChoice::ALL
        .into_iter()
        .map(|choice| {
            let label = match choice.language() {
                Some(language) => language.native_name().to_string(),
                None => t!("settings.automatic").into_owned(),
            };
            SelectOption::new(language_key(choice), label)
        })
        .collect()
}

fn fonts(installed: &[String], current: &str) -> Vec<SelectOption> {
    font_options(BUNDLED_FONT, installed, current)
        .into_iter()
        .map(|name| {
            let label = match name == BUNDLED_FONT {
                true => t!("settings.font_bundled", name = name.as_str()).into_owned(),
                false => name.clone(),
            };
            SelectOption::new(name, label)
        })
        .collect()
}

/// The EBCDIC pages, or all the other encodings.
fn encodings(ebcdic: bool) -> Vec<SelectOption> {
    Encoding::ALL
        .into_iter()
        .filter(|encoding| encoding.is_ebcdic() == ebcdic)
        .map(|encoding| SelectOption::new(encoding.key(), long_name(encoding)))
        .collect()
}
