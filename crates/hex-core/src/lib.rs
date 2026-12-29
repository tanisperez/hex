//! The domain model of Hex: encodings, values, layout and search patterns. No IO.

pub mod copy;
pub mod detect;
pub mod encoding;
pub mod inspect;
pub mod layout;
pub mod map;
pub mod number;
pub mod offset;
pub mod pattern;
pub mod stats;
mod tables;

pub use encoding::{Class, Encoding, Glyph, Group, Text};
pub use inspect::{ByteOrder, Field, Section, Value, value};
pub use map::Map;
pub use pattern::{PatternError, PatternKind};
pub use stats::Histogram;
