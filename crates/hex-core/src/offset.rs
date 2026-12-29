//! What is typed to go to an offset.

/// Reads `0x1A0`, `416`, `+64` and `-16` from the cursor, and `end-80` from the end. A number with
/// a letter of the hexadecimal digits is hexadecimal. `None` when it is not an offset of a file of
/// `len` bytes.
pub fn parse(text: &str, cursor: u64, len: u64) -> Option<u64> {
    let text = text.trim().to_lowercase();
    let from_end = ["end", "fine", "fin"]
        .iter()
        .find_map(|word| text.strip_prefix(word));
    let offset = if let Some(rest) = from_end {
        match rest.trim() {
            "" => len.checked_sub(1)?,
            rest => len.checked_sub(number(rest.strip_prefix('-')?)?)?,
        }
    } else if let Some(more) = text.strip_prefix('+') {
        cursor.checked_add(number(more)?)?
    } else if let Some(less) = text.strip_prefix('-') {
        cursor.checked_sub(number(less)?)?
    } else {
        number(&text)?
    };
    (offset < len).then_some(offset)
}

fn number(text: &str) -> Option<u64> {
    let text: String = text
        .chars()
        .filter(|char| !matches!(char, ' ' | '_'))
        .collect();
    // `from_str_radix` takes a sign.
    if text.starts_with(['+', '-']) {
        return None;
    }
    if let Some(digits) = text.strip_prefix("0x") {
        return u64::from_str_radix(digits, 16).ok();
    }
    text.parse()
        .ok()
        .or_else(|| u64::from_str_radix(text.strip_suffix('h').unwrap_or(&text), 16).ok())
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn every_way_to_write_an_offset() {
        let go = |text| parse(text, 100, 1000);
        assert_eq!(go("0x1A0"), Some(416));
        assert_eq!(go(" 416 "), Some(416));
        assert_eq!(go("1a0"), Some(416));
        assert_eq!(go("1A0h"), Some(416));
        assert_eq!(go("+64"), Some(164));
        assert_eq!(go("+0x10"), Some(116));
        assert_eq!(go("-16"), Some(84));
        assert_eq!(go("end"), Some(999));
        assert_eq!(go("fin-80"), Some(920));
        assert_eq!(go("fine - 1"), Some(999));
    }

    #[test]
    fn what_is_not_in_the_file() {
        let go = |text| parse(text, 100, 1000);
        for text in [
            "", "1000", "-101", "+900", "end-1001", "end+1", "zz", "+-5", "0x",
        ] {
            assert_eq!(go(text), None, "{text:?}");
        }
        assert_eq!(parse("0", 0, 0), None);
        assert_eq!(parse("+0xffffffffffffffff", 5, 10), None);
    }
}
