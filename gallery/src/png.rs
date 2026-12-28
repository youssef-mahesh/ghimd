//! A PNG writer with no dependencies.
//!
//! The gallery renders the kit on the build machine and writes the result as a
//! PNG so it can be looked at. Compression is not the point here: the image is
//! written with stored deflate blocks, which every decoder accepts and which
//! keeps this file short enough to read in one sitting.

use std::fs::File;
use std::io::{BufWriter, Write};

pub struct Image {
    pub width: usize,
    pub height: usize,
    /// Row-major RGB, three bytes per pixel.
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width * height * 3],
        }
    }

    pub fn set(&mut self, x: usize, y: usize, r: u8, g: u8, b: u8) {
        if x >= self.width || y >= self.height {
            return;
        }
        let index = (y * self.width + x) * 3;
        self.pixels[index] = r;
        self.pixels[index + 1] = g;
        self.pixels[index + 2] = b;
    }

    pub fn save(&self, path: &str) -> std::io::Result<()> {
        let mut file = BufWriter::new(File::create(path)?);
        file.write_all(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a])?;

        let mut header = Vec::new();
        header.extend_from_slice(&(self.width as u32).to_be_bytes());
        header.extend_from_slice(&(self.height as u32).to_be_bytes());
        header.extend_from_slice(&[8, 2, 0, 0, 0]);
        write_chunk(&mut file, b"IHDR", &header)?;

        // Raw scanlines, each prefixed with filter type 0.
        let mut raw = Vec::with_capacity(self.height * (1 + self.width * 3));
        for y in 0..self.height {
            raw.push(0);
            let start = y * self.width * 3;
            raw.extend_from_slice(&self.pixels[start..start + self.width * 3]);
        }

        let mut zlib = Vec::new();
        zlib.extend_from_slice(&[0x78, 0x01]);
        let mut offset = 0;
        while offset < raw.len() {
            let length = (raw.len() - offset).min(65_535);
            let last = offset + length == raw.len();
            zlib.push(if last { 1 } else { 0 });
            zlib.extend_from_slice(&(length as u16).to_le_bytes());
            zlib.extend_from_slice(&(!(length as u16)).to_le_bytes());
            zlib.extend_from_slice(&raw[offset..offset + length]);
            offset += length;
        }
        zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
        write_chunk(&mut file, b"IDAT", &zlib)?;
        write_chunk(&mut file, b"IEND", &[])?;
        file.flush()
    }
}

fn write_chunk(file: &mut impl Write, kind: &[u8; 4], body: &[u8]) -> std::io::Result<()> {
    file.write_all(&(body.len() as u32).to_be_bytes())?;
    file.write_all(kind)?;
    file.write_all(body)?;
    let mut crc_input = Vec::with_capacity(4 + body.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(body);
    file.write_all(&crc32(&crc_input).to_be_bytes())
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= *byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for byte in bytes {
        a = (a + *byte as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}
