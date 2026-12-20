//! Pure-Rust Radiance RGBE (`.hdr`) parser for custom IBL environments.

use std::sync::OnceLock;

use crate::IoError;

#[derive(Debug, Clone)]
pub struct HdrImage {
    pub width: u32,
    pub height: u32,
    pub rgba32f: Vec<[f32; 4]>,
}

fn rgbe_exp_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0.0_f32; 256];
        for (e, slot) in table.iter_mut().enumerate().skip(1) {
            *slot = (2.0_f32).powi((e as i32) - (128 + 8));
        }
        table
    })
}

#[inline]
fn rgbe_to_linear(r: u8, g: u8, b: u8, e: u8) -> [f32; 4] {
    if e == 0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let scale = rgbe_exp_lut()[e as usize];
    [r as f32 * scale, g as f32 * scale, b as f32 * scale, 1.0]
}

/// Parses an ASCII/RLE Radiance `.hdr` image into linear RGBA32F equirectangular pixels.
pub fn load_radiance_hdr(bytes: &[u8]) -> Result<HdrImage, IoError> {
    if !bytes.starts_with(b"#?RADIANCE") && !bytes.starts_with(b"#?RGBE") {
        return Err(IoError::Import("missing #?RADIANCE or #?RGBE header".into()));
    }

    // Scan header lines until an empty line `\n\n` or `\r\n\r\n`.
    let mut pos = 0_usize;
    let mut saw_empty = false;
    while pos < bytes.len() {
        let line_start = pos;
        while pos < bytes.len() && bytes[pos] != b'\n' {
            pos += 1;
        }
        let line_end = if pos > line_start && bytes[pos - 1] == b'\r' {
            pos - 1
        } else {
            pos
        };
        if pos < bytes.len() && bytes[pos] == b'\n' {
            pos += 1;
        }
        if line_end == line_start {
            saw_empty = true;
            break;
        }
    }
    if !saw_empty {
        return Err(IoError::Import("unterminated Radiance HDR header".into()));
    }

    // Parse resolution line `-Y <height> +X <width>`
    let res_start = pos;
    while pos < bytes.len() && bytes[pos] != b'\n' {
        pos += 1;
    }
    let res_line = std::str::from_utf8(&bytes[res_start..pos])
        .map_err(|_| IoError::Import("invalid UTF-8 in HDR resolution line".into()))?
        .trim();
    if pos < bytes.len() && bytes[pos] == b'\n' {
        pos += 1;
    }

    let parts: Vec<&str> = res_line.split_whitespace().collect();
    if parts.len() != 4 || parts[0] != "-Y" || parts[2] != "+X" {
        return Err(IoError::Import(format!(
            "unsupported HDR orientation '{res_line}', expected '-Y H +X W'"
        )));
    }
    let height: u32 = parts[1]
        .parse()
        .map_err(|_| IoError::Import("invalid HDR height".into()))?;
    let width: u32 = parts[3]
        .parse()
        .map_err(|_| IoError::Import("invalid HDR width".into()))?;
    if width == 0 || height == 0 || width > 8_192 || height > 8_192 {
        return Err(IoError::Import("HDR dimensions out of range (max 8192)".into()));
    }

    let w = width as usize;
    let h = height as usize;
    // Every scanline consumes at least 4 bytes (either RLE header or 1+ pixel).
    let min_bytes_needed = h.saturating_mul(4);
    if bytes.len().saturating_sub(pos) < min_bytes_needed {
        return Err(IoError::Import("truncated HDR pixel stream".into()));
    }
    let pixel_count = w
        .checked_mul(h)
        .ok_or_else(|| IoError::Import("HDR pixel count overflow".into()))?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(pixel_count)
        .map_err(|_| IoError::Import("HDR allocation exceeds available memory".into()))?;
    let mut scanline = vec![0_u8; w * 4];

    for _ in 0..h {
        if pos + 4 > bytes.len() {
            return Err(IoError::Import("unexpected EOF in HDR scanline".into()));
        }
        let b0 = bytes[pos];
        let b1 = bytes[pos + 1];
        let b2 = bytes[pos + 2];
        let b3 = bytes[pos + 3];

        let is_new_rle =
            b0 == 2 && b1 == 2 && ((b2 as usize) << 8 | (b3 as usize)) == w && (8..=32767).contains(&w);
        if is_new_rle {
            pos += 4;
            for ch in 0..4 {
                let mut x = 0_usize;
                while x < w {
                    if pos >= bytes.len() {
                        return Err(IoError::Import("truncated HDR RLE stream".into()));
                    }
                    let count = bytes[pos];
                    pos += 1;
                    if count > 128 {
                        let run = (count - 128) as usize;
                        if pos >= bytes.len() || x + run > w {
                            return Err(IoError::Import("corrupt HDR RLE run".into()));
                        }
                        let val = bytes[pos];
                        pos += 1;
                        for k in 0..run {
                            scanline[(x + k) * 4 + ch] = val;
                        }
                        x += run;
                    } else {
                        let run = count as usize;
                        if run == 0 || pos + run > bytes.len() || x + run > w {
                            return Err(IoError::Import("corrupt HDR RLE literal".into()));
                        }
                        for k in 0..run {
                            scanline[(x + k) * 4 + ch] = bytes[pos + k];
                        }
                        pos += run;
                        x += run;
                    }
                }
            }
        } else {
            let needed = w * 4;
            if pos + needed > bytes.len() {
                return Err(IoError::Import("truncated uncompressed HDR scanline".into()));
            }
            scanline.copy_from_slice(&bytes[pos..pos + needed]);
            pos += needed;
        }

        for x in 0..w {
            pixels.push(rgbe_to_linear(
                scanline[x * 4],
                scanline[x * 4 + 1],
                scanline[x * 4 + 2],
                scanline[x * 4 + 3],
            ));
        }
    }

    Ok(HdrImage {
        width,
        height,
        rgba32f: pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_uncompressed_radiance_hdr() {
        let mut data = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 2 +X 2\n".to_vec();
        // 4 pixels: white-ish RGBE (128,128,128,129 -> ~1.0)
        for _ in 0..4 {
            data.extend_from_slice(&[128, 128, 128, 129]);
        }
        let img = load_radiance_hdr(&data).unwrap();
        assert_eq!(img.width, 2);
        assert_eq!(img.height, 2);
        assert!((img.rgba32f[0][0] - 1.0).abs() < 0.05);

        // Truncated huge-dimension header must fail cleanly without pre-allocating gigabytes.
        let fake_huge = b"#?RADIANCE\n\n-Y 8192 +X 8192\n\x00\x00\x00\x00";
        assert!(load_radiance_hdr(fake_huge).is_err());
    }
}
