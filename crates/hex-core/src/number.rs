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
}
