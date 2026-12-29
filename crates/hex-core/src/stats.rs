//! How often each byte appears.

use crate::encoding::{Class, Encoding};

/// How many times each byte is in some bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Histogram(pub [u64; 256]);

impl Default for Histogram {
    fn default() -> Self {
        Histogram([0; 256])
    }
}

impl Histogram {
    pub fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0[usize::from(*byte)] += 1;
        }
    }

    pub fn total(&self) -> u64 {
        self.0.iter().sum()
    }

    /// The bits of information of each byte, from 0 to 8. A compressed file is near 8.
    pub fn entropy(&self) -> f64 {
        let total = self.total() as f64;
        let entropy: f64 = self
            .0
            .iter()
            .filter(|count| **count > 0)
            .map(|count| {
                let share = *count as f64 / total;
                -share * share.log2()
            })
            .sum();
        // Only one byte gives a zero with a minus sign.
        entropy.max(0.0)
    }

    /// The most repeated byte and its share, from 0 to 1. `None` without bytes.
    pub fn most_common(&self) -> Option<(u8, f64)> {
        let total = self.total();
        let (byte, count) = (0..=255)
            .zip(self.0)
            .rev()
            .max_by_key(|(_, count)| *count)?;
        (total > 0).then_some((byte, count as f64 / total as f64))
    }

    /// The height of the bar of each byte, from 0 to 1, in a logarithmic scale: otherwise only the
    /// most repeated ones would show.
    pub fn bars(&self) -> Vec<f32> {
        let most = self.0.iter().copied().max().unwrap_or(0);
        let scale = |count: u64| ((count + 1) as f64).ln();
        self.0
            .iter()
            .map(|count| match most {
                0 => 0.0,
                most => (scale(*count) / scale(most)) as f32,
            })
            .collect()
    }

    /// The share of each kind of byte, from 0 to 1, in the order of [`Class::ALL`].
    pub fn shares(&self, encoding: Encoding) -> [f64; 4] {
        let total = self.total().max(1) as f64;
        self.by_class(encoding).map(|count| count as f64 / total)
    }

    /// How many bytes of each kind, in the order of [`Class::ALL`].
    pub fn by_class(&self, encoding: Encoding) -> [u64; 4] {
        let mut counts = [0; 4];
        for (byte, count) in (0..=255).zip(self.0) {
            counts[place(encoding.class_of_byte(byte))] += count;
        }
        counts
    }
}

fn place(class: Class) -> usize {
    match class {
        Class::Filler => 0,
        Class::Text => 1,
        Class::Other => 2,
        Class::Control => 3,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn of(bytes: &[u8]) -> Histogram {
        let mut histogram = Histogram::default();
        histogram.add(bytes);
        histogram
    }

    #[test]
    fn entropy_goes_from_nothing_to_eight() {
        assert_eq!(of(b"").entropy(), 0.0);
        assert_eq!(of(b"aaaa").entropy(), 0.0);
        assert!(of(b"aaaa").entropy().is_sign_positive());
        assert_eq!(of(b"abab").entropy(), 1.0);
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(of(&all).entropy(), 8.0);
    }

    #[test]
    fn the_most_common_byte() {
        assert_eq!(of(b"").most_common(), None);
        assert_eq!(of(b"abbb").most_common(), Some((b'b', 0.75)));
        assert_eq!(of(b"ba").most_common(), Some((b'a', 0.5)), "the first one");
        let bars = of(b"abbb").bars();
        assert_eq!(bars[usize::from(b'b')], 1.0);
        assert!(bars[usize::from(b'a')] > 0.4);
        assert_eq!(of(b"").bars(), vec![0.0; 256]);
    }

    #[test]
    fn the_shares_follow_the_encoding() {
        let bytes = of(&[0x40, 0xc1, 0x7b, 0x01]);
        assert_eq!(bytes.shares(Encoding::Ibm1145), [0.25; 4]);
        assert_eq!(bytes.shares(Encoding::Ascii), [0.0, 0.5, 0.25, 0.25]);
        for (index, class) in Class::ALL.into_iter().enumerate() {
            assert_eq!(place(class), index);
        }
    }
}
