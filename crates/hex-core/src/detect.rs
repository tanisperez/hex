//! What the first bytes of a file say about its encoding.

use crate::encoding::Encoding;

/// Fewer bytes than these say nothing.
const MIN_SAMPLE: usize = 32;
/// The share of readable bytes from which a file may be EBCDIC.
const EBCDIC_SHARE: f64 = 0.65;
/// How much better than ASCII it has to read.
const EBCDIC_MARGIN: f64 = 0.25;
/// The letters and digits it needs, so a file of only `@` is not one.
const EBCDIC_WORDS: f64 = 0.1;

/// The encoding of the mark (BOM) some files start with.
pub fn mark(bytes: &[u8]) -> Option<Encoding> {
    match bytes {
        [0xef, 0xbb, 0xbf, ..] => Some(Encoding::Utf8),
        // UTF-32 LE starts like UTF-16 LE.
        [0xff, 0xfe, 0, 0, ..] => None,
        [0xff, 0xfe, ..] => Some(Encoding::Utf16Le),
        [0xfe, 0xff, ..] => Some(Encoding::Utf16Be),
        _ => None,
    }
}

/// The share of letters, digits, spaces and common signs that `sample` has in EBCDIC, from 0 to 1,
/// when it looks like EBCDIC and not like ASCII.
pub fn ebcdic(sample: &[u8]) -> Option<f64> {
    if sample.len() < MIN_SAMPLE {
        return None;
    }
    let share = |encoding: Encoding, is: fn(char) -> bool| {
        // The bytes of these letters are the same in every page.
        let table: Vec<bool> = (0..=255)
            .map(|byte| {
                let one = [byte];
                let text = crate::encoding::Text {
                    encoding,
                    bytes: &one,
                    offset: 0,
                };
                text.decode(0).char.is_some_and(is)
            })
            .collect();
        let count = sample.iter().filter(|byte| table[usize::from(**byte)]);
        count.count() as f64 / sample.len() as f64
    };
    let word = |char: char| char.is_ascii_alphanumeric();
    // `@` in ASCII is the space of EBCDIC.
    let ascii = |char: char| (char.is_ascii_graphic() && char != '@') || " \n\r\t".contains(char);
    let ebcdic = |char: char| char.is_ascii_alphanumeric() || " .,;:-/&()'*+=".contains(char);
    let found = share(Encoding::Ibm037, ebcdic);
    let looks = found >= EBCDIC_SHARE
        && found - share(Encoding::Ascii, ascii) >= EBCDIC_MARGIN
        && share(Encoding::Ibm037, word) >= EBCDIC_WORDS;
    looks.then_some(found)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn marks_at_the_start() {
        assert_eq!(mark(b"\xef\xbb\xbfhola"), Some(Encoding::Utf8));
        assert_eq!(mark(b"\xff\xfeh\0"), Some(Encoding::Utf16Le));
        assert_eq!(mark(b"\xfe\xff\0h"), Some(Encoding::Utf16Be));
        assert_eq!(mark(b"\xff\xfe\0\0h\0\0\0"), None, "UTF-32");
        assert_eq!(mark(b"hola"), None);
        assert_eq!(mark(b""), None);
    }

    #[test]
    fn a_file_of_a_mainframe_is_noticed() {
        let mut record = Encoding::Ibm1145
            .encode("100423NÚÑEZ RIVAS, BREIXO      OURENSE         ")
            .unwrap();
        record.extend([0, 2, 0x11, 0x9c, 0, 0, 0x04, 0x28, 0x93, 0x6c]);
        assert!(ebcdic(&record).unwrap() > 0.7);
    }

    #[test]
    fn other_files_are_not() {
        let ascii = b"The quick brown fox jumps over the lazy dog, twice.";
        assert_eq!(ebcdic(ascii), None);
        assert_eq!(
            ebcdic("Ñandú, pingüino, cigüeña y más aves".as_bytes()),
            None
        );
        let every: Vec<u8> = (0..=255).collect();
        assert_eq!(ebcdic(&every), None);
        assert_eq!(ebcdic(&[0; 100]), None);
        assert_eq!(ebcdic(&[0x40; 100]), None, "only @");
        assert_eq!(ebcdic(&[0xc1; 10]), None, "too short");
    }
}
