//! The encodings of the text column: what each byte shows and which kind of byte it is.

use crate::tables::{self, Table};

/// How the bytes are read as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Encoding {
    Ascii,
    Utf8,
    Utf16Le,
    Utf16Be,
    Windows1252,
    Iso8859_1,
    Ibm1145,
    Ibm037,
    Ibm500,
    Ibm1047,
    Ibm273,
    Ibm280,
    Ibm297,
    Ibm285,
    Iso8859_15,
    Windows1250,
    Windows1251,
    Dos437,
    Dos850,
    MacRoman,
}

/// The groups of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Common,
    Ebcdic,
    Other,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Common, Group::Ebcdic, Group::Other];
}

/// The kind of a byte. It depends on the encoding: `40` is a space in EBCDIC and `@` in ASCII.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    /// `00` and the spaces.
    Filler,
    /// The letters, digits and signs of ASCII, whatever their byte is.
    Text,
    /// Any other character, and the bytes that mean nothing in the encoding.
    Other,
    Control,
}

impl Class {
    pub const ALL: [Class; 4] = [Class::Filler, Class::Text, Class::Other, Class::Control];
}

/// What the text column shows in the place of one byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    /// A character, and how many bytes it takes from this one.
    Char(char, usize),
    /// Nothing to draw: a control code or a byte without a meaning.
    Dot,
    /// A byte of the character that started before.
    Rest,
}

/// The character a byte belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decoded {
    /// Where it starts, in the bytes given.
    pub first: usize,
    pub len: usize,
    /// `None` when the bytes mean nothing in the encoding.
    pub char: Option<char>,
}

impl Encoding {
    /// Every encoding, in the order of the menu.
    pub const ALL: [Encoding; 20] = [
        Encoding::Ascii,
        Encoding::Utf8,
        Encoding::Utf16Le,
        Encoding::Utf16Be,
        Encoding::Windows1252,
        Encoding::Iso8859_1,
        Encoding::Ibm1145,
        Encoding::Ibm037,
        Encoding::Ibm500,
        Encoding::Ibm1047,
        Encoding::Ibm273,
        Encoding::Ibm280,
        Encoding::Ibm297,
        Encoding::Ibm285,
        Encoding::Iso8859_15,
        Encoding::Windows1250,
        Encoding::Windows1251,
        Encoding::Dos437,
        Encoding::Dos850,
        Encoding::MacRoman,
    ];

    /// The name in the settings and in the command line.
    pub fn key(self) -> &'static str {
        match self {
            Encoding::Ascii => "ascii",
            Encoding::Utf8 => "utf-8",
            Encoding::Utf16Le => "utf-16le",
            Encoding::Utf16Be => "utf-16be",
            Encoding::Windows1252 => "windows-1252",
            Encoding::Iso8859_1 => "iso-8859-1",
            Encoding::Ibm1145 => "ibm1145",
            Encoding::Ibm037 => "ibm037",
            Encoding::Ibm500 => "ibm500",
            Encoding::Ibm1047 => "ibm1047",
            Encoding::Ibm273 => "ibm273",
            Encoding::Ibm280 => "ibm280",
            Encoding::Ibm297 => "ibm297",
            Encoding::Ibm285 => "ibm285",
            Encoding::Iso8859_15 => "iso-8859-15",
            Encoding::Windows1250 => "windows-1250",
            Encoding::Windows1251 => "windows-1251",
            Encoding::Dos437 => "ibm437",
            Encoding::Dos850 => "ibm850",
            Encoding::MacRoman => "macintosh",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|encoding| encoding.key().eq_ignore_ascii_case(key))
    }

    /// The name on screen, the same in every language. An EBCDIC page is only its number.
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Ascii => "ASCII",
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf16Le => "UTF-16 LE",
            Encoding::Utf16Be => "UTF-16 BE",
            Encoding::Windows1252 => "Windows-1252",
            Encoding::Iso8859_1 => "ISO 8859-1",
            Encoding::Ibm1145 => "1145",
            Encoding::Ibm037 => "037",
            Encoding::Ibm500 => "500",
            Encoding::Ibm1047 => "1047",
            Encoding::Ibm273 => "273",
            Encoding::Ibm280 => "280",
            Encoding::Ibm297 => "297",
            Encoding::Ibm285 => "285",
            Encoding::Iso8859_15 => "ISO 8859-15",
            Encoding::Windows1250 => "Windows-1250",
            Encoding::Windows1251 => "Windows-1251",
            Encoding::Dos437 => "DOS 437",
            Encoding::Dos850 => "DOS 850",
            Encoding::MacRoman => "Mac Roman",
        }
    }

    /// The name out of the menu: `EBCDIC 1145`.
    pub fn full_name(self) -> String {
        match self.is_ebcdic() {
            true => format!("EBCDIC {}", self.name()),
            false => self.name().to_string(),
        }
    }

    pub fn group(self) -> Group {
        match self {
            Encoding::Ascii
            | Encoding::Utf8
            | Encoding::Utf16Le
            | Encoding::Utf16Be
            | Encoding::Windows1252
            | Encoding::Iso8859_1 => Group::Common,
            Encoding::Iso8859_15
            | Encoding::Windows1250
            | Encoding::Windows1251
            | Encoding::Dos437
            | Encoding::Dos850
            | Encoding::MacRoman => Group::Other,
            _ => Group::Ebcdic,
        }
    }

    pub fn is_ebcdic(self) -> bool {
        self.group() == Group::Ebcdic
    }

    /// Whether a character can take several bytes.
    pub fn is_unicode(self) -> bool {
        self.table().is_none() && self != Encoding::Ascii
    }

    fn table(self) -> Option<&'static Table> {
        Some(match self {
            Encoding::Ascii | Encoding::Utf8 | Encoding::Utf16Le | Encoding::Utf16Be => {
                return None;
            }
            Encoding::Windows1252 => &tables::WINDOWS_1252,
            Encoding::Iso8859_1 => &tables::ISO_8859_1,
            Encoding::Ibm1145 => &tables::IBM_1145,
            Encoding::Ibm037 => &tables::IBM_037,
            Encoding::Ibm500 => &tables::IBM_500,
            Encoding::Ibm1047 => &tables::IBM_1047,
            Encoding::Ibm273 => &tables::IBM_273,
            Encoding::Ibm280 => &tables::IBM_280,
            Encoding::Ibm297 => &tables::IBM_297,
            Encoding::Ibm285 => &tables::IBM_285,
            Encoding::Iso8859_15 => &tables::ISO_8859_15,
            Encoding::Windows1250 => &tables::WINDOWS_1250,
            Encoding::Windows1251 => &tables::WINDOWS_1251,
            Encoding::Dos437 => &tables::DOS_437,
            Encoding::Dos850 => &tables::DOS_850,
            Encoding::MacRoman => &tables::MAC_ROMAN,
        })
    }

    /// The character of a byte on its own. In UTF-8 and UTF-16 only the ones of ASCII are known.
    fn char_of(self, byte: u8) -> Option<char> {
        match self.table() {
            Some(table) => Some(table[usize::from(byte)]).filter(|char| *char != '\u{fffd}'),
            None => byte.is_ascii().then(|| char::from(byte)),
        }
    }

    /// The kind of a byte without the ones around it, for the summaries of a whole file. In UTF-8
    /// and UTF-16 it is an approximation: a byte that is not ASCII counts as another character.
    pub fn class_of_byte(self, byte: u8) -> Class {
        class(self.char_of(byte), byte == 0)
    }

    /// The bytes of a text, or the first character that the encoding does not have.
    pub fn encode(self, text: &str) -> Result<Vec<u8>, char> {
        let mut bytes = Vec::with_capacity(text.len());
        for char in text.chars() {
            match self {
                Encoding::Utf8 => {
                    let mut buffer = [0; 4];
                    bytes.extend_from_slice(char.encode_utf8(&mut buffer).as_bytes());
                }
                Encoding::Utf16Le | Encoding::Utf16Be => {
                    let mut buffer = [0; 2];
                    for unit in char.encode_utf16(&mut buffer) {
                        bytes.extend(match self {
                            Encoding::Utf16Le => unit.to_le_bytes(),
                            _ => unit.to_be_bytes(),
                        });
                    }
                }
                _ => {
                    let byte = (0..=255).find(|byte| self.char_of(*byte) == Some(char));
                    bytes.push(byte.ok_or(char)?);
                }
            }
        }
        Ok(bytes)
    }
}

fn class(char: Option<char>, zero: bool) -> Class {
    match char {
        _ if zero => Class::Filler,
        Some(' ' | '\u{a0}') => Class::Filler,
        Some(char) if char.is_ascii_graphic() => Class::Text,
        Some(char) if char.is_control() => Class::Control,
        _ => Class::Other,
    }
}

/// Whether a character draws something by itself. The ones that change the direction of the text or
/// have no width would only confuse.
fn draws(char: char) -> bool {
    !char.is_control()
        && !matches!(char, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff0}'..='\u{fffb}'
            | '\u{e000}'..='\u{f8ff}' | '\u{e0000}'..='\u{10ffff}')
}

/// Some bytes of a file read as text.
#[derive(Debug, Clone, Copy)]
pub struct Text<'a> {
    pub encoding: Encoding,
    pub bytes: &'a [u8],
    /// The offset of the first byte in the file: UTF-16 pairs the bytes from the start of the file.
    pub offset: u64,
}

impl Text<'_> {
    /// The character that the byte at `index` belongs to.
    pub fn decode(&self, index: usize) -> Decoded {
        match self.encoding {
            Encoding::Utf8 => self.decode_utf8(index),
            Encoding::Utf16Le | Encoding::Utf16Be => self.decode_utf16(index),
            encoding => Decoded {
                first: index,
                len: 1,
                char: encoding.char_of(self.bytes[index]),
            },
        }
    }

    fn decode_utf8(&self, index: usize) -> Decoded {
        let alone = Decoded {
            first: index,
            len: 1,
            char: None,
        };
        let back = (0..4)
            .take_while(|back| *back <= index)
            .find(|back| self.bytes[index - back] & 0xc0 != 0x80);
        let Some(first) = back.map(|back| index - back) else {
            return alone;
        };
        let len = match self.bytes[first] {
            0..=0x7f => 1,
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => return alone,
        };
        let char = self
            .bytes
            .get(first..first + len)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|text| text.chars().next());
        match char {
            Some(char) if first + len > index => Decoded {
                first,
                len,
                char: Some(char),
            },
            _ => alone,
        }
    }

    fn decode_utf16(&self, index: usize) -> Decoded {
        let odd = (self.offset + index as u64) % 2 == 1;
        let alone = Decoded {
            first: index,
            len: 1,
            char: None,
        };
        let Some(first) = index.checked_sub(usize::from(odd)) else {
            return alone;
        };
        let unit = |at: usize| {
            let pair = [*self.bytes.get(at)?, *self.bytes.get(at + 1)?];
            Some(match self.encoding {
                Encoding::Utf16Le => u16::from_le_bytes(pair),
                _ => u16::from_be_bytes(pair),
            })
        };
        let Some(here) = unit(first) else {
            return alone;
        };
        let pair = |first: usize| {
            let units = [unit(first)?, unit(first + 2)?];
            let char = char::decode_utf16(units).next()?.ok()?;
            (char.len_utf16() == 2).then_some(Decoded {
                first,
                len: 4,
                char: Some(char),
            })
        };
        let whole = match here {
            0xd800..=0xdbff => pair(first),
            0xdc00..=0xdfff => first.checked_sub(2).and_then(pair),
            _ => None,
        };
        whole.unwrap_or(Decoded {
            first,
            len: 2,
            char: char::from_u32(u32::from(here)),
        })
    }

    /// What the byte at `index` shows and its kind.
    pub fn cell(&self, index: usize) -> (Glyph, Class) {
        let decoded = self.decode(index);
        let zero = decoded.char == Some('\0');
        let class = class(decoded.char, zero);
        let glyph = match decoded.char {
            _ if decoded.first != index => Glyph::Rest,
            Some('\u{a0}') => Glyph::Char(' ', decoded.len),
            Some(char) if draws(char) => Glyph::Char(char, decoded.len),
            _ => Glyph::Dot,
        };
        (glyph, class)
    }

    /// The bytes as a line of text, one place for each byte: for the previews.
    pub fn line(&self) -> String {
        (0..self.bytes.len())
            .map(|index| match self.cell(index).0 {
                Glyph::Char(char, _) => char,
                Glyph::Dot => '\u{b7}',
                Glyph::Rest => ' ',
            })
            .collect()
    }

    /// The characters of some of the bytes one after another, without the places of the bytes that
    /// only continue one.
    pub fn flowing(&self, range: std::ops::Range<usize>) -> String {
        let end = range.end.min(self.bytes.len());
        (range.start.min(end)..end)
            .filter_map(|index| match self.cell(index).0 {
                Glyph::Char(char, _) => Some(char),
                Glyph::Dot => Some('\u{b7}'),
                Glyph::Rest => None,
            })
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn text(encoding: Encoding, bytes: &[u8]) -> Text<'_> {
        Text {
            encoding,
            bytes,
            offset: 0,
        }
    }

    #[test]
    fn every_encoding_has_its_own_key_and_name() {
        for encoding in Encoding::ALL {
            assert_eq!(Encoding::parse(encoding.key()), Some(encoding));
            let same = |other: &Encoding| other.full_name() == encoding.full_name();
            assert_eq!(Encoding::ALL.iter().filter(|other| same(other)).count(), 1);
        }
        assert_eq!(Encoding::parse("klingon"), None);
        assert_eq!(Encoding::Ibm1145.full_name(), "EBCDIC 1145");
    }

    #[test]
    fn the_spanish_page_has_its_letters() {
        let line = |encoding, bytes: &[u8]| text(encoding, bytes).line();
        let coruna = [0xc3, 0xd6, 0xd9, 0xe4, 0x7b, 0xc1];
        assert_eq!(line(Encoding::Ibm1145, &coruna), "CORUÑA");
        assert_eq!(line(Encoding::Ibm037, &coruna), "CORU#A");
        assert_eq!(Encoding::Ibm1145.encode("CORUÑA").unwrap(), coruna);
        // The euro took the place of the currency sign.
        assert_eq!(line(Encoding::Ibm1145, &[0x9f]), "€");
        assert_eq!(line(Encoding::Windows1252, &[0x80, 0xf1]), "€ñ");
        assert_eq!(line(Encoding::Iso8859_15, &[0xa4]), "€");
        assert_eq!(line(Encoding::MacRoman, &[0xdb, 0x96]), "€ñ");
        assert_eq!(line(Encoding::Dos850, &[0xa4]), "ñ");
        assert_eq!(line(Encoding::Windows1251, &[0xcc, 0xe8, 0xf0]), "Мир");
        assert_eq!(line(Encoding::Windows1250, &[0xa3]), "Ł");
    }

    #[test]
    fn digits_and_letters_are_the_same_in_every_ebcdic_page() {
        for encoding in Encoding::ALL.into_iter().filter(|e| e.is_ebcdic()) {
            let bytes = encoding.encode("AZaz09 ").unwrap();
            assert_eq!(bytes, [0xc1, 0xe9, 0x81, 0xa9, 0xf0, 0xf9, 0x40]);
        }
    }

    #[test]
    fn a_character_out_of_the_encoding_says_which() {
        assert_eq!(Encoding::Ascii.encode("niño"), Err('ñ'));
        assert_eq!(Encoding::Iso8859_1.encode("5 €"), Err('€'));
        assert_eq!(
            Encoding::Utf16Le.encode("A€").unwrap(),
            [0x41, 0, 0xac, 0x20]
        );
        assert_eq!(Encoding::Utf16Be.encode("A").unwrap(), [0, 0x41]);
    }

    #[test]
    fn what_is_written_reads_back() {
        for encoding in Encoding::ALL {
            let bytes = encoding.encode("Hex 0.1").unwrap();
            let read: String = text(encoding, &bytes)
                .line()
                .chars()
                .step_by(bytes.len() / 7)
                .collect();
            assert_eq!(read, "Hex 0.1", "{}", encoding.key());
        }
    }

    #[test]
    fn the_kind_of_a_byte_depends_on_the_encoding() {
        assert_eq!(Encoding::Ibm1145.class_of_byte(0x40), Class::Filler);
        assert_eq!(Encoding::Ascii.class_of_byte(0x40), Class::Text);
        assert_eq!(Encoding::Ibm1145.class_of_byte(0xc1), Class::Text);
        assert_eq!(Encoding::Ascii.class_of_byte(0xc1), Class::Other);
        assert_eq!(Encoding::Ibm1145.class_of_byte(0x7b), Class::Other);
        assert_eq!(Encoding::Ascii.class_of_byte(0), Class::Filler);
        assert_eq!(Encoding::Ascii.class_of_byte(0x0a), Class::Control);
        assert_eq!(Encoding::Ascii.class_of_byte(0x7f), Class::Control);
    }

    #[test]
    fn a_character_of_several_bytes_shows_once() {
        let bytes = "añ€😀".as_bytes();
        let utf8 = text(Encoding::Utf8, bytes);
        assert_eq!(utf8.cell(0), (Glyph::Char('a', 1), Class::Text));
        assert_eq!(utf8.cell(1), (Glyph::Char('ñ', 2), Class::Other));
        assert_eq!(utf8.cell(2), (Glyph::Rest, Class::Other));
        assert_eq!(utf8.decode(5).char, Some('€'));
        assert_eq!(utf8.decode(9), utf8.decode(6));
        assert_eq!(utf8.flowing(0..100), "añ€😀");
        for encoding in [Encoding::Utf16Le, Encoding::Utf16Be] {
            let bytes = encoding.encode("ñ😀").unwrap();
            let utf16 = text(encoding, &bytes);
            assert_eq!(utf16.cell(0), (Glyph::Char('ñ', 2), Class::Other));
            for index in 2..6 {
                assert_eq!(utf16.decode(index).char, Some('😀'));
                assert_eq!(utf16.decode(index).first, 2);
            }
        }
    }

    #[test]
    fn broken_text_never_panics() {
        for encoding in Encoding::ALL {
            for offset in 0..2 {
                let bytes: Vec<u8> = (0..=255).chain([0xf0, 0x9f, 0xd8]).collect();
                let text = Text {
                    encoding,
                    bytes: &bytes,
                    offset,
                };
                assert_eq!(text.line().chars().count(), bytes.len());
                for index in 0..bytes.len() {
                    let decoded = text.decode(index);
                    assert!((decoded.first..decoded.first + decoded.len).contains(&index));
                }
            }
        }
        let cut = text(Encoding::Utf8, &[0xe2, 0x82]);
        assert_eq!(cut.cell(0), (Glyph::Dot, Class::Other));
        assert_eq!(cut.cell(1), (Glyph::Dot, Class::Other));
        // A continuation byte that belongs to nothing.
        assert_eq!(text(Encoding::Utf8, b"a\x80").decode(1).first, 1);
    }

    #[test]
    fn utf16_pairs_from_the_start_of_the_file() {
        let odd = Text {
            encoding: Encoding::Utf16Le,
            bytes: &[0, 0x41, 0, 0x42, 0],
            offset: 7,
        };
        assert_eq!(odd.cell(0), (Glyph::Dot, Class::Other));
        assert_eq!(odd.cell(1).0, Glyph::Char('A', 2));
        assert_eq!(odd.cell(2).0, Glyph::Rest);
    }

    #[test]
    fn what_has_no_drawing_is_a_dot() {
        let bom = text(Encoding::Utf8, "\u{feff}a".as_bytes()).cell(0);
        assert_eq!(bom, (Glyph::Dot, Class::Other));
        assert_eq!(text(Encoding::Ascii, b"\n").cell(0).0, Glyph::Dot);
        // The space that does not break looks like any other.
        let hard = text(Encoding::Iso8859_1, &[0xa0]).cell(0);
        assert_eq!(hard, (Glyph::Char(' ', 1), Class::Filler));
    }
}
