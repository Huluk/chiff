//! An RGB picture, drawn into pixel by pixel and written as PNG.

use std::io::Write;
use std::path::Path;

use flate2::Compression;
use flate2::write::ZlibEncoder;

use super::font;
use crate::{Result, io_at};

/// A colour: red, green, blue.
pub type Rgb = [u8; 3];

/// The colour of `hex`, as 0xRRGGBB.
pub const fn rgb(hex: u32) -> Rgb {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
}

/// A colour between `a` (at 0) and `b` (at 1).
pub fn mix(a: Rgb, b: Rgb, at: f64) -> Rgb {
    let at = at.clamp(0.0, 1.0);
    std::array::from_fn(|i| {
        (f64::from(a[i]) + (f64::from(b[i]) - f64::from(a[i])) * at).round() as u8
    })
}

/// The colour at `at` (0 to 1) along `stops`, evenly spaced.
pub fn ramp(stops: &[Rgb], at: f64) -> Rgb {
    let at = at.clamp(0.0, 1.0) * (stops.len() - 1) as f64;
    let i = (at.floor() as usize).min(stops.len() - 2);
    mix(stops[i], stops[i + 1], at - i as f64)
}

/// Pixels in rows from the top, each row from the left.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Three bytes per pixel.
    pub pixels: Vec<u8>,
}

impl Image {
    /// A picture filled with `background`.
    pub fn new(width: usize, height: usize, background: Rgb) -> Image {
        Image {
            width,
            height,
            pixels: background.repeat(width * height),
        }
    }

    /// The colour at (`x`, `y`).
    pub fn get(&self, x: usize, y: usize) -> Rgb {
        let at = 3 * (y * self.width + x);
        [self.pixels[at], self.pixels[at + 1], self.pixels[at + 2]]
    }

    /// Sets (`x`, `y`) to `colour`; nothing outside the picture.
    pub fn set(&mut self, x: isize, y: isize, colour: Rgb) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            let at = 3 * (y as usize * self.width + x as usize);
            self.pixels[at..at + 3].copy_from_slice(&colour);
        }
    }

    /// Mixes `colour` into (`x`, `y`) by `alpha` (0 to 1).
    pub fn blend(&mut self, x: isize, y: isize, colour: Rgb, alpha: f64) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            let under = self.get(x as usize, y as usize);
            self.set(x, y, mix(under, colour, alpha));
        }
    }

    /// Fills `width` × `height` pixels from (`x`, `y`).
    pub fn fill(&mut self, x: isize, y: isize, width: usize, height: usize, colour: Rgb) {
        for dy in 0..height as isize {
            for dx in 0..width as isize {
                self.set(x + dx, y + dy, colour);
            }
        }
    }

    /// Writes `text` with its top left at (`x`, `y`), each font pixel
    /// `scale` pixels wide.
    pub fn text(&mut self, x: isize, y: isize, text: &str, scale: usize, colour: Rgb) {
        for (n, c) in text.chars().enumerate() {
            let left = x + (n * font::ADVANCE * scale) as isize;
            for (row, bits) in font::glyph(c).iter().enumerate() {
                for column in 0..font::SIZE.0 {
                    if bits >> (font::SIZE.0 - 1 - column) & 1 == 1 {
                        let (px, py) = (column * scale, row * scale);
                        self.fill(left + px as isize, y + py as isize, scale, scale, colour);
                    }
                }
            }
        }
    }

    /// The width of `text` at `scale`, in pixels.
    pub fn text_width(text: &str, scale: usize) -> usize {
        let n = text.chars().count();
        (n * font::ADVANCE).saturating_sub(1) * scale
    }

    /// This picture as a PNG: 8-bit RGB, no interlacing, each row
    /// unfiltered, the data compressed by zlib.
    pub fn png(&self) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut header = Vec::with_capacity(13);
        header.extend_from_slice(&(self.width as u32).to_be_bytes());
        header.extend_from_slice(&(self.height as u32).to_be_bytes());
        header.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &header);
        let mut zlib = ZlibEncoder::new(Vec::new(), Compression::default());
        for row in self.pixels.chunks_exact(3 * self.width.max(1)) {
            zlib.write_all(&[0])
                .and_then(|()| zlib.write_all(row))
                .expect("writing to memory");
        }
        chunk(
            &mut out,
            b"IDAT",
            &zlib.finish().expect("writing to memory"),
        );
        chunk(&mut out, b"IEND", &[]);
        out
    }

    /// Writes this picture to `path` as a PNG.
    pub fn write_png(&self, path: &Path) -> Result<()> {
        std::fs::write(path, self.png()).map_err(io_at(path))
    }
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = crc32fast::Hasher::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.finalize().to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// What the PNG writer takes from flate2 and crc32fast: zlib's format
    /// (RFC 1950, as PNG asks), read back whole, and the CRC-32 of PNG.
    #[test]
    fn flate2_writes_zlib_and_crc32fast_the_crc_of_png() {
        let data: Vec<u8> = (0..10_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let mut zlib = ZlibEncoder::new(Vec::new(), Compression::default());
        zlib.write_all(&data).unwrap();
        let packed = zlib.finish().unwrap();
        assert_eq!(packed[0] & 0x0F, 8, "deflate");
        assert_eq!((u16::from(packed[0]) << 8 | u16::from(packed[1])) % 31, 0);
        let mut back = Vec::new();
        flate2::read::ZlibDecoder::new(&packed[..])
            .read_to_end(&mut back)
            .unwrap();
        assert_eq!(back, data);
        assert_eq!(crc32fast::hash(b"IEND"), 0xAE42_6082);
    }

    #[test]
    fn png_holds_the_pixels_row_by_row_in_checked_chunks() {
        let mut image = Image::new(3, 2, rgb(0x102030));
        image.set(2, 1, rgb(0xFF8000));
        image.set(3, 0, rgb(0xFFFFFF));
        let png = image.png();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let mut at = 8;
        let mut chunks = Vec::new();
        while at < png.len() {
            let length = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
            let body = &png[at + 4..at + 8 + length];
            let crc =
                u32::from_be_bytes(png[at + 8 + length..at + 12 + length].try_into().unwrap());
            assert_eq!(crc32fast::hash(body), crc);
            chunks.push((body[..4].to_vec(), body[4..].to_vec()));
            at += 12 + length;
        }
        let kinds: Vec<&[u8]> = chunks.iter().map(|(k, _)| &k[..]).collect();
        assert_eq!(kinds, [&b"IHDR"[..], b"IDAT", b"IEND"]);
        assert_eq!(chunks[0].1, [0, 0, 0, 3, 0, 0, 0, 2, 8, 2, 0, 0, 0]);
        let mut rows = Vec::new();
        flate2::read::ZlibDecoder::new(&chunks[1].1[..])
            .read_to_end(&mut rows)
            .unwrap();
        let line = [0x10, 0x20, 0x30];
        let want: Vec<u8> = [
            &[0][..],
            &line,
            &line,
            &line,
            &[0],
            &line,
            &line,
            &[0xFF, 0x80, 0],
        ]
        .concat();
        assert_eq!(rows, want);
    }
}
