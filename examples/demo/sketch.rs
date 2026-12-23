//! Small pictures for the samples, drawn from boxes as PNG, so that git holds no picture for them.

pub const WHITE: u8 = 0;
pub const INK: u8 = 1;
pub const PALE: u8 = 2;
pub const LEAF: u8 = 3;
pub const BUTTON: u8 = 4;
const COLOURS: [[u8; 3]; 5] = [
    [255, 255, 255],
    [52, 64, 60],
    [216, 224, 220],
    [104, 158, 116],
    [214, 102, 46],
];

/// The most bytes in one stored block of a zlib stream.
const BLOCK: usize = 65_535;

pub struct Sketch {
    width: usize,
    rows: Vec<Vec<u8>>,
}

impl Sketch {
    pub fn new(width: usize, height: usize) -> Self {
        let rows = vec![vec![WHITE; width]; height];
        Self { width, rows }
    }

    /// What lies outside the picture is left out.
    pub fn draw(mut self, [x, y, width, height]: [usize; 4], colour: u8) -> Self {
        for row in self.rows.iter_mut().skip(y).take(height) {
            for pixel in row.iter_mut().skip(x).take(width) {
                *pixel = colour;
            }
        }
        self
    }

    pub fn png(&self) -> Vec<u8> {
        let size = |n: usize| u32::try_from(n).expect("a small picture").to_be_bytes();
        // 8 bits a pixel, each the number of a colour.
        let header = [
            &size(self.width)[..],
            &size(self.rows.len()),
            &[8, 3, 0, 0, 0],
        ]
        .concat();
        // Each row starts with its filter, 0 for none.
        let pixels: Vec<u8> = self
            .rows
            .iter()
            .flat_map(|row| [&[0], &row[..]].concat())
            .collect();
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        for (kind, data) in [
            (b"IHDR", header),
            (b"PLTE", COLOURS.concat()),
            (b"IDAT", stored(&pixels)),
            (b"IEND", Vec::new()),
        ] {
            let body = [&kind[..], &data].concat();
            png.extend(size(data.len()));
            png.extend(&body);
            png.extend(crc32(&body).to_be_bytes());
        }
        png
    }
}

/// A zlib stream that doesn't compress.
fn stored(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let last = bytes.len().div_ceil(BLOCK) - 1;
    for (i, block) in bytes.chunks(BLOCK).enumerate() {
        let len = u16::try_from(block.len()).expect("no longer than a block");
        out.push(u8::from(i == last));
        out.extend(len.to_le_bytes());
        out.extend((!len).to_le_bytes());
        out.extend(block);
    }
    out.extend(adler32(bytes).to_be_bytes());
    out
}

fn adler32(bytes: &[u8]) -> u32 {
    let (a, b) = bytes.iter().fold((1, 0), |(a, b), byte| {
        let a = (a + u32::from(*byte)) % 65_521;
        (a, (a + b) % 65_521)
    });
    b << 16 | a
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 * (crc & 1))
        })
    })
}
