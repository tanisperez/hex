//! The settings, persisted to `<OS config dir>/hex/settings.toml` and applied live: every change
//! made in the Settings view writes the file at once.

use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use hex_core::{ByteOrder, Encoding};
use serde::Serialize;
use telaio_ui::ColorTheme;

use super::config::config_dir;
use super::locale::LanguageChoice;
use super::typing::Mode;

pub use telaio_app::logging::LogLevel;

/// The settings file, relative to the config directory.
const SETTINGS_FILE: &str = "settings.toml";

/// Valid range of [`Settings::ui_font_size`], in points, and its step.
pub const UI_FONT_SIZE_RANGE: RangeInclusive<f32> = 11.0..=16.0;
pub const UI_FONT_SIZE_STEP: f32 = 1.0;
/// Valid range of [`Settings::hex_font_size`].
pub const HEX_FONT_SIZE_RANGE: RangeInclusive<f32> = 10.0..=24.0;
/// Valid range of [`Settings::record_length`]: the longest one is the longest record of z/OS.
pub const RECORD_LENGTH_RANGE: RangeInclusive<f32> = 1.0..=32760.0;

/// A setting with a few values, each with a name in the file.
pub trait Choice: Copy + PartialEq + 'static {
    /// In the order of the interface.
    const ALL: &'static [(Self, &'static str)];

    fn key(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(choice, _)| *choice == self)
            .map_or("", |(_, key)| *key)
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, key)| key.eq_ignore_ascii_case(text))
            .map(|(choice, _)| *choice)
    }
}

fn as_key<S: serde::Serializer>(choice: &impl Choice, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(choice.key())
}

/// Which theme mode the app follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeChoice {
    /// Follow the light or dark setting of the system.
    #[default]
    System,
    Light,
    Dark,
}

impl Choice for ThemeChoice {
    const ALL: &'static [(Self, &'static str)] = &[
        (ThemeChoice::System, "system"),
        (ThemeChoice::Light, "light"),
        (ThemeChoice::Dark, "dark"),
    ];
}

impl From<ThemeChoice> for telaio_ui::ThemeChoice {
    fn from(choice: ThemeChoice) -> Self {
        match choice {
            ThemeChoice::System => telaio_ui::ThemeChoice::System,
            ThemeChoice::Light => telaio_ui::ThemeChoice::Light,
            ThemeChoice::Dark => telaio_ui::ThemeChoice::Dark,
        }
    }
}

/// The bytes of each row. A window without room for them shows fewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Columns {
    Eight,
    #[default]
    Sixteen,
    TwentyFour,
    ThirtyTwo,
    /// As many as fit.
    Automatic,
}

impl Columns {
    /// How many, `None` for as many as fit.
    pub fn count(self) -> Option<u64> {
        match self {
            Columns::Eight => Some(8),
            Columns::Sixteen => Some(16),
            Columns::TwentyFour => Some(24),
            Columns::ThirtyTwo => Some(32),
            Columns::Automatic => None,
        }
    }
}

impl Choice for Columns {
    const ALL: &'static [(Self, &'static str)] = &[
        (Columns::Eight, "8"),
        (Columns::Sixteen, "16"),
        (Columns::TwentyFour, "24"),
        (Columns::ThirtyTwo, "32"),
        (Columns::Automatic, "auto"),
    ];
}

/// How many bytes go together in a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Grouping {
    Four,
    #[default]
    Eight,
    None,
}

impl Grouping {
    pub fn count(self) -> Option<u64> {
        match self {
            Grouping::Four => Some(4),
            Grouping::Eight => Some(8),
            Grouping::None => None,
        }
    }
}

impl Choice for Grouping {
    const ALL: &'static [(Self, &'static str)] = &[
        (Grouping::Four, "4"),
        (Grouping::Eight, "8"),
        (Grouping::None, "none"),
    ];
}

/// How the offsets of the rows are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OffsetStyle {
    #[default]
    Hex,
    Decimal,
}

impl Choice for OffsetStyle {
    const ALL: &'static [(Self, &'static str)] =
        &[(OffsetStyle::Hex, "hex"), (OffsetStyle::Decimal, "decimal")];
}

/// The encoding of a file that opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpenAs {
    /// The one of its mark, or [`Settings::encoding`] and a notice when it looks like EBCDIC.
    #[default]
    Detect,
    /// Always [`Settings::encoding`].
    Encoding,
    /// Always [`Settings::ebcdic`].
    Ebcdic,
}

impl Choice for OpenAs {
    const ALL: &'static [(Self, &'static str)] = &[
        (OpenAs::Detect, "detect"),
        (OpenAs::Encoding, "encoding"),
        (OpenAs::Ebcdic, "ebcdic"),
    ];
}

/// The byte order of the inspector and of the numbers to search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrderChoice {
    /// Big endian with EBCDIC and little endian with the rest.
    #[default]
    Automatic,
    Little,
    Big,
}

impl OrderChoice {
    pub fn order(self, encoding: Encoding) -> ByteOrder {
        match self {
            OrderChoice::Little => ByteOrder::Little,
            OrderChoice::Big => ByteOrder::Big,
            OrderChoice::Automatic if encoding.is_ebcdic() => ByteOrder::Big,
            OrderChoice::Automatic => ByteOrder::Little,
        }
    }
}

impl Choice for OrderChoice {
    const ALL: &'static [(Self, &'static str)] = &[
        (OrderChoice::Automatic, "auto"),
        (OrderChoice::Little, "little"),
        (OrderChoice::Big, "big"),
    ];
}

/// The byte in the place of one that is deleted without inserting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filler {
    Zero,
    /// The space of the encoding of the file.
    #[default]
    Space,
}

impl Choice for Filler {
    const ALL: &'static [(Self, &'static str)] = &[(Filler::Zero, "00"), (Filler::Space, "space")];
}

/// Writes a color theme as its key (`blue_moon`, `indigo`, `graphite`).
fn color_theme<S: serde::Serializer>(theme: &ColorTheme, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(theme.key())
}

/// Writes an encoding as its key (`ibm1145`, `utf-8`).
fn encoding<S: serde::Serializer>(encoding: &Encoding, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(encoding.key())
}

/// User configurable settings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Settings {
    /// The UI language: the system's or a fixed one.
    pub language: LanguageChoice,
    #[serde(serialize_with = "as_key")]
    pub theme: ThemeChoice,
    #[serde(serialize_with = "color_theme")]
    pub color_theme: ColorTheme,
    /// Linux: whether Hex rounds the corners of its window. Windows draws them.
    pub rounded_corners: bool,
    pub ui_font: String,
    /// In points, clamped to [`UI_FONT_SIZE_RANGE`].
    pub ui_font_size: f32,
    #[serde(serialize_with = "as_key")]
    pub columns: Columns,
    #[serde(serialize_with = "as_key")]
    pub grouping: Grouping,
    #[serde(serialize_with = "as_key")]
    pub offsets: OffsetStyle,
    /// Whether each kind of byte has its color.
    pub color_bytes: bool,
    /// Whether the strip beside the bytes shows what is in each part of the file.
    pub show_map: bool,
    /// Whether the digits from A to F are capital letters.
    pub uppercase: bool,
    /// The size of the bytes and their text, clamped to [`HEX_FONT_SIZE_RANGE`].
    pub hex_font_size: f32,
    pub show_inspector: bool,
    #[serde(serialize_with = "as_key")]
    pub open_as: OpenAs,
    /// The EBCDIC page of Ctrl+E and of the notice. Always one of EBCDIC.
    #[serde(serialize_with = "encoding")]
    pub ebcdic: Encoding,
    /// The encoding of the other files. Never one of EBCDIC.
    #[serde(serialize_with = "encoding")]
    pub encoding: Encoding,
    #[serde(serialize_with = "as_key")]
    pub byte_order: OrderChoice,
    /// The first length of the records of a file, clamped to [`RECORD_LENGTH_RANGE`].
    pub record_length: f32,
    /// What the keys do in a file that opens.
    #[serde(serialize_with = "as_key")]
    pub mode: Mode,
    /// Whether the first save of a file leaves a copy of the original.
    pub backup: bool,
    /// Whether the bytes that are not saved have a mark.
    pub mark_changes: bool,
    #[serde(serialize_with = "as_key")]
    pub filler: Filler,
    /// Whether Hex looks for a new version, in the builds with the updater.
    pub check_updates: bool,
    pub log_level: LogLevel,
}

impl Default for Settings {
    fn default() -> Self {
        let fonts = telaio_ui::Fonts::default();
        Settings {
            language: LanguageChoice::default(),
            theme: ThemeChoice::default(),
            // Its grays leave the color to the bytes.
            color_theme: ColorTheme::Graphite,
            rounded_corners: true,
            ui_font: fonts.ui_family.to_string(),
            ui_font_size: fonts.ui_size,
            columns: Columns::default(),
            grouping: Grouping::default(),
            offsets: OffsetStyle::default(),
            color_bytes: true,
            show_map: true,
            uppercase: true,
            hex_font_size: 14.0,
            show_inspector: true,
            open_as: OpenAs::default(),
            ebcdic: Encoding::Ibm1145,
            encoding: Encoding::Ascii,
            byte_order: OrderChoice::default(),
            record_length: 80.0,
            mode: Mode::default(),
            backup: true,
            mark_changes: true,
            filler: Filler::default(),
            check_updates: true,
            log_level: LogLevel::default(),
        }
    }
}

/// Loads the settings, the defaults for what is missing or wrong.
pub fn load_settings() -> Settings {
    config_dir().map_or_else(Settings::default, |base| read_settings(&base))
}

/// Writes the settings. Failures are logged: the change stays applied for this session.
pub fn save_settings(settings: &Settings) {
    if let Some(base) = config_dir() {
        write_settings(&base, settings);
    }
}

fn write_settings(base: &Path, settings: &Settings) {
    let result = toml::to_string_pretty(settings)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            fs::create_dir_all(base).map_err(|error| error.to_string())?;
            fs::write(base.join(SETTINGS_FILE), text).map_err(|error| error.to_string())
        });
    if let Err(error) = result {
        log::warn!("could not save {SETTINGS_FILE}: {error}");
    }
}

/// The path of the settings file, `None` when the config directory is unknown.
pub fn settings_path() -> Option<PathBuf> {
    config_dir().map(|base| base.join(SETTINGS_FILE))
}

fn read_settings(base: &Path) -> Settings {
    fs::read_to_string(base.join(SETTINGS_FILE))
        .map_or_else(|_| Settings::default(), |content| parse_settings(&content))
}

/// Reads each field on its own: a wrong one falls back to its default instead of discarding the
/// whole file, and an unknown key is ignored.
fn parse_settings(content: &str) -> Settings {
    let mut settings = Settings::default();
    let Ok(table) = content.parse::<toml::Table>() else {
        log::warn!("{SETTINGS_FILE} is not valid TOML, using the defaults");
        return settings;
    };
    let text = |key: &str| table.get(key).and_then(toml::Value::as_str);
    let flag = |key: &str| table.get(key).and_then(toml::Value::as_bool);
    let number = |key: &str, range: RangeInclusive<f32>| {
        let value = table.get(key)?;
        let value = value
            .as_float()
            .or_else(|| value.as_integer().map(|value| value as f64))? as f32;
        value
            .is_finite()
            .then(|| value.clamp(*range.start(), *range.end()))
    };
    fn set<T>(field: &mut T, value: Option<T>) {
        if let Some(value) = value {
            *field = value;
        }
    }
    fn choice<T: Choice>(text: Option<&str>) -> Option<T> {
        text.and_then(T::parse)
    }
    let s = &mut settings;
    set(
        &mut s.language,
        text("language").and_then(LanguageChoice::parse),
    );
    set(&mut s.theme, choice(text("theme")));
    set(
        &mut s.color_theme,
        text("color_theme").and_then(ColorTheme::parse),
    );
    set(&mut s.rounded_corners, flag("rounded_corners"));
    let font = text("ui_font").filter(|name| !name.trim().is_empty());
    set(&mut s.ui_font, font.map(str::to_string));
    set(
        &mut s.ui_font_size,
        number("ui_font_size", UI_FONT_SIZE_RANGE),
    );
    set(&mut s.columns, choice(text("columns")));
    set(&mut s.grouping, choice(text("grouping")));
    set(&mut s.offsets, choice(text("offsets")));
    set(&mut s.color_bytes, flag("color_bytes"));
    set(&mut s.show_map, flag("show_map"));
    set(&mut s.uppercase, flag("uppercase"));
    set(
        &mut s.hex_font_size,
        number("hex_font_size", HEX_FONT_SIZE_RANGE),
    );
    set(&mut s.show_inspector, flag("show_inspector"));
    set(&mut s.open_as, choice(text("open_as")));
    let page = text("ebcdic").and_then(Encoding::parse);
    set(&mut s.ebcdic, page.filter(|page| page.is_ebcdic()));
    let other = text("encoding").and_then(Encoding::parse);
    set(&mut s.encoding, other.filter(|other| !other.is_ebcdic()));
    set(&mut s.byte_order, choice(text("byte_order")));
    let length = number("record_length", RECORD_LENGTH_RANGE);
    set(&mut s.record_length, length.map(f32::round));
    set(&mut s.mode, choice(text("mode")));
    set(&mut s.backup, flag("backup"));
    set(&mut s.mark_changes, flag("mark_changes"));
    set(&mut s.filler, choice(text("filler")));
    set(&mut s.check_updates, flag("check_updates"));
    set(
        &mut s.log_level,
        text("log_level").and_then(LogLevel::parse),
    );
    settings
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn saved_settings_read_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_settings(dir.path()), Settings::default());
        // Every field away from its default, so one that is not read fails here.
        let settings = Settings {
            language: LanguageChoice::parse("gl").unwrap(),
            theme: ThemeChoice::Dark,
            color_theme: ColorTheme::Indigo,
            rounded_corners: false,
            ui_font: "Inter".into(),
            ui_font_size: 15.0,
            columns: Columns::Automatic,
            grouping: Grouping::None,
            offsets: OffsetStyle::Decimal,
            color_bytes: false,
            show_map: false,
            uppercase: false,
            hex_font_size: 18.0,
            show_inspector: false,
            open_as: OpenAs::Ebcdic,
            ebcdic: Encoding::Ibm037,
            encoding: Encoding::Utf8,
            byte_order: OrderChoice::Big,
            record_length: 133.0,
            mode: Mode::ReadOnly,
            backup: false,
            mark_changes: false,
            filler: Filler::Zero,
            check_updates: false,
            log_level: LogLevel::Debug,
        };
        write_settings(dir.path(), &settings);
        assert_eq!(read_settings(dir.path()), settings);
    }

    #[test]
    fn a_wrong_field_does_not_discard_the_others() {
        let settings = parse_settings(
            "columns = \"24\"\ngrouping = \"weight\"\nrecord_length = 90000\nuppercase = 1\nnew = 1\n\
             ebcdic = \"utf-8\"\nencoding = \"ibm037\"\n",
        );
        assert_eq!(settings.columns, Columns::TwentyFour);
        assert_eq!(settings.grouping, Grouping::Eight);
        assert_eq!(settings.record_length, *RECORD_LENGTH_RANGE.end());
        assert!(settings.uppercase);
        assert_eq!(settings.ebcdic, Encoding::Ibm1145, "not a page of EBCDIC");
        assert_eq!(settings.encoding, Encoding::Ascii);
        assert_eq!(parse_settings("not toml at all"), Settings::default());
    }

    #[test]
    fn the_byte_order_follows_the_encoding() {
        let automatic = |encoding| OrderChoice::Automatic.order(encoding);
        assert_eq!(automatic(Encoding::Ibm500), ByteOrder::Big);
        assert_eq!(automatic(Encoding::Ascii), ByteOrder::Little);
        assert_eq!(OrderChoice::Big.order(Encoding::Ascii), ByteOrder::Big);
    }

    #[test]
    fn graphite_is_the_default() {
        assert_eq!(Settings::default().color_theme.key(), "graphite");
    }
}
