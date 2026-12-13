//! Makes QR codes for short texts: byte mode, medium error correction, versions 1 to 6.
//! That's up to 106 characters, which is plenty for a pairing link.

/// How each version splits its bytes: number of blocks, then data and check bytes per block.
const VERSIONS: [(usize, usize, usize); 6] = [(1, 16, 10), (1, 28, 16), (1, 44, 26), (2, 32, 18), (2, 43, 24), (4, 27, 16)];

pub type Squares = Vec<Vec<bool>>;

/// The dark squares as [row][column], without the white border that has to go around it.
pub fn encode(text: &str) -> Option<Squares> {
    let bytes = text.as_bytes();
    // The mode, the length and the end marker take two bytes together.
    let index = VERSIONS.iter().position(|(blocks, data, _)| blocks * data >= bytes.len() + 2)?;
    let version = VERSIONS[index];
    let codewords = add_check_bytes(&pack(bytes, version.0 * version.1), version);
    (0..8).map(|mask| draw(&codewords, 21 + 4 * index, mask)).min_by_key(penalty)
}

fn pack(bytes: &[u8], capacity: usize) -> Vec<u8> {
    let mut packed = vec![0; capacity];
    // Four bits for byte mode, eight for the length, then the text, so everything is half a byte off.
    packed[0] = 0x40 | (bytes.len() >> 4) as u8;
    packed[1] = (bytes.len() << 4) as u8;
    for (i, byte) in bytes.iter().enumerate() {
        packed[i + 1] |= byte >> 4;
        packed[i + 2] = byte << 4;
    }
    for i in bytes.len() + 2..capacity {
        packed[i] = if (i - bytes.len()) % 2 == 0 { 0xEC } else { 0x11 };
    }
    packed
}

/// Adds Reed-Solomon check bytes to each block and interleaves the blocks.
fn add_check_bytes(data: &[u8], (blocks, data_size, check_size): (usize, usize, usize)) -> Vec<u8> {
    // The product of (x - 2^i), highest power first, without the leading 1.
    let mut divisor = vec![0u8; check_size];
    divisor[check_size - 1] = 1;
    let mut root = 1;
    for _ in 0..check_size {
        for j in 0..check_size {
            divisor[j] = multiply(divisor[j], root);
            if j + 1 < check_size {
                divisor[j] ^= divisor[j + 1];
            }
        }
        root = multiply(root, 2);
    }

    let mut result = vec![0; blocks * (data_size + check_size)];
    for block in 0..blocks {
        let mut check = vec![0u8; check_size];
        for i in 0..data_size {
            let value = data[block * data_size + i];
            result[i * blocks + block] = value;
            let factor = value ^ check[0];
            check.remove(0);
            check.push(0);
            for j in 0..check_size {
                check[j] ^= multiply(divisor[j], factor);
            }
        }
        for i in 0..check_size {
            result[(data_size + i) * blocks + block] = check[i];
        }
    }
    result
}

/// Multiplies in the number field that QR codes use, GF(256) with polynomial 0x11D.
fn multiply(a: u8, b: u8) -> u8 {
    let mut product = 0u32;
    for bit in (0..8).rev() {
        product = product << 1 ^ (product >> 7) * 0x11D;
        if b >> bit & 1 != 0 {
            product ^= a as u32;
        }
    }
    product as u8
}

struct Drawing {
    size: i32,
    dark: Squares,
    fixed: Squares,
}

impl Drawing {
    fn set(&mut self, row: i32, column: i32, value: bool) {
        if row < 0 || column < 0 || row >= self.size || column >= self.size {
            return;
        }
        self.dark[row as usize][column as usize] = value;
        self.fixed[row as usize][column as usize] = true;
    }

    /// Nested squares around a center: the big ones in three corners, the small one in the fourth.
    fn square(&mut self, row: i32, column: i32, radius: i32, is_dark: fn(i32) -> bool) {
        for y in -radius..=radius {
            for x in -radius..=radius {
                self.set(row + y, column + x, is_dark(x.abs().max(y.abs())));
            }
        }
    }
}

fn draw(codewords: &[u8], count: usize, mask: u32) -> Squares {
    let size = count as i32;
    let mut d = Drawing { size, dark: vec![vec![false; count]; count], fixed: vec![vec![false; count]; count] };
    for i in 0..size {
        d.set(6, i, i % 2 == 0);
        d.set(i, 6, i % 2 == 0);
    }
    let corner = |ring| !matches!(ring, 2 | 4);
    d.square(3, 3, 4, corner);
    d.square(3, size - 4, 4, corner);
    d.square(size - 4, 3, 4, corner);
    if size > 21 {
        d.square(size - 7, size - 7, 2, |ring| ring != 1);
    }

    // Error correction level and mask, protected by their own check bits, drawn twice.
    let mut check = mask;
    for _ in 0..10 {
        check = check << 1 ^ (check >> 9) * 0x537;
    }
    let format = (mask << 10 | check) ^ 0x5412;
    let bit = |i: i32| format >> i & 1 != 0;
    for i in 0..=5 {
        d.set(i, 8, bit(i));
    }
    d.set(7, 8, bit(6));
    d.set(8, 8, bit(7));
    d.set(8, 7, bit(8));
    for i in 9..15 {
        d.set(8, 14 - i, bit(i));
    }
    for i in 0..8 {
        d.set(8, size - 1 - i, bit(i));
    }
    for i in 8..15 {
        d.set(size - 15 + i, 8, bit(i));
    }
    d.set(size - 8, 8, true);

    // The data runs in two-wide columns from the right, alternately up and down.
    let mut position = 0;
    let mut right = size - 1;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        for step in 0..size {
            let row = (if (right + 1) & 2 == 0 { size - 1 - step } else { step }) as usize;
            for column in [right as usize, right as usize - 1] {
                if d.fixed[row][column] {
                    continue;
                }
                let bit = position < codewords.len() * 8 && codewords[position / 8] >> (7 - position % 8) & 1 != 0;
                d.dark[row][column] = bit ^ is_masked(mask, row, column);
                position += 1;
            }
        }
        right -= 2;
    }
    d.dark
}

fn is_masked(mask: u32, row: usize, column: usize) -> bool {
    match mask {
        0 => (row + column) % 2 == 0,
        1 => row % 2 == 0,
        2 => column % 3 == 0,
        3 => (row + column) % 3 == 0,
        4 => (row / 2 + column / 3) % 2 == 0,
        5 => row * column % 2 + row * column % 3 == 0,
        6 => (row * column % 2 + row * column % 3) % 2 == 0,
        _ => ((row + column) % 2 + row * column % 3) % 2 == 0,
    }
}

/// How hard a pattern is to scan: long runs, blocks, look-alike corners and imbalance.
fn penalty(dark: &Squares) -> i32 {
    let size = dark.len();
    let mut penalty = 0;
    for line in 0..size {
        penalty += line_penalty(|i| dark[line][i], size) + line_penalty(|i| dark[i][line], size);
    }
    for row in 0..size - 1 {
        for column in 0..size - 1 {
            let corner = dark[row][column];
            if corner == dark[row][column + 1] && corner == dark[row + 1][column] && corner == dark[row + 1][column + 1] {
                penalty += 3;
            }
        }
    }
    let percent = dark.iter().flatten().filter(|d| **d).count() * 100 / (size * size);
    penalty + (percent as i32 - 50).abs() / 5 * 10
}

fn line_penalty(is_dark: impl Fn(usize) -> bool, size: usize) -> i32 {
    let (mut penalty, mut run, mut recent) = (0, 0, 0u32);
    for i in 0..size {
        run = if i > 0 && is_dark(i) == is_dark(i - 1) { run + 1 } else { 1 };
        penalty += match run {
            5 => 3,
            6.. => 1,
            _ => 0,
        };
        recent = (recent << 1 | is_dark(i) as u32) & 0x7FF;
        if i >= 10 && matches!(recent, 0b10111010000 | 0b00001011101) {
            penalty += 40;
        }
    }
    penalty
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codes from the first version of this widget, which were checked against another program's.
    /// The file has the text, then the rows with # for dark, then an empty line.
    #[test]
    fn same_as_before() {
        let Some(file) = std::env::var_os("QR_REFERENCE") else { return };
        let mut count = 0;
        for part in std::fs::read_to_string(file).unwrap().replace('\r', "").split("\n\n").filter(|p| !p.trim().is_empty()) {
            let (text, rows) = part.trim_matches('\n').split_once('\n').unwrap();
            let mine: Vec<String> = encode(text).unwrap().iter().map(|row| row.iter().map(|d| if *d { '#' } else { '.' }).collect()).collect();
            assert_eq!(mine.join("\n"), rows, "{text}");
            count += 1;
        }
        println!("{count} codes are the same");
        assert!(count > 100);
    }

    #[test]
    fn too_long() {
        assert!(encode(&"x".repeat(106)).is_some());
        assert!(encode(&"x".repeat(107)).is_none());
    }
}
