//! The values that the bytes from the cursor can be: integers, floats, the numbers of a mainframe
//! and dates.

use crate::encoding::Text;
use crate::number::{ibm_float, packed, zoned};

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
}
