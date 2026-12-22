//! Procedural equirectangular studio HDRI generators matching `assets/manifest.json`.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, OnceLock, RwLock};

use glam::Vec3;

/// Generates an equirectangular RGBA32F buffer (`width * height` pixels) for one of the 4
/// built-in studio HDRIs:
/// - `0`: `softbox_dome`
/// - `1`: `north_light`
/// - `2`: `warm_rim`
/// - `3`: `golden_sky`
pub fn generate_procedural_hdri(index: u32, width: u32, height: u32) -> Vec<[f32; 4]> {
    let w = width.max(4);
    let h = height.max(2);
    let mut pixels = Vec::with_capacity((w * h) as usize);

    let mut sin_phi = Vec::with_capacity(w as usize);
    let mut cos_phi = Vec::with_capacity(w as usize);
    for x in 0..w {
        let u = (x as f32 + 0.5) / w as f32;
        let phi = (u - 0.5) * TAU;
        sin_phi.push(phi.sin());
        cos_phi.push(phi.cos());
    }

    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        let theta = v * PI; // 0 = +Y zenith, PI = -Y nadir
        let sin_t = theta.sin();
        let cos_t = theta.cos();

        for x in 0..w as usize {
            let dir = Vec3::new(sin_t * sin_phi[x], cos_t, sin_t * cos_phi[x]);
            let rgb = eval_hdri_dir(index, dir);
            pixels.push([rgb.x, rgb.y, rgb.z, 1.0]);
        }
    }
    pixels
}

#[inline]
fn softbox_lobe(dir: Vec3, unit_center: Vec3, sharpness: f32, color: Vec3) -> Vec3 {
    let d = dir.dot(unit_center).max(0.0);
    color * d.powf(sharpness)
}

fn eval_hdri_dir(index: u32, dir: Vec3) -> Vec3 {
    // Pre-normalized lobe centers (eliminating 65,536+ redundant .normalize() calls).
    const C0_OVERHEAD: Vec3 = Vec3::new(0.250_537_1, 0.881_890_6, 0.400_859_36);
    const C0_BOUNCE: Vec3 = Vec3::new(-0.569_802_9, -0.455_842_32, 0.683_763_44);
    const C1_WIN: Vec3 = Vec3::new(0.549_450_6, 0.619_380_6, 0.559_440_55);
    const C1_FLOOR: Vec3 = Vec3::new(-0.212_132_03, -0.954_594_14, 0.212_132_03);
    const C2_RIM: Vec3 = Vec3::new(-0.647_418_5, 0.348_609_95, -0.677_299_3);
    const C2_FILL: Vec3 = Vec3::new(0.611_620_8, 0.203_873_6, 0.764_526);
    const C3_SUN: Vec3 = Vec3::new(0.749_625_3, 0.279_860_1, 0.599_700_2);

    let up_hemi = (dir.y * 0.5 + 0.5).clamp(0.0, 1.0);
    match index % 4 {
        // 0: Softbox Dome — neutral studio ceiling softbox + soft wrap fill
        0 => {
            let base = Vec3::new(0.14, 0.15, 0.17).lerp(Vec3::new(0.46, 0.48, 0.52), up_hemi);
            let overhead = softbox_lobe(dir, C0_OVERHEAD, 8.0, Vec3::splat(2.4));
            let bounce = softbox_lobe(dir, C0_BOUNCE, 3.0, Vec3::new(0.28, 0.27, 0.26));
            base + overhead + bounce
        }
        // 1: North Light — cool north window + warm studio floor bounce
        1 => {
            let sky = Vec3::new(0.10, 0.11, 0.13).lerp(Vec3::new(0.42, 0.50, 0.65), up_hemi);
            let window = softbox_lobe(dir, C1_WIN, 10.0, Vec3::new(2.2, 2.5, 3.0));
            let floor = softbox_lobe(dir, C1_FLOOR, 2.5, Vec3::new(0.32, 0.26, 0.20));
            sky + window + floor
        }
        // 2: Warm Rim — moody dark studio with warm amber kicker and cool ambient
        2 => {
            let ambient = Vec3::new(0.07, 0.08, 0.11).lerp(Vec3::new(0.18, 0.21, 0.28), up_hemi);
            let rim = softbox_lobe(dir, C2_RIM, 14.0, Vec3::new(3.4, 1.9, 0.85));
            let fill = softbox_lobe(dir, C2_FILL, 4.0, Vec3::new(0.35, 0.42, 0.58));
            ambient + rim + fill
        }
        // 3: Golden Sky — golden-hour sun horizon + cobalt zenith
        _ => {
            let horizon = (1.0 - dir.y.abs()).powf(3.0);
            let sky = Vec3::new(0.16, 0.15, 0.16).lerp(Vec3::new(0.24, 0.38, 0.68), up_hemi);
            let glow = Vec3::new(0.85, 0.50, 0.22) * horizon * 0.55;
            let sun = softbox_lobe(dir, C3_SUN, 18.0, Vec3::new(3.8, 2.5, 1.25));
            sky + glow + sun
        }
    }
}

/// Returns a process-cached `PrefilteredIbl` for any of the 4 built-in procedural studio HDRIs.
pub fn cached_procedural_ibl(index: u32, ibl_w: u32, ibl_h: u32) -> Arc<PrefilteredIbl> {
    type IblCacheMap = HashMap<(u32, u32, u32), Arc<PrefilteredIbl>>;
    static CACHE: OnceLock<RwLock<IblCacheMap>> = OnceLock::new();
    let key = (index % 4, ibl_w.max(4), ibl_h.max(2));
    let lock = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Ok(guard) = lock.read() {
        if let Some(hit) = guard.get(&key) {
            return Arc::clone(hit);
        }
    }
    let pixels = generate_procedural_hdri(key.0, key.1, key.2);
    let built = Arc::new(build_prefiltered_ibl(key.1, key.2, &pixels, key.1, key.2));
    if let Ok(mut guard) = lock.write() {
        return Arc::clone(guard.entry(key).or_insert_with(|| Arc::clone(&built)));
    }
    built
}

/// Single equirectangular mip level stored as linear RGBA32F pixels.
#[derive(Debug, Clone)]
pub struct IblMipLevel {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[f32; 4]>,
}

/// Pre-filtered specular GGX mip chain + SH-convolved diffuse irradiance map.
#[derive(Debug, Clone)]
pub struct PrefilteredIbl {
    pub spec_mips: Vec<IblMipLevel>,
    pub irrad_width: u32,
    pub irrad_height: u32,
    pub irrad_pixels: Vec<[f32; 4]>,
}

#[inline]
fn sample_equirect_bilinear(
    src_w: u32,
    src_h: u32,
    src_pixels: &[[f32; 4]],
    dir: Vec3,
) -> [f32; 3] {
    let d = dir;
    let phi = d.x.atan2(d.z);
    let theta = d.y.clamp(-1.0, 1.0).acos();
    let u = (phi / TAU + 0.5).rem_euclid(1.0);
    let v = (theta / PI).clamp(0.0, 1.0);

    let fx = u * src_w as f32 - 0.5;
    let fy = v * src_h as f32 - 0.5;
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let w_i = src_w as i32;
    let h_i = src_h as i32;
    let x_0 = x0.rem_euclid(w_i) as usize;
    let x_1 = (x0 + 1).rem_euclid(w_i) as usize;
    let y_0 = y0.clamp(0, h_i - 1) as usize;
    let y_1 = (y0 + 1).clamp(0, h_i - 1) as usize;

    let stride = src_w as usize;
    let p00 = src_pixels[y_0 * stride + x_0];
    let p10 = src_pixels[y_0 * stride + x_1];
    let p01 = src_pixels[y_1 * stride + x_0];
    let p11 = src_pixels[y_1 * stride + x_1];

    let mut out = [0.0_f32; 3];
    for c in 0..3 {
        let a = p00[c] + (p10[c] - p00[c]) * tx;
        let b = p01[c] + (p11[c] - p01[c]) * tx;
        out[c] = a + (b - a) * ty;
    }
    out
}

/// Resamples an equirectangular RGBA32F buffer to `(dst_w, dst_h)` using bilinear filtering
/// with horizontal wrap and vertical clamping.
pub fn resample_equirect(
    src_w: u32,
    src_h: u32,
    src_pixels: &[[f32; 4]],
    dst_w: u32,
    dst_h: u32,
) -> Vec<[f32; 4]> {
    let w = dst_w.max(1);
    let h = dst_h.max(1);
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let fy = ((y as f32 + 0.5) / h as f32) * src_h as f32 - 0.5;
        let y0 = fy.floor() as i32;
        let ty = fy - y0 as f32;
        let y_0 = y0.clamp(0, src_h as i32 - 1) as usize;
        let y_1 = (y0 + 1).clamp(0, src_h as i32 - 1) as usize;

        for x in 0..w {
            let fx = ((x as f32 + 0.5) / w as f32) * src_w as f32 - 0.5;
            let x0 = fx.floor() as i32;
            let tx = fx - x0 as f32;
            let x_0 = x0.rem_euclid(src_w as i32) as usize;
            let x_1 = (x0 + 1).rem_euclid(src_w as i32) as usize;

            let stride = src_w as usize;
            let p00 = src_pixels[y_0 * stride + x_0];
            let p10 = src_pixels[y_0 * stride + x_1];
            let p01 = src_pixels[y_1 * stride + x_0];
            let p11 = src_pixels[y_1 * stride + x_1];

            let mut px = [0.0_f32; 4];
            for c in 0..4 {
                let a = p00[c] + (p10[c] - p00[c]) * tx;
                let b = p01[c] + (p11[c] - p01[c]) * tx;
                px[c] = a + (b - a) * ty;
            }
            out.push(px);
        }
    }
    out
}

#[inline]
fn sh_basis_9(d: Vec3) -> [f32; 9] {
    [
        0.282_094_8,
        0.488_602_5 * d.y,
        0.488_602_5 * d.z,
        0.488_602_5 * d.x,
        1.092_548_4 * d.x * d.y,
        1.092_548_4 * d.y * d.z,
        0.315_391_57 * (3.0 * d.z * d.z - 1.0),
        1.092_548_4 * d.x * d.z,
        0.546_274_2 * (d.x * d.x - d.y * d.y),
    ]
}

/// Computes an Order-2 (9-coefficient) Spherical Harmonics diffuse irradiance map (`E(n) / PI`)
/// from an equirectangular HDRI, conserving energy (`uniform 1.0 sky -> 1.0 irradiance`).
pub fn compute_sh_irradiance(
    src_w: u32,
    src_h: u32,
    src_pixels: &[[f32; 4]],
    out_w: u32,
    out_h: u32,
) -> Vec<[f32; 4]> {
    let sw = src_w.max(1);
    let sh = src_h.max(1);
    let d_u = TAU / sw as f32;
    let d_v = PI / sh as f32;

    let mut sin_phi_src = Vec::with_capacity(sw as usize);
    let mut cos_phi_src = Vec::with_capacity(sw as usize);
    for x in 0..sw {
        let phi = ((x as f32 + 0.5) / sw as f32 - 0.5) * TAU;
        sin_phi_src.push(phi.sin());
        cos_phi_src.push(phi.cos());
    }

    let mut coeffs = [[0.0_f32; 3]; 9];
    for y in 0..sh {
        let theta = ((y as f32 + 0.5) / sh as f32) * PI;
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        let d_omega = d_u * d_v * sin_t;
        let row_base = (y * sw) as usize;
        for x in 0..sw as usize {
            let dir = Vec3::new(sin_t * sin_phi_src[x], cos_t, sin_t * cos_phi_src[x]);
            let basis = sh_basis_9(dir);
            let px = src_pixels[row_base + x];
            let r = px[0].max(0.0);
            let g = px[1].max(0.0);
            let b = px[2].max(0.0);
            for k in 0..9 {
                let w = basis[k] * d_omega;
                coeffs[k][0] += r * w;
                coeffs[k][1] += g * w;
                coeffs[k][2] += b * w;
            }
        }
    }

    // Cosine-lobe convolution weights divided by PI: A0 = 1.0, A1 = 2/3, A2 = 1/4.
    const A: [f32; 9] = [
        1.0,
        2.0 / 3.0,
        2.0 / 3.0,
        2.0 / 3.0,
        0.25,
        0.25,
        0.25,
        0.25,
        0.25,
    ];

    let ow = out_w.max(2);
    let oh = out_h.max(1);
    let mut sin_phi_out = Vec::with_capacity(ow as usize);
    let mut cos_phi_out = Vec::with_capacity(ow as usize);
    for x in 0..ow {
        let phi = ((x as f32 + 0.5) / ow as f32 - 0.5) * TAU;
        sin_phi_out.push(phi.sin());
        cos_phi_out.push(phi.cos());
    }

    let mut out = Vec::with_capacity((ow * oh) as usize);
    for y in 0..oh {
        let theta = ((y as f32 + 0.5) / oh as f32) * PI;
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        for x in 0..ow as usize {
            let dir = Vec3::new(sin_t * sin_phi_out[x], cos_t, sin_t * cos_phi_out[x]);
            let basis = sh_basis_9(dir);
            let mut rgb = [0.0_f32; 3];
            for k in 0..9 {
                let w = A[k] * basis[k];
                rgb[0] += coeffs[k][0] * w;
                rgb[1] += coeffs[k][1] * w;
                rgb[2] += coeffs[k][2] * w;
            }
            out.push([rgb[0].max(0.0), rgb[1].max(0.0), rgb[2].max(0.0), 1.0]);
        }
    }
    out
}

#[inline]
fn radical_inverse_vdc(mut bits: u32) -> f32 {
    bits = bits.rotate_right(16);
    bits = ((bits & 0x5555_5555) << 1) | ((bits & 0xAAAA_AAAA) >> 1);
    bits = ((bits & 0x3333_3333) << 2) | ((bits & 0xCCCC_CCCC) >> 2);
    bits = ((bits & 0x0F0F_0F0F) << 4) | ((bits & 0xF0F0_F0F0) >> 4);
    bits = ((bits & 0x00FF_00FF) << 8) | ((bits & 0xFF00_FF00) >> 8);
    (bits as f32) * 2.328_306_4e-10
}

/// Builds a Karis GGX prefiltered specular mip chain + SH diffuse irradiance map from an equirectangular HDRI.
pub fn build_prefiltered_ibl(
    src_w: u32,
    src_h: u32,
    src_pixels: &[[f32; 4]],
    max_w: u32,
    max_h: u32,
) -> PrefilteredIbl {
    let (base_w, base_h, base_pixels) = if src_w > max_w || src_h > max_h {
        let tw = src_w.min(max_w).max(2);
        let th = src_h.min(max_h).max(1);
        (tw, th, resample_equirect(src_w, src_h, src_pixels, tw, th))
    } else {
        (src_w.max(2), src_h.max(1), src_pixels.to_vec())
    };

    let min_dim = base_w.min(base_h).max(1);
    let mip_count = (1 + min_dim.ilog2()).min(5);
    let mut spec_mips = Vec::with_capacity(mip_count as usize);
    spec_mips.push(IblMipLevel {
        width: base_w,
        height: base_h,
        pixels: base_pixels.clone(),
    });

    const SAMPLE_COUNT: u32 = 32;
    let mut sin_phi_buf = Vec::new();
    let mut cos_phi_buf = Vec::new();
    for m in 1..mip_count {
        let mw = (base_w >> m).max(1);
        let mh = (base_h >> m).max(1);
        let roughness = (m as f32 / (mip_count - 1).max(1) as f32).clamp(0.04, 1.0);
        let mut mip_pixels = Vec::with_capacity((mw * mh) as usize);

        sin_phi_buf.clear();
        cos_phi_buf.clear();
        for x in 0..mw {
            let phi = ((x as f32 + 0.5) / mw as f32 - 0.5) * TAU;
            sin_phi_buf.push(phi.sin());
            cos_phi_buf.push(phi.cos());
        }

        // Precompute GGX tangent-space sample directions per mip level (32x instead of 32 * mw * mh).
        let a = roughness * roughness;
        let a2_minus_1 = a * a - 1.0;
        let mut h_tan_samples = [Vec3::ZERO; SAMPLE_COUNT as usize];
        for s in 0..SAMPLE_COUNT {
            let xi_x = s as f32 / SAMPLE_COUNT as f32;
            let xi_y = radical_inverse_vdc(s);
            let phi = TAU * xi_x;
            let cos_theta = ((1.0 - xi_y) / (1.0 + a2_minus_1 * xi_y).max(1e-6)).sqrt();
            let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
            h_tan_samples[s as usize] =
                Vec3::new(phi.cos() * sin_theta, phi.sin() * sin_theta, cos_theta);
        }

        for y in 0..mh {
            let theta = ((y as f32 + 0.5) / mh as f32) * PI;
            let sin_t = theta.sin();
            let cos_t = theta.cos();
            for x in 0..mw as usize {
                let n = Vec3::new(sin_t * sin_phi_buf[x], cos_t, sin_t * cos_phi_buf[x]);
                let up = if n.z.abs() < 0.999 { Vec3::Z } else { Vec3::X };
                let tangent = up.cross(n).normalize();
                let bitangent = n.cross(tangent);

                let mut prefiltered = [0.0_f32; 3];
                let mut total_w = 0.0_f32;
                for h_tan in h_tan_samples {
                    let h = (tangent * h_tan.x + bitangent * h_tan.y + n * h_tan.z).normalize();
                    let l = 2.0 * n.dot(h) * h - n;
                    let ndotl = n.dot(l);
                    if ndotl > 0.0 {
                        let sample = sample_equirect_bilinear(base_w, base_h, &base_pixels, l);
                        prefiltered[0] += sample[0] * ndotl;
                        prefiltered[1] += sample[1] * ndotl;
                        prefiltered[2] += sample[2] * ndotl;
                        total_w += ndotl;
                    }
                }
                if total_w > 1e-5 {
                    let inv_w = 1.0 / total_w;
                    mip_pixels.push([
                        prefiltered[0] * inv_w,
                        prefiltered[1] * inv_w,
                        prefiltered[2] * inv_w,
                        1.0,
                    ]);
                } else {
                    let fb = sample_equirect_bilinear(base_w, base_h, &base_pixels, n);
                    mip_pixels.push([fb[0], fb[1], fb[2], 1.0]);
                }
            }
        }
        spec_mips.push(IblMipLevel {
            width: mw,
            height: mh,
            pixels: mip_pixels,
        });
    }

    let (irrad_w, irrad_h) = if max_w <= 128 { (32, 16) } else { (64, 32) };
    let irrad_pixels = compute_sh_irradiance(base_w, base_h, &base_pixels, irrad_w, irrad_h);

    PrefilteredIbl {
        spec_mips,
        irrad_width: irrad_w,
        irrad_height: irrad_h,
        irrad_pixels,
    }
}

/// Converts IEEE-754 `f32` to IEEE-754 binary16 (`u16`) without external crates.
pub fn f32_to_f16(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;

    if exp == 255 {
        if mant == 0 {
            return sign | 0x7c00;
        }
        return sign | 0x7e00 | ((mant >> 13) as u16).max(1);
    }

    let new_exp = exp - 127 + 15;
    if new_exp >= 31 {
        return sign | 0x7c00;
    }
    if new_exp <= 0 {
        if new_exp < -10 {
            return sign;
        }
        let m = mant | 0x0080_0000;
        let shift = (14 - new_exp) as u32;
        return sign | ((m >> shift) as u16);
    }
    sign | ((new_exp as u16) << 10) | ((mant >> 13) as u16)
}

/// Packs `[f32; 4]` HDR pixels as tightly packed `Rgba16Float` bytes (8 bytes/pixel).
pub fn pack_hdr_rgba16f(pixels: &[[f32; 4]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len() * 8);
    for p in pixels {
        for ch in p {
            out.extend_from_slice(&f32_to_f16(*ch).to_le_bytes());
        }
    }
    out
}

/// Packs `[f32; 4]` HDR pixels into `Rgba8Unorm` bytes (tone-compressed by `1 / (1 + lum)`
/// for Tier 2 fallback HDRIs so bright highlights retain hue without clipping to white).
pub fn pack_hdr_rgba8_tier2(pixels: &[[f32; 4]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for p in pixels {
        // Compress HDR range `[0, 4]` linearly into `[0, 1]` with `scale = 0.25`
        // (shader multiplies Tier 2 IBL sample by 4.0 when `tier_level == 2`).
        let r = ((p[0] * 0.25).clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = ((p[1] * 0.25).clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = ((p[2] * 0.25).clamp(0.0, 1.0) * 255.0).round() as u8;
        let a = (p[3].clamp(0.0, 1.0) * 255.0).round() as u8;
        out.extend_from_slice(&[r, g, b, a]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sh_irradiance_conserves_energy_for_uniform_sky() {
        let w = 64_u32;
        let h = 32_u32;
        let uniform = vec![[1.0_f32, 0.75, 0.5, 1.0]; (w * h) as usize];
        let irrad = compute_sh_irradiance(w, h, &uniform, 32, 16);
        assert_eq!(irrad.len(), 32 * 16);
        for px in &irrad {
            assert!((px[0] - 1.0).abs() < 0.02, "expected R~1.0, got {}", px[0]);
            assert!((px[1] - 0.75).abs() < 0.02, "expected G~0.75, got {}", px[1]);
            assert!((px[2] - 0.5).abs() < 0.02, "expected B~0.5, got {}", px[2]);
        }
    }

    #[test]
    fn prefilter_mip_chain_smooths_sharp_lobe() {
        let w = 128_u32;
        let h = 64_u32;
        let pixels = generate_procedural_hdri(1, w, h);
        let ibl = build_prefiltered_ibl(w, h, &pixels, 128, 64);
        assert_eq!(ibl.spec_mips.len(), 5);
        assert_eq!(ibl.spec_mips[0].width, 128);
        assert_eq!(ibl.spec_mips[4].width, 8);
        assert_eq!(ibl.spec_mips[4].height, 4);

        let peak_mip0 = ibl.spec_mips[0]
            .pixels
            .iter()
            .map(|p| p[0].max(p[1]).max(p[2]))
            .fold(0.0_f32, f32::max);
        let peak_mip4 = ibl.spec_mips[4]
            .pixels
            .iter()
            .map(|p| p[0].max(p[1]).max(p[2]))
            .fold(0.0_f32, f32::max);
        assert!(
            peak_mip4 < peak_mip0 * 0.75,
            "rough mip 4 ({peak_mip4:.3}) should smooth sharp window lobe from mip 0 ({peak_mip0:.3})"
        );
    }
}
