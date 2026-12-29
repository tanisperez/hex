//! The values that the bytes from the cursor can be: integers, floats, the numbers of a mainframe
//! and dates.

use crate::encoding::Text;
use thiserror::Error;

use crate::number::{ibm_float, packed, to_ibm_float, to_packed, to_zoned, zoned};

/// The order of the bytes of a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ByteOrder {
    #[default]
    Little,
    Big,
}

impl ByteOrder {
    pub fn other(self) -> Self {
        match self {
            ByteOrder::Little => ByteOrder::Big,
            ByteOrder::Big => ByteOrder::Little,
        }
    }
}

/// A row of the inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Binary,
    Character,
    Int8,
    UInt8,
    Int16,
    UInt16,
    Int32,
    UInt32,
    Int64,
    UInt64,
    Float32,
    Float64,
    FloatIbm,
    Packed,
    Zoned,
    Unix32,
}

/// The parts of the inspector, with their rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Byte,
    Integers,
    Floats,
    /// Read from the selection, not from the cursor.
    Mainframe,
    Date,
}

impl Section {
    pub const ALL: [Section; 5] = [
        Section::Byte,
        Section::Integers,
        Section::Floats,
        Section::Mainframe,
        Section::Date,
    ];

    pub fn fields(self) -> &'static [Field] {
        match self {
            Section::Byte => &[Field::Binary, Field::Character],
            Section::Integers => &[
                Field::Int8,
                Field::UInt8,
                Field::Int16,
                Field::UInt16,
                Field::Int32,
                Field::UInt32,
                Field::Int64,
                Field::UInt64,
            ],
            Section::Floats => &[Field::Float32, Field::Float64, Field::FloatIbm],
            Section::Mainframe => &[Field::Packed, Field::Zoned],
            Section::Date => &[Field::Unix32],
        }
    }
}

/// What a field is worth.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bits(u8),
    Character(char),
    /// A character with nothing to show, or a byte that is only part of one.
    Control,
    /// The bytes mean nothing in the encoding.
    OutOfTable,
    Integer(i128),
    /// A float and how many digits it is worth writing.
    Float(f64, usize),
    /// Seconds since 1970.
    Seconds(i64),
    /// The bytes are not one of these, or the file ends before.
    Invalid,
}

/// The value of `field`. `text` starts some bytes before the cursor, which is at `cursor`, and
/// `selection` is what is selected, or only the byte at the cursor.
pub fn value(
    field: Field,
    text: Text<'_>,
    cursor: usize,
    selection: &[u8],
    order: ByteOrder,
) -> Value {
    let bytes = text.bytes.get(cursor..).unwrap_or_default();
    let Some(first) = bytes.first().copied() else {
        return Value::Invalid;
    };
    macro_rules! number {
        ($kind:ty) => {
            match bytes.first_chunk() {
                Some(chunk) => match order {
                    ByteOrder::Little => <$kind>::from_le_bytes(*chunk),
                    ByteOrder::Big => <$kind>::from_be_bytes(*chunk),
                },
                None => return Value::Invalid,
            }
        };
    }
    match field {
        Field::Binary => Value::Bits(first),
        Field::Character => match text.decode(cursor).char {
            None => Value::OutOfTable,
            Some(char) if char.is_control() => Value::Control,
            Some(char) => Value::Character(char),
        },
        Field::Int8 => Value::Integer(i128::from(first.cast_signed())),
        Field::UInt8 => Value::Integer(i128::from(first)),
        Field::Int16 => Value::Integer(i128::from(number!(i16))),
        Field::UInt16 => Value::Integer(i128::from(number!(u16))),
        Field::Int32 => Value::Integer(i128::from(number!(i32))),
        Field::UInt32 => Value::Integer(i128::from(number!(u32))),
        Field::Int64 => Value::Integer(i128::from(number!(i64))),
        Field::UInt64 => Value::Integer(i128::from(number!(u64))),
        Field::Float32 => Value::Float(f64::from(number!(f32)), 7),
        Field::Float64 => Value::Float(number!(f64), 10),
        // A mainframe only knows big endian.
        Field::FloatIbm => bytes
            .first_chunk()
            .map_or(Value::Invalid, |chunk| Value::Float(ibm_float(*chunk), 7)),
        Field::Packed => packed(selection).map_or(Value::Invalid, Value::Integer),
        Field::Zoned => zoned(selection).map_or(Value::Invalid, Value::Integer),
        Field::Unix32 => Value::Seconds(i64::from(number!(u32))),
    }
}

/// Why a value cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum WriteError {
    /// It is not one of these values, or this field cannot be written.
    #[error("not a value of this kind")]
    NotValue,
    #[error("it does not fit in its bytes")]
    TooLarge,
    #[error("the encoding has no {0:?}")]
    NotInEncoding(char),
}

/// Whether [`write`] knows how to write a field.
pub fn can_write(field: Field) -> bool {
    field != Field::Unix32
}

/// The bytes that make `field` worth what `value` says, and how many bytes before the cursor they
/// start. They are always as many as the ones it is read from. The other parameters are the ones of
/// [`value()`].
pub fn write(
    field: Field,
    value: &str,
    text: Text<'_>,
    cursor: usize,
    selection: &[u8],
    order: ByteOrder,
) -> Result<(usize, Vec<u8>), WriteError> {
    let written = value.trim();
    let integer = || written.parse::<i128>().map_err(|_| WriteError::NotValue);
    let float = || {
        let written = written.replace(',', ".");
        written.parse::<f64>().map_err(|_| WriteError::NotValue)
    };
    macro_rules! number {
        ($number:expr) => {
            match order {
                ByteOrder::Little => $number.to_le_bytes().to_vec(),
                ByteOrder::Big => $number.to_be_bytes().to_vec(),
            }
        };
    }
    macro_rules! fits {
        ($kind:ty) => {
            number!(<$kind>::try_from(integer()?).map_err(|_| WriteError::TooLarge)?)
        };
    }
    let bytes = match field {
        Field::Binary => {
            let bits: String = written.split_whitespace().collect();
            if bits.is_empty() || bits.bytes().any(|bit| !matches!(bit, b'0' | b'1')) {
                return Err(WriteError::NotValue);
            }
            vec![u8::from_str_radix(&bits, 2).map_err(|_| WriteError::TooLarge)?]
        }
        // The spaces are characters too.
        Field::Character => {
            if value.chars().count() != 1 {
                return Err(WriteError::NotValue);
            }
            let now = text.decode(cursor);
            let bytes = text.encoding.encode(value);
            let bytes = bytes.map_err(WriteError::NotInEncoding)?;
            if bytes.len() != now.len {
                return Err(WriteError::TooLarge);
            }
            return Ok((cursor - now.first, bytes));
        }
        Field::Int8 => fits!(i8),
        Field::UInt8 => fits!(u8),
        Field::Int16 => fits!(i16),
        Field::UInt16 => fits!(u16),
        Field::Int32 => fits!(i32),
        Field::UInt32 => fits!(u32),
        Field::Int64 => fits!(i64),
        Field::UInt64 => fits!(u64),
        Field::Float32 => {
            let value = float()?;
            let near = value as f32;
            if value.is_finite() && near.is_infinite() {
                return Err(WriteError::TooLarge);
            }
            number!(near)
        }
        Field::Float64 => number!(float()?),
        Field::FloatIbm => to_ibm_float(float()?).ok_or(WriteError::TooLarge)?.to_vec(),
        // They start where the selection does, and the cursor may be at its other end.
        Field::Packed => to_packed(integer()?, selection).ok_or(WriteError::TooLarge)?,
        Field::Zoned => to_zoned(integer()?, selection).ok_or(WriteError::TooLarge)?,
        Field::Unix32 => return Err(WriteError::NotValue),
    };
    Ok((0, bytes))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::encoding::Encoding;

    fn read(field: Field, bytes: &[u8], order: ByteOrder) -> Value {
        let text = Text {
            encoding: Encoding::Ibm1145,
            bytes,
            offset: 0,
        };
        value(field, text, 0, bytes, order)
    }

    #[test]
    fn integers_follow_the_byte_order() {
        let bytes = [0xf1, 0xf0, 0xf0, 0xf4, 0xf2, 0xf3, 0xd5, 0xfe];
        let big = |field| read(field, &bytes, ByteOrder::Big);
        assert_eq!(big(Field::Int8), Value::Integer(-15));
        assert_eq!(big(Field::UInt8), Value::Integer(241));
        assert_eq!(big(Field::Int16), Value::Integer(-3600));
        assert_eq!(big(Field::UInt32), Value::Integer(4_059_099_380));
        assert_eq!(
            big(Field::UInt64),
            Value::Integer(17_433_699_092_389_942_782)
        );
        let little = read(Field::UInt16, &bytes, ByteOrder::Little);
        assert_eq!(little, Value::Integer(0xf0f1));
    }

    #[test]
    fn a_value_that_does_not_fit_in_the_file_is_not_invented() {
        let bytes = [1, 2, 3];
        assert_eq!(read(Field::Int32, &bytes, ByteOrder::Big), Value::Invalid);
        assert_eq!(read(Field::Unix32, &bytes, ByteOrder::Big), Value::Invalid);
        assert_eq!(
            read(Field::Int16, &bytes, ByteOrder::Big),
            Value::Integer(258)
        );
        assert_eq!(read(Field::Binary, &[], ByteOrder::Big), Value::Invalid);
    }

    #[test]
    fn the_character_reads_the_encoding() {
        let read = |encoding, bytes: &[u8], cursor| {
            let text = Text {
                encoding,
                bytes,
                offset: 0,
            };
            value(Field::Character, text, cursor, &[], ByteOrder::Big)
        };
        assert_eq!(read(Encoding::Ibm1145, &[0x7b], 0), Value::Character('Ñ'));
        assert_eq!(read(Encoding::Ascii, &[0x7b], 0), Value::Character('{'));
        assert_eq!(read(Encoding::Ascii, &[0xf1], 0), Value::OutOfTable);
        assert_eq!(read(Encoding::Ascii, &[0x0a], 0), Value::Control);
        assert_eq!(
            read(Encoding::Utf8, "ñ".as_bytes(), 1),
            Value::Character('ñ')
        );
    }

    #[test]
    fn every_field_is_in_one_section() {
        let count: usize = Section::ALL.iter().map(|part| part.fields().len()).sum();
        assert_eq!(count, Field::Unix32 as usize + 1);
    }

    fn written(field: Field, value: &str, bytes: &[u8]) -> Result<Vec<u8>, WriteError> {
        let text = Text {
            encoding: Encoding::Ibm1145,
            bytes,
            offset: 0,
        };
        write(field, value, text, 0, bytes, ByteOrder::Big).map(|(_, bytes)| bytes)
    }

    #[test]
    fn values_are_written_back() {
        let bytes = [0xc3, 0xd6, 0xd9, 0xe4, 0x7b, 0xc1, 0x40, 0x40];
        let ok = |bytes: &[u8]| Ok(bytes.to_vec());
        assert_eq!(written(Field::Int16, "-2", &bytes), ok(&[0xff, 0xfe]));
        assert_eq!(written(Field::UInt16, " 258 ", &bytes), ok(&[1, 2]));
        assert_eq!(written(Field::Binary, "1010 0101", &bytes), ok(&[0xa5]));
        assert_eq!(written(Field::Character, "Ñ", &bytes), ok(&[0x7b]));
        assert_eq!(
            written(Field::Float32, "1,5", &bytes),
            ok(&[0x3f, 0xc0, 0, 0])
        );
        assert_eq!(
            written(Field::FloatIbm, "1", &bytes),
            ok(&[0x41, 0x10, 0, 0])
        );
        assert_eq!(written(Field::Packed, "-7", &bytes[..2]), ok(&[0, 0x7d]));
        assert_eq!(written(Field::Zoned, "12", &bytes[..2]), ok(&[0xf1, 0xc2]));
    }

    #[test]
    fn values_that_cannot_be_written() {
        let bytes = [0xc3, 0xd6];
        let error = |field, value| written(field, value, &bytes).err();
        assert_eq!(error(Field::Int8, "128"), Some(WriteError::TooLarge));
        assert_eq!(error(Field::UInt8, "-1"), Some(WriteError::TooLarge));
        assert_eq!(error(Field::Int32, "1.5"), Some(WriteError::NotValue));
        assert_eq!(error(Field::Int32, ""), Some(WriteError::NotValue));
        assert_eq!(
            error(Field::Binary, "101010101"),
            Some(WriteError::TooLarge)
        );
        assert_eq!(error(Field::Binary, "+1"), Some(WriteError::NotValue));
        assert_eq!(
            error(Field::Character, "日"),
            Some(WriteError::NotInEncoding('日'))
        );
        assert_eq!(error(Field::Character, "ab"), Some(WriteError::NotValue));
        assert_eq!(error(Field::Float32, "1e60"), Some(WriteError::TooLarge));
        assert_eq!(error(Field::Packed, "12345"), Some(WriteError::TooLarge));
        assert_eq!(error(Field::Unix32, "0"), Some(WriteError::NotValue));
    }

    #[test]
    fn a_character_is_written_where_it_starts() {
        let text = Text {
            encoding: Encoding::Utf8,
            bytes: "aña".as_bytes(),
            offset: 0,
        };
        let write = |value| write(Field::Character, value, text, 2, &[], ByteOrder::Little);
        assert_eq!(write("é"), Ok((1, "é".as_bytes().to_vec())));
        assert_eq!(write("n"), Err(WriteError::TooLarge), "one byte less");
    }
}
