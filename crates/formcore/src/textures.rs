//! CPU 2x2 box-filter mipmap builder, PNG texture decoder, and built-in Gobo / MatCap generators.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, OnceLock, RwLock};

use glam::Vec3;

use crate::color::{linear_to_srgb, srgb_to_linear};
use crate::state::GoboMode;

const MAX_PNG_INPUT_BYTES: usize = 32 * 1024 * 1024;
const MAX_TEXTURE_DIM: u32 = 4096;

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
        || info.width > MAX_TEXTURE_DIM
        || info.height > MAX_TEXTURE_DIM
    {
        return Err(format!(
            "PNG dimensions {}x{} out of bounds (1..={MAX_TEXTURE_DIM})",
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

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash2(x: i32, y: i32) -> f32 {
    let mut n = (x.wrapping_mul(374_761_393)).wrapping_add(y.wrapping_mul(668_265_263)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0x00ff_ffff) as f32 / 16_777_215.0
}

fn value_noise_2d(x: f32, y: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash2(ix, iy);
    let b = hash2(ix + 1, iy);
    let c = hash2(ix, iy + 1);
    let d = hash2(ix + 1, iy + 1);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uy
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
        _ => {
            let size = 256_u32;
            let mut rgba = Vec::with_capacity((size * size * 4) as usize);
            for py in 0..size {
                let v = (py as f32 + 0.5) / size as f32;
                let y = v * 2.0 - 1.0;
                for px in 0..size {
                    let u = (px as f32 + 0.5) / size as f32;
                    let x = u * 2.0 - 1.0;
                    let val = match mode {
                        GoboMode::Window => {
                            let outer = smoothstep(0.80, 0.74, x.abs().max(y.abs()));
                            let bar_v = smoothstep(0.055, 0.085, x.abs());
                            let bar_h = smoothstep(0.055, 0.085, y.abs());
                            let pane = outer * bar_v * bar_h;
                            0.04 + 0.96 * pane
                        }
                        GoboMode::Blinds => {
                            let outer = smoothstep(0.92, 0.84, x.abs().max(y.abs()));
                            let phase = (y * 5.2 + x * 0.25).rem_euclid(1.0);
                            let slat = smoothstep(0.30, 0.44, phase) * (1.0 - smoothstep(0.84, 0.94, phase));
                            0.05 + 0.95 * outer * slat
                        }
                        GoboMode::Foliage => {
                            let n1 = value_noise_2d(u * 7.5 + 1.3, v * 7.5 + 2.7);
                            let n2 = value_noise_2d(u * 15.0 + 5.1, v * 15.0 + 0.9);
                            let n3 = value_noise_2d(u * 29.0 + 3.4, v * 29.0 + 8.2);
                            let fbm = n1 * 0.52 + n2 * 0.32 + n3 * 0.16;
                            let edge_falloff = smoothstep(1.05, 0.68, x.hypot(y));
                            let dapple = smoothstep(0.41, 0.60, fbm);
                            0.08 + 0.92 * dapple * edge_falloff
                        }
                        GoboMode::Arch => {
                            let arch_r = (x / 0.58).hypot((y - 0.12) / 0.68);
                            let d_rect = (0.58 - x.abs()).min(y + 0.80);
                            let open = if y <= 0.12 {
                                smoothstep(-0.04, 0.04, d_rect)
                            } else {
                                smoothstep(1.04, 0.94, arch_r)
                            };
                            let mullion = smoothstep(0.035, 0.065, x.abs());
                            let transom = smoothstep(0.035, 0.065, (y - 0.12).abs());
                            0.05 + 0.95 * open * mullion * transom
                        }
                        GoboMode::Off | GoboMode::Custom => 1.0,
                    };
                    let b = (val.clamp(0.0, 1.0) * 255.0).round() as u8;
                    rgba.extend_from_slice(&[b, b, b, 255]);
                }
            }
            build_rgba8_mip_chain(size, size, rgba, false).expect("256x256 gobo")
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
        assert_eq!(win.mips.len(), 9);
        assert_eq!((win.mips[0].width, win.mips[0].height), (256, 256));
        let mc = cached_builtin_matcap(0);
        assert_eq!(mc.mips.len(), 9);
    }
}
