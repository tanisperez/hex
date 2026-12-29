//! What to look for: a text, some bytes or a number.

use thiserror::Error;

use crate::encoding::Encoding;
use crate::inspect::ByteOrder;

/// How the query is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PatternKind {
    #[default]
    Text,
    Hex,
    Number,
}

/// Why a query is not something to look for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PatternError {
    #[error("the encoding has no {0:?}")]
    NotInEncoding(char),
    #[error("not pairs of hexadecimal digits")]
    NotHex,
    #[error("not an integer of 64 bits")]
    NotNumber,
}

/// The bytes that a query stands for. An empty query is no bytes.
pub fn parse(
    query: &str,
    kind: PatternKind,
    encoding: Encoding,
    order: ByteOrder,
) -> Result<Vec<u8>, PatternError> {
    match kind {
        PatternKind::Text => encoding.encode(query).map_err(PatternError::NotInEncoding),
        PatternKind::Hex => hex(query).ok_or(PatternError::NotHex),
        PatternKind::Number if query.trim().is_empty() => Ok(Vec::new()),
        PatternKind::Number => number(query.trim(), order).ok_or(PatternError::NotNumber),
    }
}

/// `C3 D6`, `c3d6`, `0xC3 0xD6` or `C3,D6`.
fn hex(query: &str) -> Option<Vec<u8>> {
    let query = query.replace("0x", " ").replace("0X", " ");
    let mut bytes = Vec::new();
    for part in query.split(|char: char| char.is_whitespace() || char == ',') {
        if !part.is_ascii() || part.len() % 2 == 1 {
            return None;
        }
        for start in (0..part.len()).step_by(2) {
            let pair = &part[start..start + 2];
            if !pair.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return None;
            }
            bytes.push(u8::from_str_radix(pair, 16).ok()?);
        }
    }
    Some(bytes)
}

/// The number in the fewest bytes a program would store it in: 2, 4 or 8.
fn number(text: &str, order: ByteOrder) -> Option<Vec<u8>> {
    let value: i128 = text.parse().ok()?;
    let fits = |bits: u32| (-(1i128 << (bits - 1))..1i128 << bits).contains(&value);
    let size = [2, 4, 8].into_iter().find(|size| fits(size * 8))?;
    let bytes = value.to_le_bytes()[..size as usize].to_vec();
    Some(match order {
        ByteOrder::Little => bytes,
        ByteOrder::Big => bytes.into_iter().rev().collect(),
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn big(query: &str, kind: PatternKind) -> Result<Vec<u8>, PatternError> {
        parse(query, kind, Encoding::Ibm1145, ByteOrder::Big)
    }

    #[test]
    fn a_text_is_written_in_the_encoding_of_the_file() {
        let coruna = vec![0xc3, 0xd6, 0xd9, 0xe4, 0x7b, 0xc1];
        assert_eq!(big("CORUÑA", PatternKind::Text), Ok(coruna));
        assert_eq!(
            big("日", PatternKind::Text),
            Err(PatternError::NotInEncoding('日'))
        );
    }

    #[test]
    fn bytes_in_every_style() {
        for query in ["C3 D6", "c3d6", "0xC3 0xD6", "0xC3,0xD6", " C3  D6 "] {
            assert_eq!(
                big(query, PatternKind::Hex),
                Ok(vec![0xc3, 0xd6]),
                "{query}"
            );
        }
        for query in ["C", "C3 D", "GG", "ñ", "+1"] {
            assert_eq!(big(query, PatternKind::Hex), Err(PatternError::NotHex));
        }
        assert_eq!(big("", PatternKind::Hex), Ok(vec![]));
    }

    #[test]
    fn a_number_takes_the_fewest_bytes() {
        assert_eq!(big("258", PatternKind::Number), Ok(vec![1, 2]));
        assert_eq!(big("65535", PatternKind::Number), Ok(vec![0xff, 0xff]));
        assert_eq!(big("65536", PatternKind::Number), Ok(vec![0, 1, 0, 0]));
        assert_eq!(big("-2", PatternKind::Number), Ok(vec![0xff, 0xfe]));
        let little = parse(
            "258",
            PatternKind::Number,
            Encoding::Ascii,
            ByteOrder::Little,
        );
        assert_eq!(little, Ok(vec![2, 1]));
        let largest = u64::MAX.to_string();
        assert_eq!(big(&largest, PatternKind::Number), Ok(vec![0xff; 8]));
        for query in ["18446744073709551616", "1.5", "x"] {
            assert_eq!(
                big(query, PatternKind::Number),
                Err(PatternError::NotNumber)
            );
        }
        assert_eq!(big(" ", PatternKind::Number), Ok(vec![]));
    }
}
