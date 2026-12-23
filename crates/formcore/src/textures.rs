//! CPU 2x2 box-filter mipmap builder, PNG texture decoder, and built-in Gobo / MatCap generators.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, OnceLock, RwLock};

use glam::Vec3;

use crate::color::{linear_to_srgb, srgb_to_linear};
use crate::state::GoboMode;

const MAX_PNG_INPUT_BYTES: usize = 32 * 1024 * 1024;
const MAX_TEXTURE_DIM: u32 = 4096;
pub const MAX_REF_PHOTO_DIM: u32 = 2048;
const MAX_REF_DECODE_DIM: u32 = 8192;

#[derive(Debug, Clone)]
pub struct CpuMipLevel {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CpuTextureMipChain {
    pub mips: Vec<CpuMipLevel>,
}

/// Builds a complete 2x2 box-filter mipmap pyramid down to `1x1` (matching WebGPU `mip_level_size`).
pub fn build_rgba8_mip_chain(
    width: u32,
    height: u32,
    rgba8: Vec<u8>,
    is_srgb: bool,
) -> Result<CpuTextureMipChain, String> {
    if width == 0 || height == 0 || width > MAX_TEXTURE_DIM || height > MAX_TEXTURE_DIM {
        return Err(format!("invalid texture dimensions {width}x{height}"));
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "texture byte size overflow".to_string())?;
    if rgba8.len() != expected {
        return Err(format!(
            "texture byte length {} != expected {expected}",
            rgba8.len()
        ));
    }

    let mut mips = Vec::new();
    mips.push(CpuMipLevel {
        width,
        height,
        rgba8,
    });

    while let Some(prev) = mips.last() {
        if prev.width == 1 && prev.height == 1 {
            break;
        }
        let next_w = (prev.width / 2).max(1);
        let next_h = (prev.height / 2).max(1);
        let mut next = Vec::with_capacity((next_w as usize) * (next_h as usize) * 4);
        let pw = prev.width as usize;
        let ph = prev.height as usize;

        for y in 0..next_h as usize {
            let y0 = (y * 2).min(ph - 1);
            let y1 = (y * 2 + 1).min(ph - 1);
            for x in 0..next_w as usize {
                let x0 = (x * 2).min(pw - 1);
                let x1 = (x * 2 + 1).min(pw - 1);
                let coords = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];

                let mut accum = [0.0_f32; 4];
                for &(sx, sy) in &coords {
                    let off = (sy * pw + sx) * 4;
                    for (c, acc) in accum[..3].iter_mut().enumerate() {
                        let v = prev.rgba8[off + c] as f32 / 255.0;
                        *acc += if is_srgb { srgb_to_linear(v) } else { v };
                    }
                    accum[3] += prev.rgba8[off + 3] as f32 / 255.0;
                }
                for &acc in &accum[..3] {
                    let avg = acc * 0.25;
                    let enc = if is_srgb { linear_to_srgb(avg) } else { avg };
                    next.push((enc.clamp(0.0, 1.0) * 255.0).round() as u8);
                }
                next.push(((accum[3] * 0.25).clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }

        mips.push(CpuMipLevel {
            width: next_w,
            height: next_h,
            rgba8: next,
        });
    }

    Ok(CpuTextureMipChain { mips })
}

/// Decodes arbitrary 8/16-bit PNG bytes (Gray, GrayAlpha, RGB, RGBA, Indexed) into tightly packed RGBA8.
pub fn decode_png_to_rgba8(png_bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    decode_png_to_rgba8_limit(png_bytes, MAX_TEXTURE_DIM)
}

/// Decodes arbitrary 8/16-bit PNG bytes up to `max_dim` per side into tightly packed RGBA8.
pub fn decode_png_to_rgba8_limit(
    png_bytes: &[u8],
    max_dim: u32,
) -> Result<(u32, u32, Vec<u8>), String> {
    if png_bytes.is_empty() || png_bytes.len() > MAX_PNG_INPUT_BYTES {
        return Err("PNG byte buffer empty or exceeds 32 MB limit".to_string());
    }
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG header decode failed: {e}"))?;
    let info = reader.info();
    if info.width == 0
        || info.height == 0
        || info.width > max_dim
        || info.height > max_dim
        || (info.width as u64) * (info.height as u64) > 64 * 1024 * 1024
    {
        return Err(format!(
            "PNG dimensions {}x{} out of bounds (1..={max_dim})",
            info.width, info.height
        ));
    }
    let out_size = reader
        .output_buffer_size()
        .ok_or_else(|| "PNG output size overflow".to_string())?;
    let mut raw = vec![0_u8; out_size];
    let frame_info = reader
        .next_frame(&mut raw)
        .map_err(|e| format!("PNG frame decode failed: {e}"))?;
    raw.truncate(frame_info.buffer_size());

    let px_count = (frame_info.width as usize)
        .checked_mul(frame_info.height as usize)
        .ok_or_else(|| "PNG pixel count overflow".to_string())?;

    let rgba = match frame_info.color_type {
        png::ColorType::Rgba => {
            if raw.len() != px_count * 4 {
                return Err("PNG RGBA buffer length mismatch".to_string());
            }
            raw
        }
        png::ColorType::Rgb => {
            if raw.len() != px_count * 3 {
                return Err("PNG RGB buffer length mismatch".to_string());
            }
            let mut out = Vec::with_capacity(px_count * 4);
            for c in raw.chunks_exact(3) {
                out.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
            out
        }
        png::ColorType::Grayscale => {
            if raw.len() != px_count {
                return Err("PNG Grayscale buffer length mismatch".to_string());
            }
            let mut out = Vec::with_capacity(px_count * 4);
            for &g in &raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            if raw.len() != px_count * 2 {
                return Err("PNG GrayscaleAlpha buffer length mismatch".to_string());
            }
            let mut out = Vec::with_capacity(px_count * 4);
            for c in raw.chunks_exact(2) {
                out.extend_from_slice(&[c[0], c[0], c[0], c[1]]);
            }
            out
        }
        other => return Err(format!("unsupported decoded PNG color type {other:?}")),
    };

    Ok((frame_info.width, frame_info.height, rgba))
}

/// Decodes a user Gobo PNG mask and builds a linear-space 2x2 box-filter mipmap chain.
pub fn build_gobo_mip_chain_from_png(png_bytes: &[u8]) -> Result<CpuTextureMipChain, String> {
    let (w, h, rgba) = decode_png_to_rgba8(png_bytes)?;

    // Support both opaque luminance masks (white-on-black) and alpha cutouts (black silhouette on transparent).
    let mut has_dark_rgb = false;
    let mut has_transparent = false;
    for px in rgba.chunks_exact(4) {
        if px[3] < 245 {
            has_transparent = true;
        }
        let luma = (0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32) / 255.0;
        if px[3] > 20 && luma < 0.35 {
            has_dark_rgb = true;
        }
    }

    let mut mask_rgba = Vec::with_capacity(rgba.len());
    for px in rgba.chunks_exact(4) {
        let luma = (0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32) / 255.0;
        let alpha = px[3] as f32 / 255.0;
        let transmittance = if has_transparent && !has_dark_rgb {
            // White silhouette on transparent background -> alpha drives transmittance.
            alpha * luma
        } else if has_transparent && luma < 0.15 && alpha > 0.5 {
            // Opaque black occluder shapes on transparent background -> invert alpha.
            1.0 - alpha
        } else {
            luma * alpha
        };
        let m = (transmittance.clamp(0.0, 1.0) * 255.0).round() as u8;
        mask_rgba.extend_from_slice(&[m, m, m, 255]);
    }

    build_rgba8_mip_chain(w, h, mask_rgba, false)
}

/// Decodes a user MatCap PNG sphere image and builds an sRGB-aware 2x2 box-filter mipmap chain.
pub fn build_matcap_mip_chain_from_png(png_bytes: &[u8]) -> Result<CpuTextureMipChain, String> {
    let (w, h, rgba) = decode_png_to_rgba8(png_bytes)?;
    build_rgba8_mip_chain(w, h, rgba, true)
}

/// Downscales an sRGB RGBA8 image so `max(width, height) <= max_dim`, preserving aspect ratio.
/// Uses iterative linear-space 2x2 box reductions followed by a final linear-space bilinear pass.
pub fn downscale_rgba8_max_dim(
    rgba8: &[u8],
    width: u32,
    height: u32,
    max_dim: u32,
) -> Result<(u32, u32, Vec<u8>), String> {
    if width == 0 || height == 0 || max_dim == 0 {
        return Err(format!("invalid dimensions {width}x{height} (max_dim={max_dim})"));
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "reference photo byte size overflow".to_string())?;
    if rgba8.len() != expected {
        return Err(format!(
            "reference photo byte length {} != expected {expected}",
            rgba8.len()
        ));
    }
    if width <= max_dim && height <= max_dim {
        return Ok((width, height, rgba8.to_vec()));
    }

    let mut cur_w = width;
    let mut cur_h = height;
    let mut cur_buf = rgba8.to_vec();

    // Halve iteratively while image is >= 2x target bound so bilinear pass has minimal aliasing.
    while cur_w > max_dim * 2 || cur_h > max_dim * 2 {
        let next_w = (cur_w / 2).max(1);
        let next_h = (cur_h / 2).max(1);
        let mut next = Vec::with_capacity((next_w as usize) * (next_h as usize) * 4);
        let pw = cur_w as usize;
        let ph = cur_h as usize;
        for y in 0..next_h as usize {
            let y0 = (y * 2).min(ph - 1);
            let y1 = (y * 2 + 1).min(ph - 1);
            for x in 0..next_w as usize {
                let x0 = (x * 2).min(pw - 1);
                let x1 = (x * 2 + 1).min(pw - 1);
                let coords = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];
                let mut acc = [0.0_f32; 4];
                for &(sx, sy) in &coords {
                    let off = (sy * pw + sx) * 4;
                    acc[0] += srgb_to_linear(cur_buf[off] as f32 / 255.0);
                    acc[1] += srgb_to_linear(cur_buf[off + 1] as f32 / 255.0);
                    acc[2] += srgb_to_linear(cur_buf[off + 2] as f32 / 255.0);
                    acc[3] += cur_buf[off + 3] as f32 / 255.0;
                }
                next.push((linear_to_srgb(acc[0] * 0.25) * 255.0).round().clamp(0.0, 255.0) as u8);
                next.push((linear_to_srgb(acc[1] * 0.25) * 255.0).round().clamp(0.0, 255.0) as u8);
                next.push((linear_to_srgb(acc[2] * 0.25) * 255.0).round().clamp(0.0, 255.0) as u8);
                next.push(((acc[3] * 0.25) * 255.0).round().clamp(0.0, 255.0) as u8);
            }
        }
        cur_w = next_w;
        cur_h = next_h;
        cur_buf = next;
    }

    if cur_w <= max_dim && cur_h <= max_dim {
        return Ok((cur_w, cur_h, cur_buf));
    }

    let scale = (max_dim as f32 / cur_w as f32).min(max_dim as f32 / cur_h as f32);
    let dst_w = ((cur_w as f32 * scale).round() as u32).clamp(1, max_dim);
    let dst_h = ((cur_h as f32 * scale).round() as u32).clamp(1, max_dim);
    let mut dst = Vec::with_capacity((dst_w as usize) * (dst_h as usize) * 4);
    let sw = cur_w as usize;
    let sh = cur_h as usize;

    for dy in 0..dst_h {
        let fy = ((dy as f32 + 0.5) / dst_h as f32) * cur_h as f32 - 0.5;
        let y0 = (fy.floor() as isize).clamp(0, sh as isize - 1) as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = (fy - y0 as f32).clamp(0.0, 1.0);
        for dx in 0..dst_w {
            let fx = ((dx as f32 + 0.5) / dst_w as f32) * cur_w as f32 - 0.5;
            let x0 = (fx.floor() as isize).clamp(0, sw as isize - 1) as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let wx = (fx - x0 as f32).clamp(0.0, 1.0);

            let idx00 = (y0 * sw + x0) * 4;
            let idx10 = (y0 * sw + x1) * 4;
            let idx01 = (y1 * sw + x0) * 4;
            let idx11 = (y1 * sw + x1) * 4;

            let w00 = (1.0 - wx) * (1.0 - wy);
            let w10 = wx * (1.0 - wy);
            let w01 = (1.0 - wx) * wy;
            let w11 = wx * wy;

            for c in 0..3 {
                let v = srgb_to_linear(cur_buf[idx00 + c] as f32 / 255.0) * w00
                    + srgb_to_linear(cur_buf[idx10 + c] as f32 / 255.0) * w10
                    + srgb_to_linear(cur_buf[idx01 + c] as f32 / 255.0) * w01
                    + srgb_to_linear(cur_buf[idx11 + c] as f32 / 255.0) * w11;
                dst.push((linear_to_srgb(v) * 255.0).round().clamp(0.0, 255.0) as u8);
            }
            let a = (cur_buf[idx00 + 3] as f32 * w00
                + cur_buf[idx10 + 3] as f32 * w10
                + cur_buf[idx01 + 3] as f32 * w01
                + cur_buf[idx11 + 3] as f32 * w11)
                / 255.0;
            dst.push((a * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }

    Ok((dst_w, dst_h, dst))
}

/// Validates and downscales an sRGB RGBA8 reference photo to `<= 2048px` per side.
pub fn prepare_ref_photo_rgba8(
    width: u32,
    height: u32,
    rgba8: &[u8],
) -> Result<(u32, u32, Vec<u8>), String> {
    downscale_rgba8_max_dim(rgba8, width, height, MAX_REF_PHOTO_DIM)
}

/// Decodes a PNG reference photo and downscales to `<= 2048px` per side if larger.
pub fn decode_ref_photo_png(png_bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let (w, h, rgba) = decode_png_to_rgba8_limit(png_bytes, MAX_REF_DECODE_DIM)?;
    downscale_rgba8_max_dim(&rgba, w, h, MAX_REF_PHOTO_DIM)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if denom.abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash01(seed: u32) -> f32 {
    let mut n = seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    n = ((n >> ((n >> 28) + 4)) ^ n).wrapping_mul(277_803_737);
    n = (n >> 22) ^ n;
    (n & 0x00ff_ffff) as f32 / 16_777_215.0
}

#[allow(clippy::too_many_arguments)]
fn stamp_toroidal_branch(
    buf: &mut [f32],
    size: i32,
    p0: [f32; 2],
    p1: [f32; 2],
    bow: f32,
    r0: f32,
    r1: f32,
    occ: f32,
) {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let seg_len = dx.hypot(dy).max(1e-4);
    let nx = -dy / seg_len;
    let ny = dx / seg_len;
    let pad = r0.max(r1) + bow.abs() + 0.025;
    let min_u = p0[0].min(p1[0]) - pad;
    let max_u = p0[0].max(p1[0]) + pad;
    let min_v = p0[1].min(p1[1]) - pad;
    let max_v = p0[1].max(p1[1]) + pad;

    let ix0 = (min_u * size as f32).floor() as i32;
    let ix1 = (max_u * size as f32).ceil() as i32;
    let iy0 = (min_v * size as f32).floor() as i32;
    let iy1 = (max_v * size as f32).ceil() as i32;
    let inv_size = 1.0 / size as f32;
    let feather = 0.004;

    for iy in iy0..=iy1 {
        let v = (iy as f32 + 0.5) * inv_size;
        let wy = iy.rem_euclid(size) as usize;
        for ix in ix0..=ix1 {
            let u = (ix as f32 + 0.5) * inv_size;
            let t = (((u - p0[0]) * dx + (v - p0[1]) * dy) / (seg_len * seg_len)).clamp(0.0, 1.0);
            let bend = 4.0 * t * (1.0 - t) * bow;
            let bx = p0[0] + dx * t + nx * bend;
            let by = p0[1] + dy * t + ny * bend;
            let dist = (u - bx).hypot(v - by);
            let radius = r0 + (r1 - r0) * t;
            let cov = smoothstep(radius + feather, radius - feather, dist);
            if cov > 0.0 {
                let wx = ix.rem_euclid(size) as usize;
                let idx = wy * (size as usize) + wx;
                let val = 1.0 - cov * (1.0 - occ);
                buf[idx] = buf[idx].min(val);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stamp_toroidal_leaf(
    buf: &mut [f32],
    size: i32,
    cx: f32,
    cy: f32,
    angle: f32,
    half_len: f32,
    half_wid: f32,
    bow: f32,
    occ: f32,
    feather: f32,
) {
    let reach = half_len.max(half_wid) + bow.abs() + feather + 0.01;
    let ix0 = ((cx - reach) * size as f32).floor() as i32;
    let ix1 = ((cx + reach) * size as f32).ceil() as i32;
    let iy0 = ((cy - reach) * size as f32).floor() as i32;
    let iy1 = ((cy + reach) * size as f32).ceil() as i32;
    let inv_size = 1.0 / size as f32;
    let ca = angle.cos();
    let sa = angle.sin();

    for iy in iy0..=iy1 {
        let dv = (iy as f32 + 0.5) * inv_size - cy;
        let wy = iy.rem_euclid(size) as usize;
        for ix in ix0..=ix1 {
            let du = (ix as f32 + 0.5) * inv_size - cx;
            let along = du * ca + dv * sa;
            let across = -du * sa + dv * ca;
            let t = along / half_len;
            let sd = if t.abs() <= 1.0 {
                let half_w = half_wid * (1.0 - t * t).max(0.0).powf(0.82);
                let curved_across = across - bow * (1.0 - t * t);
                let slope = (1.64 * half_wid * t.abs()) / half_len.max(1e-4);
                (curved_across.abs() - half_w) / (1.0 + slope * slope).sqrt()
            } else {
                (along - t.signum() * half_len).hypot(across)
            };
            let cov = smoothstep(feather, -feather, sd);
            if cov > 0.0 {
                let wx = ix.rem_euclid(size) as usize;
                let idx = wy * (size as usize) + wx;
                let val = 1.0 - cov * (1.0 - occ);
                buf[idx] = buf[idx].min(val);
            }
        }
    }
}

fn generate_foliage_gobo_grid(size: u32) -> Vec<f32> {
    let mut buf = vec![1.0_f32; (size * size) as usize];
    let sz = size as i32;

    // 5 diagonal curved canopy branches crossing the seamless [0, 1]^2 tile.
    let branches = [
        ([-0.05, 0.14], [0.58, 0.34], 0.04, 0.009, 0.004),
        ([0.46, 0.02], [1.06, 0.28], -0.05, 0.008, 0.0035),
        ([0.10, 0.58], [0.76, 0.84], 0.06, 0.010, 0.004),
        ([0.55, 0.48], [1.08, 0.72], -0.04, 0.008, 0.0035),
        ([-0.08, 0.84], [0.44, 1.06], 0.03, 0.007, 0.0035),
    ];
    for &(p0, p1, bow, r0, r1) in &branches {
        stamp_toroidal_branch(&mut buf, sz, p0, p1, bow, r0, r1, 0.05);
    }

    // Back canopy layer: softer slightly lighter leaves for dappled depth.
    for i in 0..22_u32 {
        let u = hash01(100 + i * 7);
        let v = hash01(101 + i * 11);
        let angle = (hash01(102 + i * 13) - 0.5) * std::f32::consts::PI + 0.45;
        let half_len = 0.075 + hash01(103 + i * 17) * 0.040;
        let half_wid = half_len * (0.34 + hash01(104 + i * 19) * 0.10);
        let bow = (hash01(105 + i * 23) - 0.5) * 0.018;
        stamp_toroidal_leaf(&mut buf, sz, u, v, angle, half_len, half_wid, bow, 0.36, 0.010);
    }

    // Foreground sharp botanical sprays anchored along the curved twigs.
    for (bi, &(p0, p1, bow, _, _)) in branches.iter().enumerate() {
        let dx = p1[0] - p0[0];
        let dy = p1[1] - p0[1];
        let seg_len = dx.hypot(dy).max(1e-4);
        let base_angle = dy.atan2(dx);
        let nx = -dy / seg_len;
        let ny = dx / seg_len;
        let count = 11_u32;
        for li in 0..count {
            let seed = 1000 + (bi as u32) * 100 + li * 9;
            let t = (li as f32 + 0.5) / count as f32 + (hash01(seed) - 0.5) * 0.06;
            let t_clamped = t.clamp(0.05, 0.95);
            let bend = 4.0 * t_clamped * (1.0 - t_clamped) * bow;
            let side = if li % 2 == 0 { 1.0 } else { -1.0 };
            let half_len = 0.068 + hash01(seed + 1) * 0.036;
            let half_wid = half_len * (0.36 + hash01(seed + 2) * 0.10);
            let offset = (half_len * 0.62 + 0.014) * side;
            let leaf_angle = base_angle + side * (0.58 + hash01(seed + 3) * 0.42);
            let cx = p0[0] + dx * t_clamped + nx * (bend + offset);
            let cy = p0[1] + dy * t_clamped + ny * (bend + offset);
            let leaf_bow = side * (0.008 + hash01(seed + 4) * 0.010);
            stamp_toroidal_leaf(&mut buf, sz, cx, cy, leaf_angle, half_len, half_wid, leaf_bow, 0.04, 0.0035);
        }
    }

    buf
}

/// Returns a process-cached built-in Gobo mask texture with full CPU 2x2 box-filter mipmap chain.
pub fn cached_builtin_gobo(mode: GoboMode) -> Arc<CpuTextureMipChain> {
    static CACHE: OnceLock<RwLock<HashMap<u32, Arc<CpuTextureMipChain>>>> = OnceLock::new();
    let key = mode.gpu_code();
    let lock = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Ok(guard) = lock.read() {
        if let Some(hit) = guard.get(&key) {
            return Arc::clone(hit);
        }
    }

    let chain = match mode {
        GoboMode::Off | GoboMode::Custom => {
            let white = vec![255_u8; 4 * 4 * 4];
            build_rgba8_mip_chain(4, 4, white, false).expect("4x4 white gobo")
        }
        GoboMode::Foliage => {
            let size = 512_u32;
            let grid = generate_foliage_gobo_grid(size);
            let mut rgba = Vec::with_capacity((size * size * 4) as usize);
            for val in grid {
                let b = (val.clamp(0.0, 1.0) * 255.0).round() as u8;
                rgba.extend_from_slice(&[b, b, b, 255]);
            }
            build_rgba8_mip_chain(size, size, rgba, false).expect("512x512 foliage gobo")
        }
        _ => {
            let size = 512_u32;
            let mut rgba = Vec::with_capacity((size * size * 4) as usize);
            for py in 0..size {
                let v = (py as f32 + 0.5) / size as f32;
                let y_up = 1.0 - v * 2.0;
                for px in 0..size {
                    let u = (px as f32 + 0.5) / size as f32;
                    let x = u * 2.0 - 1.0;
                    let val = match mode {
                        GoboMode::Window => {
                            let qx = x.abs() - (0.72 - 0.025);
                            let qy = y_up.abs() - (0.78 - 0.025);
                            let sd_outer = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - 0.025;
                            let opening = smoothstep(0.012, -0.012, sd_outer);
                            let bar_v = smoothstep(0.024, 0.036, x.abs());
                            let bar_h = smoothstep(0.024, 0.036, y_up.abs());
                            0.03 + 0.97 * opening * bar_v * bar_h
                        }
                        GoboMode::Blinds => {
                            let slats = 6.0_f32;
                            let phase = (v * slats).fract();
                            let slit = smoothstep(0.16, 0.21, phase) * smoothstep(0.74, 0.69, phase);
                            let d_cord = (u - 0.22).abs().min((u - 0.78).abs());
                            let cord = 0.34 + 0.66 * smoothstep(0.004, 0.011, d_cord);
                            0.03 + 0.97 * slit * cord
                        }
                        GoboMode::Arch => {
                            let arch_w = 0.56_f32;
                            let arch_h = 0.62_f32;
                            let y_spring = 0.16_f32;
                            let y_sill = -0.80_f32;
                            let sd_open = if y_up >= y_spring {
                                ((x / arch_w).hypot((y_up - y_spring) / arch_h) - 1.0)
                                    * 0.5
                                    * (arch_w + arch_h)
                            } else {
                                let dx = x.abs() - arch_w;
                                let dy = y_sill - y_up;
                                dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0)
                            };
                            let open = smoothstep(0.012, -0.012, sd_open);
                            0.03 + 0.97 * open
                        }
                        GoboMode::Off | GoboMode::Custom | GoboMode::Foliage => 1.0,
                    };
                    let b = (val.clamp(0.0, 1.0) * 255.0).round() as u8;
                    rgba.extend_from_slice(&[b, b, b, 255]);
                }
            }
            build_rgba8_mip_chain(size, size, rgba, false).expect("512x512 gobo")
        }
    };

    let arc = Arc::new(chain);
    if let Ok(mut guard) = lock.write() {
        return Arc::clone(guard.entry(key).or_insert_with(|| Arc::clone(&arc)));
    }
    arc
}

/// Returns a process-cached built-in studio MatCap sphere texture (`0..=3`):
/// - `0`: Plaster Clay
/// - `1`: Warm Terracotta
/// - `2`: Satin Ceramic
/// - `3`: Brushed Bronze
pub fn cached_builtin_matcap(preset_id: u32) -> Arc<CpuTextureMipChain> {
    static CACHE: OnceLock<RwLock<HashMap<u32, Arc<CpuTextureMipChain>>>> = OnceLock::new();
    let key = preset_id % 4;
    let lock = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Ok(guard) = lock.read() {
        if let Some(hit) = guard.get(&key) {
            return Arc::clone(hit);
        }
    }

    let size = 256_u32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    let key_dir = Vec3::new(0.48, 0.62, 0.62).normalize();
    let rim_dir = Vec3::new(-0.72, 0.25, -0.64).normalize();
    let view_dir = Vec3::Z;

    for py in 0..size {
        let ny_raw = 1.0 - ((py as f32 + 0.5) / size as f32) * 2.0;
        for px in 0..size {
            let nx_raw = ((px as f32 + 0.5) / size as f32) * 2.0 - 1.0;
            let r2 = nx_raw * nx_raw + ny_raw * ny_raw;
            // Clamp exterior pixels onto the unit silhouette circle to prevent dark border bleed.
            let (nx, ny, nz) = if r2 > 0.996 {
                let inv = 0.998 / r2.sqrt().max(1e-5);
                (nx_raw * inv, ny_raw * inv, (1.0 - 0.998 * 0.998_f32).sqrt())
            } else {
                (nx_raw, ny_raw, (1.0 - r2).sqrt())
            };
            let n = Vec3::new(nx, ny, nz).normalize();
            let ndotl = n.dot(key_dir).max(0.0);
            let half_v = (key_dir + view_dir).normalize();
            let ndoth = n.dot(half_v).max(0.0);
            let ndotv = n.dot(view_dir).clamp(0.0, 1.0);
            let fres = (1.0 - ndotv).powf(4.0);
            let rim = n.dot(rim_dir).max(0.0);
            let hemi = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);

            let lin_rgb = match key {
                // 0: Plaster Clay
                0 => {
                    let base = Vec3::new(0.54, 0.51, 0.47);
                    let sky = Vec3::new(0.24, 0.27, 0.32).lerp(Vec3::new(0.42, 0.44, 0.48), hemi);
                    let spec = ndoth.powf(18.0) * 0.14;
                    base * (ndotl * 1.15 + sky * 0.55) + Vec3::splat(spec + fres * 0.08)
                }
                // 1: Warm Terracotta
                1 => {
                    let base = Vec3::new(0.56, 0.25, 0.16);
                    let wrap = ((n.dot(key_dir) + 0.35) / 1.35).clamp(0.0, 1.0);
                    let bounce = Vec3::new(0.16, 0.14, 0.18).lerp(Vec3::new(0.28, 0.22, 0.20), hemi);
                    let spec = ndoth.powf(24.0) * 0.16;
                    base * (ndotl * 1.1 + wrap * 0.22 + bounce) + Vec3::splat(spec + rim * 0.12)
                }
                // 2: Satin Ceramic
                2 => {
                    let base = Vec3::new(0.48, 0.52, 0.55);
                    let sky = Vec3::new(0.16, 0.19, 0.24).lerp(Vec3::new(0.36, 0.42, 0.48), hemi);
                    let coat = ndoth.powf(120.0) * 1.1 + ndoth.powf(22.0) * 0.22;
                    let rim_col = Vec3::new(0.55, 0.72, 0.90) * (fres * 0.55 + rim * 0.18);
                    base * (ndotl * 0.95 + sky * 0.5) + Vec3::splat(coat) + rim_col
                }
                // 3: Brushed Bronze
                _ => {
                    let metal = Vec3::new(0.58, 0.39, 0.22);
                    let aniso_streak = 1.0 + 0.12 * (n.x * 24.0).sin();
                    let spec_broad = ndoth.powf(14.0) * 0.85 * aniso_streak;
                    let spec_sharp = ndoth.powf(72.0) * 1.25;
                    let sky = Vec3::new(0.10, 0.08, 0.07).lerp(Vec3::new(0.44, 0.38, 0.32), hemi);
                    metal * (sky * 0.85 + ndotl * 0.65 + spec_broad + spec_sharp)
                        + Vec3::new(0.85, 0.65, 0.42) * fres * 0.45
                }
            };

            // Soft Reinhard roll-off into sRGB [0, 1] so baked MatCap keeps highlight detail.
            let mapped = lin_rgb / (Vec3::ONE + lin_rgb * 0.35);
            let r = (linear_to_srgb(mapped.x) * 255.0).round().clamp(0.0, 255.0) as u8;
            let g = (linear_to_srgb(mapped.y) * 255.0).round().clamp(0.0, 255.0) as u8;
            let b = (linear_to_srgb(mapped.z) * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }

    let chain = build_rgba8_mip_chain(size, size, rgba, true).expect("256x256 matcap");
    let arc = Arc::new(chain);
    if let Ok(mut guard) = lock.write() {
        return Arc::clone(guard.entry(key).or_insert_with(|| Arc::clone(&arc)));
    }
    arc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_2x2_box_mipmap_chain_reaches_1x1_for_pot_and_npot() {
        let px = vec![128_u8; 16 * 16 * 4];
        let pot = build_rgba8_mip_chain(16, 16, px, false).unwrap();
        assert_eq!(pot.mips.len(), 5);
        assert_eq!((pot.mips[0].width, pot.mips[0].height), (16, 16));
        assert_eq!((pot.mips[4].width, pot.mips[4].height), (1, 1));
        assert_eq!(pot.mips[4].rgba8, vec![128, 128, 128, 128]);

        let npot_px = vec![200_u8; 13 * 7 * 4];
        let npot = build_rgba8_mip_chain(13, 7, npot_px, true).unwrap();
        assert_eq!((npot.mips.last().unwrap().width, npot.mips.last().unwrap().height), (1, 1));
        assert_eq!(npot.mips.last().unwrap().rgba8, vec![200, 200, 200, 200]);

        let win = cached_builtin_gobo(GoboMode::Window);
        assert_eq!(win.mips.len(), 10);
        assert_eq!((win.mips[0].width, win.mips[0].height), (512, 512));
        let px_at = |chain: &CpuTextureMipChain, x: u32, y: u32| -> u8 {
            chain.mips[0].rgba8[((y * 512 + x) * 4) as usize]
        };
        assert!(px_at(&win, 256, 256) < 40, "window center mullion should be dark");
        assert!(px_at(&win, 160, 160) > 220, "window inner pane should be bright");
        assert!(px_at(&win, 12, 12) < 30, "window outer masonry should be dark");

        let blinds = cached_builtin_gobo(GoboMode::Blinds);
        assert_eq!((blinds.mips[0].width, blinds.mips[0].height), (512, 512));
        let mut b_min = 255_u8;
        let mut b_max = 0_u8;
        for y in 0..512 {
            let v = px_at(&blinds, 256, y);
            b_min = b_min.min(v);
            b_max = b_max.max(v);
        }
        assert!(b_min < 30 && b_max > 220, "blinds should alternate sharp slats");
        assert!((px_at(&blinds, 256, 0) as i32 - px_at(&blinds, 256, 511) as i32).abs() <= 12);
        assert!((px_at(&blinds, 0, 210) as i32 - px_at(&blinds, 511, 210) as i32).abs() <= 2);

        let foliage = cached_builtin_gobo(GoboMode::Foliage);
        assert_eq!((foliage.mips[0].width, foliage.mips[0].height), (512, 512));
        let total = 512 * 512;
        let bright_cnt = foliage.mips[0].rgba8.chunks_exact(4).filter(|p| p[0] > 200).count();
        let dark_cnt = foliage.mips[0].rgba8.chunks_exact(4).filter(|p| p[0] < 60).count();
        let bright_pct = (bright_cnt as f32 / total as f32) * 100.0;
        let dark_pct = (dark_cnt as f32 / total as f32) * 100.0;
        assert!(
            (25.0..=70.0).contains(&bright_pct) && dark_pct >= 20.0,
            "foliage balance unexpected: bright={bright_pct:.1}%, dark={dark_pct:.1}%"
        );

        let arch = cached_builtin_gobo(GoboMode::Arch);
        assert_eq!((arch.mips[0].width, arch.mips[0].height), (512, 512));
        assert!(px_at(&arch, 256, 100) > 220, "arch crown must be bright at top");
        assert!(px_at(&arch, 256, 16) < 30, "arch wall above crown must be dark");
        assert!(px_at(&arch, 256, 360) > 220, "arch lower portal must be bright");
        assert!(px_at(&arch, 24, 360) < 30, "arch side wall must be dark");
        assert!(px_at(&arch, 256, 495) < 30, "arch sill below floor must be dark");

        let mc = cached_builtin_matcap(0);
        assert_eq!(mc.mips.len(), 9);
    }
}
