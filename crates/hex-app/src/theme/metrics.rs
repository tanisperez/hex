//! Every size of the app, listed in `docs/design-system.md`. Views read sizes only from here, from
//! telaio, or from [`crate::state::geometry`], which places the bytes.

pub use telaio_ui::metrics::*;

pub const TITLE_BAR_HEIGHT: f32 = 40.0;
pub const LOGO_SIZE: f32 = 18.0;
/// Side of an icon button of the title bar, and of its icon.
pub const TITLE_BUTTON: f32 = 26.0;
pub const TITLE_BUTTON_ICON: f32 = 16.0;

/// The bar over the bytes, over the inspector and over the results.
pub const HEADER_HEIGHT: f32 = 32.0;
pub const HEADER_BUTTON_HEIGHT: f32 = 24.0;
/// The bar that says something about the file.
pub const NOTICE_HEIGHT: f32 = 38.0;
pub const FIND_BAR_HEIGHT: f32 = 44.0;
/// The row of the search with what goes in the place of the results.
pub const REPLACE_BAR_HEIGHT: f32 = 40.0;
pub const FIND_FIELD_WIDTH: f32 = 280.0;
/// Narrowest window that shows the bytes that are being searched.
pub const FIND_DETAIL_MIN_WINDOW: f32 = 960.0;

pub const STATUS_BAR_HEIGHT: f32 = 30.0;
pub const STATUS_CONTROL_HEIGHT: f32 = 22.0;
/// Narrowest window that shows everything in the status bar.
pub const STATUS_DETAILS_MIN_WINDOW: f32 = 1000.0;

/// The strip with the map of the file, which is also its scrollbar.
pub const MAP_WIDTH: f32 = 16.0;
pub const MAP_INSET: f32 = 3.0;
pub const MAP_THUMB_MIN: f32 = 20.0;
pub const MAP_MARK_HEIGHT: f32 = 2.0;

/// The square before the count of what is not saved.
pub const CHANGES_SQUARE: f32 = 8.0;
/// The menu with the modes of the keys.
pub const MODE_MENU_WIDTH: f32 = 316.0;

/// The inspector, or the results of a search.
pub const PANEL_WIDTH: f32 = 320.0;
pub const PANEL_PADDING: f32 = 14.0;
pub const PANEL_ROW_HEIGHT: f32 = 23.0;
pub const PANEL_SECTION_HEIGHT: f32 = 30.0;
pub const PANEL_LABEL_WIDTH: f32 = 92.0;
pub const RESULT_HEIGHT: f32 = 26.0;

/// The dialog with the information of the file.
pub const INFORMATION_WIDTH: f32 = 722.0;
pub const INFORMATION_LABEL_WIDTH: f32 = 104.0;
pub const INFORMATION_ROW_HEIGHT: f32 = 28.0;
pub const CHART_HEIGHT: f32 = 92.0;
