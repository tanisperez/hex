//! The colors of the bytes, which only Hex has: the kind of each byte, the selection and the
//! results of a search. Their values are in `docs/design-system.md`.

use gpui_kit::{Hsla, rgb};
use hex_core::Class;
use telaio_ui::{ColorTheme, Palette};

/// The colors of the bytes in one theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ByteColors {
    /// `00` and the spaces, the offsets that are not the one of the cursor.
    pub dim: Hsla,
    pub text: Hsla,
    pub other: Hsla,
    pub control: Hsla,
    pub selection: Hsla,
    pub hit: Hsla,
    pub current_hit: Hsla,
    /// The bytes over [`Self::current_hit`].
    pub current_hit_fg: Hsla,
}

impl ByteColors {
    pub fn of(&self, class: Class) -> Hsla {
        match class {
            Class::Filler => self.dim,
            Class::Text => self.text,
            Class::Other => self.other,
            Class::Control => self.control,
        }
    }
}

pub trait BytePalette {
    fn bytes(&self, theme: ColorTheme) -> ByteColors;
}

impl BytePalette for Palette {
    fn bytes(&self, theme: ColorTheme) -> ByteColors {
        let pick = |light: u32, dark: u32| -> Hsla {
            match self.dark {
                true => rgb(dark).into(),
                false => rgb(light).into(),
            }
        };
        let (dim, selection) = match theme {
            ColorTheme::Graphite => (pick(0x737373, 0x808080), pick(0xdcdcdc, 0x3a3a3a)),
            ColorTheme::BlueMoon => (pick(0x6f7280, 0x7f8290), pick(0xc6ddf4, 0x12395f)),
            ColorTheme::Indigo => (pick(0x6f7280, 0x7f8290), pick(0xd3d6fa, 0x343a6b)),
        };
        ByteColors {
            dim,
            text: self.fg,
            other: pick(0xb45309, 0xdd8a35),
            control: pick(0x1c6fb0, 0x4a9ae0),
            selection,
            hit: pick(0xfbe6ad, 0x4a3a12),
            current_hit: pick(0x9a6500, 0xe8b75a),
            current_hit_fg: pick(0xffffff, 0x1a1a1a),
        }
    }
}
