//! The views. `root` holds the state and the frame of the window; each other module adds one part
//! of it to `AppView`.

mod copying;
mod document;
mod editing;
mod encodings;
mod fill;
mod find;
mod go_to;
mod grid;
mod information;
mod inspector;
mod keys;
mod logo;
mod map;
mod menus;
mod moving;
mod opening;
mod paint;
mod root;
mod saving;
mod scrollbars;
mod settings;
mod shortcuts;
mod status_bar;
mod tabs;
mod title_bar;
mod update;
mod widgets;

pub use root::AppView;
