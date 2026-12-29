//! The numbers of a mainframe.

/// The most digits of a packed or zoned number, as in COBOL.
const MAX_DIGITS: usize = 31;

/// A packed decimal (COMP-3): two digits in each byte and the sign in the last half. `C`, `F`, `A`
/// and `E` are positive, `D` and `B` negative.
pub fn packed(bytes: &[u8]) -> Option<i128> {
    let digits = (bytes.len() * 2).checked_sub(1)?;
    if digits > MAX_DIGITS {
        return None;
    }
    let mut halves = bytes.iter().flat_map(|byte| [byte >> 4, byte & 0x0f]);
    let mut value = 0;
    for digit in halves.by_ref().take(digits) {
        value = with_digit(value, digit)?;
    }
    signed(value, halves.next()?)
}

/// A zoned decimal (DISPLAY): a digit in each byte after an `F`, and the sign before the last one.
pub fn zoned(bytes: &[u8]) -> Option<i128> {
    let (last, before) = bytes.split_last()?;
    if bytes.len() > MAX_DIGITS || before.iter().any(|byte| byte >> 4 != 0x0f) {
        return None;
    }
    let value = bytes
        .iter()
        .try_fold(0, |value, byte| with_digit(value, byte & 0x0f))?;
    signed(value, last >> 4)
}

/// Writes a number as [`packed`] in the size of `now`, whose sign stays when it is the same: `F` and
/// `C` are both positive. `None` when it has more digits.
pub fn to_packed(value: i128, now: &[u8]) -> Option<Vec<u8>> {
    let digits = (now.len() * 2)
        .checked_sub(1)
        .filter(|digits| *digits <= MAX_DIGITS)?;
    let mut halves = digits_of(value, digits)?;
    halves.push(sign(value, now.last()? & 0x0f));
    Some(
        halves
            .chunks(2)
            .map(|pair| pair[0] << 4 | pair[1])
            .collect(),
    )
}

/// The same for [`zoned`].
pub fn to_zoned(value: i128, now: &[u8]) -> Option<Vec<u8>> {
    if now.is_empty() || now.len() > MAX_DIGITS {
        return None;
    }
    let mut bytes: Vec<u8> = digits_of(value, now.len())?
        .into_iter()
        .map(|digit| 0xf0 | digit)
        .collect();
    let last = bytes.last_mut()?;
    *last = sign(value, now.last()? >> 4) << 4 | (*last & 0x0f);
    Some(bytes)
}

/// Exactly `count` digits, with zeros before.
fn digits_of(value: i128, count: usize) -> Option<Vec<u8>> {
    let mut rest = value.unsigned_abs();
    let mut digits = vec![0; count];
    for digit in digits.iter_mut().rev() {
        *digit = (rest % 10) as u8;
        rest /= 10;
    }
    (rest == 0).then_some(digits)
}

/// The sign of `value`: the one of now when it says the same.
fn sign(value: i128, now: u8) -> u8 {
    match now {
        0x0b | 0x0d if value < 0 => now,
        0x0a | 0x0c | 0x0e | 0x0f if value >= 0 => now,
        _ if value < 0 => 0x0d,
        _ => 0x0c,
    }
}

fn with_digit(value: i128, digit: u8) -> Option<i128> {
    (digit <= 9).then(|| value * 10 + i128::from(digit))
}

fn signed(value: i128, sign: u8) -> Option<i128> {
    match sign {
        0x0b | 0x0d => Some(-value),
        0x0a..=0x0f => Some(value),
        _ => None,
    }
}

/// The hexadecimal float of 32 bits: a sign, an exponent of 16 and a fraction of 24 bits.
pub fn ibm_float(bytes: [u8; 4]) -> f64 {
    let word = u32::from_be_bytes(bytes);
    let fraction = f64::from(word & 0x00ff_ffff) / f64::from(1 << 24);
    let exponent = i32::from(bytes[0] & 0x7f) - 64;
    let value = fraction * 16f64.powi(exponent);
    if word >> 31 == 1 { -value } else { value }
}

/// The nearest [`ibm_float`], or `None` when it is too large. One that is too small is zero.
pub fn to_ibm_float(value: f64) -> Option<[u8; 4]> {
    if !value.is_finite() {
        return None;
    }
    let mut fraction = value.abs();
    if fraction == 0.0 {
        return Some([0; 4]);
    }
    let mut exponent = 64;
    while fraction >= 1.0 {
        fraction /= 16.0;
        exponent += 1;
    }
    while fraction < 1.0 / 16.0 {
        fraction *= 16.0;
        exponent -= 1;
    }
    let mut word = (fraction * f64::from(1 << 24)).round() as u32;
    if word == 1 << 24 {
        // Rounded up to one more digit.
        word >>= 4;
        exponent += 1;
    }
    match exponent {
        128.. => None,
        ..0 => Some([0; 4]),
        _ => {
            let sign = u32::from(value < 0.0) << 31;
            Some((sign | (exponent as u32) << 24 | word).to_be_bytes())
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn packed_decimals() {
        assert_eq!(packed(&[0, 0, 0x04, 0x28, 0x93, 0x6c]), Some(428_936));
        assert_eq!(packed(&[0x12, 0x3d]), Some(-123));
        assert_eq!(packed(&[0x12, 0x3f]), Some(123));
        assert_eq!(packed(&[0x0c]), Some(0));
        assert_eq!(packed(&[0x12, 0x34]), None, "without a sign");
        assert_eq!(packed(&[0xa2, 0x3c]), None, "not a digit");
        assert_eq!(packed(&[]), None);
        let mut largest = [0x99; 16];
        largest[15] = 0x9c;
        assert_eq!(packed(&largest), Some(10i128.pow(31) - 1));
        assert_eq!(packed(&[0x0c; 17]), None, "too long");
    }

    #[test]
    fn zoned_decimals() {
        assert_eq!(zoned(&[0xf1, 0xf2, 0xf3]), Some(123));
        assert_eq!(zoned(&[0xf1, 0xf2, 0xd3]), Some(-123));
        assert_eq!(zoned(&[0xf1, 0xf2, 0xc3]), Some(123));
        assert_eq!(zoned(&[0xf1, 0xc2, 0xc3]), None);
        assert_eq!(zoned(&[0x31, 0x32]), None, "ASCII digits");
        assert_eq!(zoned(&[]), None);
    }

    #[test]
    fn hexadecimal_floats() {
        assert_eq!(ibm_float([0x41, 0x10, 0, 0]), 1.0);
        assert_eq!(ibm_float([0xc2, 0x76, 0xa0, 0]), -118.625);
        assert_eq!(ibm_float([0; 4]), 0.0);
    }

    #[test]
    fn decimals_are_written_in_the_same_size() {
        let six = [0, 0, 0x04, 0x28, 0x93, 0x6c];
        let written = to_packed(52_500, &six).unwrap_or_default();
        assert_eq!(written, [0, 0, 0, 0x52, 0x50, 0x0c]);
        assert_eq!(to_packed(-7, &[0x12, 0x3f]), Some(vec![0x00, 0x7d]));
        assert_eq!(to_packed(7, &[0x12, 0x3f]), Some(vec![0x00, 0x7f]), "its F");
        assert_eq!(to_packed(1000, &[0x12, 0x3f]), None, "one digit more");
        assert_eq!(to_packed(0, &[]), None);
        assert_eq!(
            to_zoned(45, &[0xf1, 0xf2, 0xf3]),
            Some(vec![0xf0, 0xf4, 0xf5])
        );
        assert_eq!(
            to_zoned(-45, &[0xf1, 0xf2, 0xc3]),
            Some(vec![0xf0, 0xf4, 0xd5])
        );
        assert_eq!(to_zoned(4567, &[0xf1, 0xf2, 0xc3]), None);
        for value in [0, 9, -10i128.pow(31) + 1] {
            let bytes = to_packed(value, &[0x0c; 16]).unwrap_or_default();
            assert_eq!(packed(&bytes), Some(value));
        }
    }

    #[test]
    fn hexadecimal_floats_are_written_back() {
        assert_eq!(to_ibm_float(1.0), Some([0x41, 0x10, 0, 0]));
        assert_eq!(to_ibm_float(-118.625), Some([0xc2, 0x76, 0xa0, 0]));
        assert_eq!(to_ibm_float(0.0), Some([0; 4]));
        assert_eq!(to_ibm_float(1e300), None);
        assert_eq!(to_ibm_float(1e-300), Some([0; 4]));
        assert_eq!(to_ibm_float(f64::NAN), None);
        // It has one digit less right after a power of 16.
        for value in [0.1, 255.999_999_99, 7.2e75, 5.5e-79, 123_456.0] {
            let bytes = to_ibm_float(value).unwrap_or_default();
            let share = ibm_float(bytes) / value;
            assert!((share - 1.0).abs() < 1e-6, "{value}: {share}");
        }
    }
}
