//! The formats that some bytes are copied in.

use std::fmt::Write as _;

use crate::encoding::{Encoding, Text};

/// How many bytes each line of an array has.
const ARRAY_ROW: usize = 12;

/// The formats to copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyFormat {
    Hex,
    Text,
    Base64,
    CArray,
    RustArray,
}

/// Writes `bytes` in a format. `uppercase` is for the digits from A to F.
pub fn copy(bytes: &[u8], format: CopyFormat, encoding: Encoding, uppercase: bool) -> String {
    match format {
        CopyFormat::Hex => {
            let mut text = String::with_capacity(bytes.len() * 3);
            for byte in bytes {
                if !text.is_empty() {
                    text.push(' ');
                }
                push_hex(&mut text, *byte, uppercase);
            }
            text
        }
        CopyFormat::Text => plain(bytes, encoding),
        CopyFormat::Base64 => base64(bytes),
        CopyFormat::CArray => format!(
            "unsigned char data[{}] = {{\n{}}};\n",
            bytes.len(),
            array(bytes, uppercase)
        ),
        CopyFormat::RustArray => format!(
            "const DATA: [u8; {}] = [\n{}];\n",
            bytes.len(),
            array(bytes, uppercase)
        ),
    }
}

/// The two digits of a byte.
pub fn push_hex(text: &mut String, byte: u8, uppercase: bool) {
    let digits: &[u8; 16] = match uppercase {
        true => b"0123456789ABCDEF",
        false => b"0123456789abcdef",
    };
    text.push(char::from(digits[usize::from(byte >> 4)]));
    text.push(char::from(digits[usize::from(byte & 0x0f)]));
}

/// The text without what cannot be read: a dot for each control code or byte without a meaning. The
/// ends of the lines and the tabs stay.
fn plain(bytes: &[u8], encoding: Encoding) -> String {
    let text = Text {
        encoding,
        bytes,
        offset: 0,
    };
    let mut plain = String::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let decoded = text.decode(index);
        plain.push(match decoded.char {
            // The end of a line in EBCDIC.
            Some('\u{85}') => '\n',
            Some(char @ ('\n' | '\r' | '\t')) => char,
            Some(char) if !char.is_control() => char,
            _ => '.',
        });
        index = decoded.first + decoded.len;
    }
    plain
}

fn array(bytes: &[u8], uppercase: bool) -> String {
    let mut text = String::with_capacity(bytes.len() * 6);
    for row in bytes.chunks(ARRAY_ROW) {
        text.push_str("   ");
        for byte in row {
            text.push_str(" 0x");
            push_hex(&mut text, *byte, uppercase);
            text.push(',');
        }
        text.push('\n');
    }
    text
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut group = [0; 3];
        group[..chunk.len()].copy_from_slice(chunk);
        let bits = u32::from_be_bytes([0, group[0], group[1], group[2]]);
        for place in 0..4 {
            text.push(match place <= chunk.len() {
                true => char::from(DIGITS[(bits >> (18 - 6 * place) & 0x3f) as usize]),
                false => '=',
            });
        }
    }
    text
}

/// An offset as it is written everywhere: at least eight digits.
pub fn offset(value: u64, uppercase: bool) -> String {
    let mut text = String::new();
    // Writing to a string never fails.
    let _ = match uppercase {
        true => write!(text, "{value:08X}"),
        false => write!(text, "{value:08x}"),
    };
    text
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn hex_and_offsets_follow_the_case() {
        let hex = |upper| copy(&[0xc3, 0x0a], CopyFormat::Hex, Encoding::Ascii, upper);
        assert_eq!(hex(true), "C3 0A");
        assert_eq!(hex(false), "c3 0a");
        assert_eq!(offset(0x1a0, true), "000001A0");
        assert_eq!(offset(0x1_2345_678a, false), "12345678a");
    }

    #[test]
    fn text_keeps_the_lines_and_hides_the_rest() {
        let text = |bytes: &[u8], encoding| copy(bytes, CopyFormat::Text, encoding, true);
        assert_eq!(
            text(b"a\tb\r\nc\0\x01\xf1", Encoding::Ascii),
            "a\tb\r\nc..."
        );
        assert_eq!(text(&[0xc1, 0x15, 0xc2, 0x25], Encoding::Ibm1145), "A\nB\n");
        assert_eq!(text("ñ€😀\u{1}".as_bytes(), Encoding::Utf8), "ñ€😀.");
        let wide = Encoding::Utf16Be.encode("ñ😀");
        assert_eq!(text(&wide.unwrap_or_default(), Encoding::Utf16Be), "ñ😀");
    }

    #[test]
    fn base64_of_every_length() {
        let base64 = |bytes: &[u8]| copy(bytes, CopyFormat::Base64, Encoding::Ascii, true);
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn arrays_say_their_length() {
        let bytes: Vec<u8> = (0..13).collect();
        let c = copy(&bytes, CopyFormat::CArray, Encoding::Ascii, true);
        assert!(c.starts_with("unsigned char data[13] = {\n    0x00, 0x01,"));
        assert!(c.ends_with("0x0B,\n    0x0C,\n};\n"), "{c}");
        let rust = copy(&[1], CopyFormat::RustArray, Encoding::Ascii, true);
        assert_eq!(rust, "const DATA: [u8; 1] = [\n    0x01,\n];\n");
    }
}
