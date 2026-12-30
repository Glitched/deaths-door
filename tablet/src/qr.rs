//! QR codes for short web addresses: bytes, the lowest error correction, and
//! up to 106 of them, which one block of error correction covers.

/// Data and error correction codewords of versions 1 to 5.
const VERSIONS: [(usize, usize); 5] = [(19, 7), (34, 10), (55, 15), (80, 20), (108, 26)];

/// The dark modules of a code, without the empty border it needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub size: usize,
    dark: Vec<bool>,
}

impl Code {
    /// `None` if the text is too long.
    pub fn new(text: &str) -> Option<Self> {
        let fits = |(data, _): &(usize, usize)| text.len() + 2 <= *data;
        let version = VERSIONS.iter().position(fits)?;
        let (data, correction) = VERSIONS[version];
        let mut words = codewords(text.as_bytes(), data);
        words.extend(remainder(&words, correction));

        let plain = Grid::new(version + 1);
        let codes = (0..8).map(|mask| plain.clone().filled(&words, mask));
        codes.min_by_key(Code::busy)
    }

    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.size + x]
    }

    /// How hard it is to read: long runs and blocks of one colour.
    fn busy(&self) -> usize {
        let run = |line: Vec<bool>| -> usize {
            let runs = line.chunk_by(|a, b| a == b).map(<[bool]>::len);
            runs.filter(|run| *run >= 5).map(|run| run - 2).sum()
        };
        let all = 0..self.size;
        let row = |y| run(all.clone().map(|x| self.is_dark(x, y)).collect());
        let column = |x| run(all.clone().map(|y| self.is_dark(x, y)).collect());
        let runs: usize = all.clone().map(|i| row(i) + column(i)).sum();
        let blocks = (1..self.size).flat_map(|y| (1..self.size).map(move |x| (x, y)));
        let blocks = blocks.filter(|&(x, y)| {
            let dark = self.is_dark(x, y);
            let same = |x, y| self.is_dark(x, y) == dark;
            same(x - 1, y) && same(x, y - 1) && same(x - 1, y - 1)
        });
        runs + blocks.count() * 3
    }
}

/// The text as bytes with its length, padded to `count` words.
fn codewords(text: &[u8], count: usize) -> Vec<u8> {
    // Four bits say that bytes follow, and eight how many, so every byte
    // straddles two words. Four zeros end them.
    let mut halves = vec![4, text.len() as u8 >> 4, text.len() as u8 & 15];
    halves.extend(text.iter().flat_map(|byte| [byte >> 4, byte & 15]));
    halves.push(0);
    let words = halves.as_chunks().0.iter();
    let words = words.map(|[high, low]| high << 4 | low);
    words
        .chain([0xec, 0x11].into_iter().cycle())
        .take(count)
        .collect()
}

/// Multiply in the field of 256 elements that QR codes use.
fn multiply(a: u8, b: u8) -> u8 {
    (0..8).rev().fold(0, |product: u8, bit| {
        let carry = if product & 0x80 != 0 { 0x1d } else { 0 };
        let term = if b >> bit & 1 == 1 { a } else { 0 };
        product << 1 ^ carry ^ term
    })
}

/// The Reed–Solomon error correction of `data`.
fn remainder(data: &[u8], count: usize) -> Vec<u8> {
    let mut generator = vec![0; count];
    generator[count - 1] = 1;
    let mut root = 1;
    for _ in 0..count {
        for i in 0..count {
            let next = generator.get(i + 1).copied().unwrap_or(0);
            generator[i] = multiply(generator[i], root) ^ next;
        }
        root = multiply(root, 2);
    }
    data.iter().fold(vec![0; count], |mut left, word| {
        let factor = word ^ left.remove(0);
        left.push(0);
        for (left, term) in left.iter_mut().zip(&generator) {
            *left ^= multiply(*term, factor);
        }
        left
    })
}

/// A code being drawn. What is `fixed` holds no data.
#[derive(Clone)]
struct Grid {
    size: usize,
    dark: Vec<bool>,
    fixed: Vec<bool>,
}

impl Grid {
    /// The patterns that are the same in every code of a version.
    fn new(version: usize) -> Self {
        let size = 17 + 4 * version;
        let empty = vec![false; size * size];
        let mut grid = Self {
            size,
            dark: empty.clone(),
            fixed: empty,
        };
        for i in 0..size {
            grid.fix(6, i, i % 2 == 0);
            grid.fix(i, 6, i % 2 == 0);
        }
        let last = size - 7;
        for [left, top] in [[0, 0], [last, 0], [0, last]] {
            // With the empty edge round it, where that is inside the code.
            for y in (top.max(1) - 1)..(top + 8).min(size) {
                for x in (left.max(1) - 1)..(left + 8).min(size) {
                    let from = |at: usize, middle: usize| at.abs_diff(middle);
                    let ring = from(x, left + 3).max(from(y, top + 3));
                    grid.fix(x, y, ring != 2 && ring != 4);
                }
            }
        }
        if version > 1 {
            let middle = size - 7;
            for y in middle - 2..=middle + 2 {
                for x in middle - 2..=middle + 2 {
                    let ring = x.abs_diff(middle).max(y.abs_diff(middle));
                    grid.fix(x, y, ring != 1);
                }
            }
        }
        // Kept free until the mask is known.
        grid.format(0);
        grid
    }

    fn fix(&mut self, x: usize, y: usize, dark: bool) {
        self.dark[y * self.size + x] = dark;
        self.fixed[y * self.size + x] = true;
    }

    /// Twice, which mask and error correction are used.
    fn format(&mut self, mask: usize) {
        let data = 0b01 << 3 | mask;
        let check = (0..10).fold(data, |left, _| (left << 1) ^ ((left >> 9) * 0x537));
        let bits = (data << 10 | check) ^ 0x5412;
        let bit = |i: usize| bits >> i & 1 == 1;
        let last = self.size - 1;
        for i in 0..15 {
            let (x, y) = match i {
                0..=5 => (8, i),
                6 | 7 => (8, i + 1),
                8 => (7, 8),
                _ => (14 - i, 8),
            };
            self.fix(x, y, bit(i));
            let (x, y) = match i {
                0..=7 => (last - i, 8),
                _ => (8, last + i - 14),
            };
            self.fix(x, y, bit(i));
        }
        self.fix(8, last - 7, true);
    }

    /// With the words in it, in pairs of columns from the right, up and down in
    /// turn.
    fn filled(mut self, words: &[u8], mask: usize) -> Code {
        self.format(mask);
        let bits = words
            .iter()
            .flat_map(|word| (0..8).rev().map(move |i| word >> i & 1 == 1));
        let mut bits = bits.chain(std::iter::repeat(false));
        let rights = (1..self.size).rev().step_by(2);
        // The column of the timing pattern is skipped.
        let rights = rights.map(|right| if right <= 6 { right - 1 } else { right });
        for (turn, right) in rights.enumerate() {
            for down in 0..self.size {
                let y = if turn % 2 == 0 {
                    self.size - 1 - down
                } else {
                    down
                };
                for x in [right, right - 1] {
                    let at = y * self.size + x;
                    if !self.fixed[at] {
                        let bit = bits.next().expect("it never ends");
                        self.dark[at] = bit ^ flips(mask, x, y);
                    }
                }
            }
        }
        Code {
            size: self.size,
            dark: self.dark,
        }
    }
}

fn flips(mask: usize, x: usize, y: usize) -> bool {
    let zero = match mask {
        0 => (x + y) % 2,
        1 => y % 2,
        2 => x % 3,
        3 => (x + y) % 3,
        4 => (x / 3 + y / 2) % 2,
        5 => x * y % 2 + x * y % 3,
        6 => (x * y % 2 + x * y % 3) % 2,
        _ => ((x + y) % 2 + x * y % 3) % 2,
    };
    zero == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_correction_matches_the_published_example() {
        // "HELLO WORLD" as version 1-M in the Thonky tutorial.
        let data = [
            32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17,
        ];
        let expected = [196, 35, 39, 119, 235, 215, 231, 226, 93, 23];
        assert_eq!(remainder(&data, 10), expected);
    }

    #[test]
    fn longer_addresses_take_larger_codes() {
        let size = |length| Code::new(&"a".repeat(length)).map(|code| code.size);
        assert_eq!(size(17), Some(21));
        assert_eq!(size(18), Some(25));
        assert_eq!(size(106), Some(37));
        assert_eq!(size(107), None);
    }
}
