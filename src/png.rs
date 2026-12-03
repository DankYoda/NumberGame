//! A tiny PNG writer, just enough to save the world map as an image.
//!
//! Each row gets whichever PNG filter (none, left or up) leaves it closest to zero, and the result
//! is deflated with `miniz_oxide`. Pixel art squeezes down a long way like this.

/// How hard `miniz_oxide` works at squeezing the pixels: 0 to 10, where 10 is the smallest file.
const COMPRESSION: u8 = 9;

/// Encodes 8-bit RGB pixels, row by row, as a PNG file.
pub fn encode_rgb(width: usize, height: usize, rgb: &[u8]) -> Vec<u8> {
    assert_eq!(rgb.len(), width * height * 3, "pixel buffer doesn't match the size");

    let stride = width * 3;
    let mut raw = Vec::with_capacity(height * (stride + 1));
    let blank = vec![0u8; stride];
    for (y, row) in rgb.chunks(stride).enumerate() {
        let above = if y == 0 { &blank[..] } else { &rgb[(y - 1) * stride..y * stride] };
        let (filter, filtered) = best_filter(row, above);
        raw.push(filter);
        raw.extend(filtered);
    }

    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend((width as u32).to_be_bytes());
    header.extend((height as u32).to_be_bytes());
    header.extend([8, 2, 0, 0, 0]); // 8 bits per channel, RGB, deflate, adaptive filtering, no interlace
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, COMPRESSION));
    chunk(&mut png, b"IEND", &[]);
    png
}

/// Filters `row` (with `above` being the row before it) the three ways PNG allows that suit pixel
/// art: as is (0), as the difference from the pixel to the left (1), and from the pixel above (2).
/// Returns whichever leaves the bytes closest to zero, which is what deflate likes best.
fn best_filter(row: &[u8], above: &[u8]) -> (u8, Vec<u8>) {
    let left = |i: usize| if i >= 3 { row[i - 3] } else { 0 };
    let candidates = [
        (0, row.to_vec()),
        (1, row.iter().enumerate().map(|(i, &b)| b.wrapping_sub(left(i))).collect()),
        (2, row.iter().zip(above).map(|(&b, &up)| b.wrapping_sub(up)).collect()),
    ];
    let cost = |bytes: &Vec<u8>| bytes.iter().map(|&b| (b as i8).unsigned_abs() as u32).sum::<u32>();
    candidates.into_iter().min_by_key(|(_, bytes)| cost(bytes)).expect("three candidates")
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    let crc = crc32(&png[start..]);
    png.extend(crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_match_known_values() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn writes_a_png_header() {
        let png = encode_rgb(2, 1, &[255, 0, 0, 0, 255, 0]);
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.ends_with(&[0xAE, 0x42, 0x60, 0x82])); // IEND's checksum
    }

    /// Undoes the filters and the compression, to get the pixels back.
    fn decode_rgb(png: &[u8], width: usize) -> Vec<u8> {
        // The IDAT chunk starts after the 8-byte signature and the 25-byte IHDR chunk.
        let len = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
        assert_eq!(&png[37..41], b"IDAT");
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&png[41..41 + len]).expect("valid zlib");
        let stride = width * 3;
        let mut out: Vec<u8> = Vec::new();
        for (y, line) in raw.chunks(stride + 1).enumerate() {
            let (filter, bytes) = (line[0], &line[1..]);
            for (i, &b) in bytes.iter().enumerate() {
                let left = if i >= 3 { out[y * stride + i - 3] } else { 0 };
                let up = if y > 0 { out[(y - 1) * stride + i] } else { 0 };
                out.push(match filter {
                    0 => b,
                    1 => b.wrapping_add(left),
                    2 => b.wrapping_add(up),
                    other => panic!("unexpected filter {other}"),
                });
            }
        }
        out
    }

    #[test]
    fn pixels_survive_the_round_trip_and_squeeze_down() {
        // A 64 x 48 checkerboard of flat tiles with a gradient running through it, like map art.
        let (width, height) = (64, 48);
        let rgb: Vec<u8> = (0..width * height)
            .flat_map(|i| {
                let (x, y) = (i % width, i / width);
                let tile = ((x / 8 + y / 8) % 2) as u8;
                [tile * 200, (x * 3) as u8, (y * 5) as u8]
            })
            .collect();
        let png = encode_rgb(width, height, &rgb);
        assert_eq!(decode_rgb(&png, width), rgb);
        assert!(png.len() < rgb.len() / 4, "{} bytes for {} bytes of pixels", png.len(), rgb.len());
    }
}
