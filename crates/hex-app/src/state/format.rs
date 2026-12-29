//! Numbers and dates as text, in the language of the app.

use chrono::DateTime;
use hex_core::{Counts, Value};
use rust_i18n::t;
use telaio_app::number::{format_decimal, format_integer};

use super::locale::plural;

/// `-1.013.044`, whatever its size.
pub fn integer(value: i128) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let magnitude = value.unsigned_abs();
    if let Ok(small) = u64::try_from(magnitude) {
        return format!("{sign}{}", format_integer(small));
    }
    // Longer than what the system formats: the same separator, by hand.
    let sample = format_integer(1_000_000u64);
    let separator = sample.chars().find(|char| !char.is_ascii_digit());
    let digits = magnitude.to_string();
    let mut text = String::from(sign);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.extend(separator);
        }
        text.push(digit);
    }
    text
}

/// A float with at most `digits` figures, without the zeros at its end. The very large and the very
/// small ones have an exponent.
pub fn float(value: f64, digits: usize) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "\u{221e}" } else { "-\u{221e}" }.into();
    }
    // The decimal separator of the language.
    let sample = format_decimal(0.5, 1);
    let separator = sample.trim_matches(|char: char| char.is_ascii_digit());
    figures(value, digits).replace('.', separator)
}

fn figures(value: f64, digits: usize) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let scientific = format!("{:.*e}", digits - 1, value);
    let (figures, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let trim = |text: &str| match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_string(),
        false => text.to_string(),
    };
    match exponent {
        -5..=14 => {
            let decimals = usize::try_from(digits as i32 - 1 - exponent).unwrap_or(0);
            trim(&format!("{value:.decimals$}"))
        }
        _ => format!("{}e{exponent:+}", trim(figures)),
    }
}

/// `46 %` or `46%`, as each language writes it.
pub fn percent(share: f64) -> String {
    t!("number.percent", value = (share * 100.0).round() as u64).into_owned()
}

/// `4 bytes changed, 2 inserted`: what is not saved. Empty when the file is the same.
pub fn changes(counts: Counts) -> String {
    let parts = [
        ("changes.changed", counts.changed),
        ("changes.inserted", counts.inserted),
        ("changes.removed", counts.removed),
    ];
    let parts: Vec<String> = parts
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(key, count)| plural(key, count as usize))
        .collect();
    parts.join(", ")
}

/// `4 unsaved bytes`, for a sentence.
pub fn unsaved(counts: Counts) -> String {
    plural("changes.unsaved", counts.total() as usize)
}

/// A value of the inspector. `None` when the bytes are not one.
pub fn value(value: &Value) -> Option<String> {
    Some(match value {
        Value::Bits(byte) => format!("{:04b} {:04b}", byte >> 4, byte & 0x0f),
        Value::Character(' ') => t!("inspector.space").into_owned(),
        Value::Character(char) => char.to_string(),
        Value::Integer(number) => integer(*number),
        Value::Float(number, digits) => float(*number, *digits),
        Value::Seconds(seconds) => DateTime::from_timestamp(*seconds, 0)?
            .format(&t!("date.format"))
            .to_string(),
        Value::Control | Value::OutOfTable | Value::Invalid => return None,
    })
}

/// A value of the inspector as another program reads it: no separators, and a point in the floats.
pub fn plain(shown: &Value) -> Option<String> {
    match shown {
        Value::Character(char) => Some(char.to_string()),
        Value::Integer(number) => Some(number.to_string()),
        Value::Float(number, digits) if number.is_finite() => Some(figures(*number, *digits)),
        shown => value(shown),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn integers_of_any_size() {
        assert_eq!(integer(-15), "-15");
        assert_eq!(integer(17_433_699), "17,433,699");
        let largest = 10i128.pow(31) - 1;
        assert_eq!(
            integer(-largest),
            "-9,999,999,999,999,999,999,999,999,999,999"
        );
    }

    #[test]
    fn floats_show_what_they_are_worth() {
        assert_eq!(float(0.0, 7), "0");
        assert_eq!(float(1.0, 7), "1");
        assert_eq!(float(-118.625, 7), "-118.625");
        assert_eq!(float(f64::from(0.1f32), 7), "0.1");
        assert_eq!(float(1.490982e-42, 7), "1.490982e-42");
        assert_eq!(float(-7.060276062e240, 10), "-7.060276062e+240");
        assert_eq!(float(100_000.0, 7), "100000");
        assert_eq!(float(f64::NAN, 7), "NaN");
        assert_eq!(float(f64::NEG_INFINITY, 7), "-\u{221e}");
    }

    #[test]
    fn values_as_the_inspector_shows_them() {
        let text = |shown: Value| value(&shown).unwrap_or_default();
        assert_eq!(text(Value::Bits(0xa5)), "1010 0101");
        assert_eq!(text(Value::Seconds(1064)), "1970-01-01 00:17:44");
        assert_eq!(text(Value::Character(' ')), "space");
        assert_eq!(value(&Value::Invalid), None);
    }

    #[test]
    fn values_as_they_are_copied() {
        let text = |shown: Value| plain(&shown).unwrap_or_default();
        assert_eq!(text(Value::Integer(-1_013_044)), "-1013044");
        assert_eq!(text(Value::Float(-118.625, 7)), "-118.625");
        assert_eq!(text(Value::Character(' ')), " ");
        assert_eq!(text(Value::Bits(0xa5)), "1010 0101");
        assert_eq!(plain(&Value::Invalid), None);
    }

    #[test]
    fn what_is_not_saved() {
        let counts = |changed, inserted, removed| Counts {
            changed,
            inserted,
            removed,
        };
        assert_eq!(changes(counts(4, 0, 0)), "4 bytes changed");
        assert_eq!(changes(counts(1, 0, 3)), "1 byte changed, 3 bytes removed");
        assert_eq!(changes(Counts::default()), "");
    }

    #[test]
    fn a_share_is_rounded() {
        assert_eq!(percent(0.456), "46%");
    }
}
