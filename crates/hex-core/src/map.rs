//! The map of a file: a strip with the kind of bytes of each part of it.

use crate::encoding::{Class, Encoding};
use crate::stats::Histogram;

/// The share of filler from which a part is only filler.
const MOSTLY_FILLER: f64 = 0.9;

/// The bytes of each part of the file, from its start to its end.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Map {
    parts: Vec<Histogram>,
}

impl Map {
    pub fn new(parts: Vec<Histogram>) -> Self {
        Map { parts }
    }

    /// The kind of each part, with the equal ones together: a kind and how many parts it takes.
    pub fn bands(&self, encoding: Encoding) -> Vec<(Class, usize)> {
        let mut bands: Vec<(Class, usize)> = Vec::new();
        for part in &self.parts {
            let class = kind(part, encoding);
            match bands.last_mut() {
                Some((last, count)) if *last == class => *count += 1,
                _ => bands.push((class, 1)),
            }
        }
        bands
    }
}

/// The kind that a part shows: the most common one, but some spaces do not hide a text.
fn kind(part: &Histogram, encoding: Encoding) -> Class {
    let shares = part.shares(encoding);
    if shares[0] > MOSTLY_FILLER {
        return Class::Filler;
    }
    let mut best = (Class::Filler, 0.0);
    for (class, share) in Class::ALL.into_iter().zip(shares).skip(1) {
        if share > best.1 {
            best = (class, share);
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn equal_parts_go_together() {
        let part = |bytes: &[u8]| {
            let mut part = Histogram::default();
            part.add(bytes);
            part
        };
        let map = Map::new(vec![
            part(&[0; 100]),
            part(&[0x40; 95]),
            part(&[0x40, 0x40, 0x40, 0xc1]),
            part(&[0xc1, 0x01, 0x02]),
        ]);
        assert_eq!(
            map.bands(Encoding::Ibm1145),
            [(Class::Filler, 2), (Class::Text, 1), (Class::Control, 1)]
        );
        assert_eq!(
            map.bands(Encoding::Ascii),
            [(Class::Filler, 1), (Class::Text, 2), (Class::Control, 1)]
        );
        assert_eq!(Map::default().bands(Encoding::Ascii), []);
    }
}
