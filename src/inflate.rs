//! DEFLATE, read back: the compression a zip archive uses for its files,
//! and so a DOCX that a word processor wrote. Only reading is needed, and
//! the format is fixed (RFC 1951), so it is written here rather than
//! taken from a crate. (OUT-013)
//!
//! A stream is a run of blocks. Each is stored as it is, or coded with
//! Huffman codes that are either the format's fixed ones or set out at the
//! block's start. A code gives a byte, the end of the block, or a length
//! to copy from a distance back in what has been read.

/// What the bytes `data` hold once inflated, or why they cannot be read.
/// `most` bounds the result, so a small archive cannot claim a huge file.
pub fn inflate(data: &[u8], most: usize) -> Result<Vec<u8>, String> {
    let mut bits = Bits { data, at: 0, bit: 0 };
    let mut out = Vec::new();
    loop {
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => stored(&mut bits, &mut out)?,
            1 => coded(&mut bits, &mut out, &fixed_literals(), &fixed_distances(), most)?,
            2 => {
                let (literals, distances) = dynamic(&mut bits)?;
                coded(&mut bits, &mut out, &literals, &distances, most)?;
            }
            _ => return Err("a block of an unknown kind".to_string()),
        }
        if out.len() > most {
            return Err(format!("it holds more than {most} bytes"));
        }
        if last {
            return Ok(out);
        }
    }
}

/// The stream read a bit at a time, lowest bit of each byte first.
struct Bits<'d> {
    data: &'d [u8],
    at: usize,
    bit: u32,
}

impl Bits<'_> {
    fn take(&mut self, count: u32) -> Result<u32, String> {
        let mut value = 0;
        for n in 0..count {
            let byte = *self.data.get(self.at).ok_or("it ends too soon")?;
            value |= u32::from((byte >> self.bit) & 1) << n;
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.at += 1;
            }
        }
        Ok(value)
    }

    /// Skip to the start of the next whole byte.
    fn skip_to_byte(&mut self) {
        if self.bit > 0 {
            self.bit = 0;
            self.at += 1;
        }
    }
}

/// A Huffman code as the format builds one from its lengths: for each
/// length, how many codes have it, and the symbols in code order.
struct Code {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Code {
    fn from_lengths(lengths: &[u8]) -> Result<Code, String> {
        let mut counts = [0u16; 16];
        for &length in lengths {
            counts[usize::from(length)] += 1;
        }
        counts[0] = 0;
        let mut offsets = [0u16; 16];
        for length in 1..16 {
            offsets[length] = offsets[length - 1] + counts[length - 1];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (symbol, &length) in lengths.iter().enumerate() {
            if length != 0 {
                symbols[usize::from(offsets[usize::from(length)])] = symbol as u16;
                offsets[usize::from(length)] += 1;
            }
        }
        Ok(Code { counts, symbols })
    }

    /// The next symbol, read a bit at a time: codes of each length are
    /// consecutive, so the code is placed by counting.
    fn read(&self, bits: &mut Bits) -> Result<u16, String> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for length in 1..16 {
            code |= bits.take(1)? as i32;
            let count = i32::from(self.counts[length]);
            if code - first < count {
                return self
                    .symbols
                    .get((index + code - first) as usize)
                    .copied()
                    .ok_or_else(|| "a code that means nothing".to_string());
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("a code that means nothing".to_string())
    }
}

fn fixed_literals() -> Code {
    let mut lengths = [0u8; 288];
    for (symbol, length) in lengths.iter_mut().enumerate() {
        *length = match symbol {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    Code::from_lengths(&lengths).expect("the fixed code is sound")
}

fn fixed_distances() -> Code {
    Code::from_lengths(&[5u8; 30]).expect("the fixed code is sound")
}

/// A block kept as it is: its length, the length again inverted, then the
/// bytes.
fn stored(bits: &mut Bits, out: &mut Vec<u8>) -> Result<(), String> {
    bits.skip_to_byte();
    let header = bits.data.get(bits.at..bits.at + 4).ok_or("it ends too soon")?;
    let length = u16::from_le_bytes([header[0], header[1]]);
    if length != !u16::from_le_bytes([header[2], header[3]]) {
        return Err("a stored block's length does not check".to_string());
    }
    let from = bits.at + 4;
    let bytes = bits
        .data
        .get(from..from + usize::from(length))
        .ok_or("it ends too soon")?;
    out.extend_from_slice(bytes);
    bits.at = from + usize::from(length);
    Ok(())
}

/// The codes a block sets out for itself, which are themselves coded.
fn dynamic(bits: &mut Bits) -> Result<(Code, Code), String> {
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let literals = bits.take(5)? as usize + 257;
    let distances = bits.take(5)? as usize + 1;
    let lengths_coded = bits.take(4)? as usize + 4;
    let mut length_lengths = [0u8; 19];
    for &slot in &ORDER[..lengths_coded] {
        length_lengths[slot] = bits.take(3)? as u8;
    }
    let length_code = Code::from_lengths(&length_lengths)?;
    let mut lengths = Vec::with_capacity(literals + distances);
    while lengths.len() < literals + distances {
        let (repeat, value) = match length_code.read(bits)? {
            symbol @ 0..=15 => (1, symbol as u8),
            16 => (
                3 + bits.take(2)?,
                *lengths.last().ok_or("a repeat with nothing before it")?,
            ),
            17 => (3 + bits.take(3)?, 0),
            18 => (11 + bits.take(7)?, 0),
            _ => return Err("a code that means nothing".to_string()),
        };
        lengths.extend(std::iter::repeat_n(value, repeat as usize));
    }
    if lengths.len() > literals + distances || lengths[256] == 0 {
        return Err("a block's codes do not add up".to_string());
    }
    Ok((
        Code::from_lengths(&lengths[..literals])?,
        Code::from_lengths(&lengths[literals..])?,
    ))
}

/// The lengths and distances a code stands for: a base, and how many
/// more bits to add to it.
const LENGTHS: [(u16, u32); 29] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 1),
    (13, 1),
    (15, 1),
    (17, 1),
    (19, 2),
    (23, 2),
    (27, 2),
    (31, 2),
    (35, 3),
    (43, 3),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 4),
    (115, 4),
    (131, 5),
    (163, 5),
    (195, 5),
    (227, 5),
    (258, 0),
];
const DISTANCES: [(u16, u32); 30] = [
    (1, 0),
    (2, 0),
    (3, 0),
    (4, 0),
    (5, 1),
    (7, 1),
    (9, 2),
    (13, 2),
    (17, 3),
    (25, 3),
    (33, 4),
    (49, 4),
    (65, 5),
    (97, 5),
    (129, 6),
    (193, 6),
    (257, 7),
    (385, 7),
    (513, 8),
    (769, 8),
    (1025, 9),
    (1537, 9),
    (2049, 10),
    (3073, 10),
    (4097, 11),
    (6145, 11),
    (8193, 12),
    (12289, 12),
    (16385, 13),
    (24577, 13),
];

fn coded(bits: &mut Bits, out: &mut Vec<u8>, literals: &Code, distances: &Code, most: usize) -> Result<(), String> {
    loop {
        let symbol = literals.read(bits)?;
        match symbol {
            0..=255 => out.push(symbol as u8),
            256 => return Ok(()),
            _ => {
                let &(base, extra) = LENGTHS
                    .get(usize::from(symbol - 257))
                    .ok_or("a length that means nothing")?;
                let length = usize::from(base) + bits.take(extra)? as usize;
                let at = distances.read(bits)?;
                let &(base, extra) = DISTANCES.get(usize::from(at)).ok_or("a distance that means nothing")?;
                let distance = usize::from(base) + bits.take(extra)? as usize;
                if distance > out.len() {
                    return Err("a distance back past the start".to_string());
                }
                // A copy may overlap what it writes: byte by byte.
                let from = out.len() - distance;
                for n in 0..length {
                    out.push(out[from + n]);
                }
            }
        }
        if out.len() > most {
            return Err(format!("it holds more than {most} bytes"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::inflate;

    // Made by zlib (Python's zlib.compressobj with wbits=-15), so each is
    // the stream another program would write.

    #[test]
    fn a_fixed_code_block_reads_back() {
        // "Low water. Low water. Low water." at level 9: fixed codes, with
        // copies from earlier in the text.
        let data = [
            0xf3, 0xc9, 0x2f, 0x57, 0x28, 0x4f, 0x2c, 0x49, 0x2d, 0xd2, 0x53, 0xf0, 0xc1, 0xc6, 0x04, 0x00,
        ];
        assert_eq!(inflate(&data, 1000).unwrap(), b"Low water. Low water. Low water.");
    }

    #[test]
    fn a_stored_block_reads_back() {
        // Level 0: kept as it is.
        let data = [0x01, 0x05, 0x00, 0xfa, 0xff, b'q', b'u', b'a', b'y', b'.'];
        assert_eq!(inflate(&data, 1000).unwrap(), b"quay.");
    }

    #[test]
    fn a_block_with_codes_of_its_own_reads_back() {
        // A paragraph at level 9: zlib sets out codes for the block.
        let data = [
            0x3d, 0x8e, 0xd1, 0x0d, 0xc2, 0x30, 0x0c, 0x44, 0x57, 0xb9, 0x01, 0x50, 0x47, 0xe1, 0x87, 0x09, 0xdc, 0xc6,
            0x34, 0x11, 0xa9, 0x4f, 0x10, 0x47, 0x11, 0xdb, 0x63, 0x52, 0xa9, 0xbf, 0x77, 0xef, 0x9e, 0xfd, 0xc8, 0x8a,
            0x4d, 0x0e, 0x45, 0xe2, 0x30, 0x38, 0xe1, 0x11, 0xbc, 0xbb, 0x7c, 0x21, 0x8e, 0xca, 0x81, 0x21, 0xae, 0x9f,
            0x1b, 0xc4, 0xd2, 0xac, 0x56, 0x8a, 0x37, 0xd4, 0xe8, 0x69, 0x33, 0x38, 0x7a, 0x42, 0x2d, 0xaf, 0x10, 0xa8,
            0xfc, 0x91, 0x62, 0x7b, 0x5b, 0x70, 0xe7, 0xca, 0x74, 0x31, 0xd3, 0xe7, 0x39, 0x8c, 0x56, 0xf6, 0xec, 0xc8,
            0x41, 0x36, 0x55, 0xbb, 0x8c, 0xd8, 0x18, 0x2f, 0x14, 0x3b, 0xef, 0xd8, 0x39, 0x1e, 0xec, 0x35, 0xb8, 0x98,
            0x36, 0x42, 0x9e, 0xf1, 0xc6, 0xf2, 0x03,
        ];
        let text = "She came down to the quay at low water, and the boats lay on the mud like dead things. \
                    Nobody on the quay that night had seen the boat come in, and nobody would say so after.";
        assert_eq!(String::from_utf8(inflate(&data, 1000).unwrap()).unwrap(), text);
    }

    #[test]
    fn too_much_or_too_little_is_refused() {
        let data = [
            0xf3, 0xc9, 0x2f, 0x57, 0x28, 0x4f, 0x2c, 0x49, 0x2d, 0xd2, 0x53, 0xf0, 0xc1, 0xc6, 0x04, 0x00,
        ];
        assert!(inflate(&data, 10).is_err());
        assert!(inflate(&data[..6], 1000).is_err());
    }
}
