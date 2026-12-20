//! Startup-generated 2D Penner Pre-Integrated Skin Scattering LUT (`128 x 64`, `Rgba8Unorm`).

use std::f32::consts::PI;
use std::sync::OnceLock;

use crate::color::linear_to_srgb;

pub const SSS_LUT_WIDTH: u32 = 128;
pub const SSS_LUT_HEIGHT: u32 = 64;

// Precomputed 1 / sqrt(2 * PI * v) for each of the 6 Penner Gaussian terms.
const GAUSS_WEIGHTS: [(f32, f32, [f32; 3]); 6] = [
    (0.0064, 4.986_775_4, [0.233, 0.455, 0.649]),
    (0.0484, 1.813_368_1, [0.100, 0.336, 0.344]),
    (0.1870, 0.922_339_4, [0.118, 0.198, 0.000]),
    (0.5670, 0.529_803_8, [0.113, 0.007, 0.007]),
    (1.9900, 0.282_765_4, [0.358, 0.004, 0.000]),
    (7.4100, 0.146_599_2, [0.078, 0.000, 0.000]),
];

/// Skin diffusion 6-Gaussian sum approximation (d'Eon / Penner).
#[inline]
fn skin_diffusion_profile(r: f32) -> [f32; 3] {
    let r2_half = -0.5 * r * r;
    let mut rgb = [0.0_f32; 3];
    for (v, norm, w) in GAUSS_WEIGHTS {
        let g = norm * (r2_half / v).exp();
        rgb[0] += w[0] * g;
        rgb[1] += w[1] * g;
        rgb[2] += w[2] * g;
    }
    rgb
}

/// Returns a process-cached `128 x 64` RGBA8 Penner Pre-Integrated Skin LUT.
pub fn cached_penner_sss_lut() -> &'static [u8] {
    static LUT: OnceLock<Vec<u8>> = OnceLock::new();
    LUT.get_or_init(generate_penner_sss_lut).as_slice()
}

/// Generates the `128 x 64` RGBA8 Penner Pre-Integrated Skin LUT (sRGB-encoded bytes).
/// - U axis (`x`): `ndotl * 0.5 + 0.5` mapped from `theta in [0, PI]`.
/// - V axis (`y`): curvature `1 / radius` mapped from `[0.02, 1.8]`.
pub fn generate_penner_sss_lut() -> Vec<u8> {
    const STEPS: i32 = 48;
    const SAMPLE_COUNT: usize = (STEPS * 2 + 1) as usize;
    let mut bytes = Vec::with_capacity((SSS_LUT_WIDTH * SSS_LUT_HEIGHT * 4) as usize);

    // Precompute angle offsets and their cos/sin independent of (x, y).
    let mut d_thetas = [0.0_f32; SAMPLE_COUNT];
    let mut cos_d = [0.0_f32; SAMPLE_COUNT];
    let mut sin_d = [0.0_f32; SAMPLE_COUNT];
    let mut half_sin_d = [0.0_f32; SAMPLE_COUNT];
    for (idx, i) in (-STEPS..=STEPS).enumerate() {
        let dt = (i as f32 / STEPS as f32) * (PI * 0.5);
        d_thetas[idx] = dt;
        cos_d[idx] = dt.cos();
        sin_d[idx] = dt.sin();
        half_sin_d[idx] = (dt * 0.5).sin().abs();
    }

    // Precompute per-x theta trigonometry once instead of 64x.
    let mut cos_theta_x = [0.0_f32; SSS_LUT_WIDTH as usize];
    let mut sin_theta_x = [0.0_f32; SSS_LUT_WIDTH as usize];
    for x in 0..SSS_LUT_WIDTH as usize {
        let u = (x as f32 + 0.5) / SSS_LUT_WIDTH as f32;
        let ndotl = (u * 2.0 - 1.0).clamp(-1.0, 1.0);
        cos_theta_x[x] = ndotl;
        sin_theta_x[x] = (1.0 - ndotl * ndotl).max(0.0).sqrt();
    }

    let mut row_diffs = [[0.0_f32; 3]; SAMPLE_COUNT];

    for y in 0..SSS_LUT_HEIGHT {
        let v = (y as f32 + 0.5) / SSS_LUT_HEIGHT as f32;
        let inv_r = 0.02 + v * 1.78;
        let radius = 1.0 / inv_r;

        // Hoist skin_diffusion_profile(r_mm) out of the x loop (depends only on y & sample index).
        let mut inv_den = [0.0_f32; 3];
        for s in 0..SAMPLE_COUNT {
            let r_mm = 2.0 * radius * half_sin_d[s] * 2.5;
            let diff = skin_diffusion_profile(r_mm);
            row_diffs[s] = diff;
            inv_den[0] += diff[0];
            inv_den[1] += diff[1];
            inv_den[2] += diff[2];
        }
        inv_den[0] = 1.0 / inv_den[0].max(1e-5);
        inv_den[1] = 1.0 / inv_den[1].max(1e-5);
        inv_den[2] = 1.0 / inv_den[2].max(1e-5);

        for x in 0..SSS_LUT_WIDTH as usize {
            let ct = cos_theta_x[x];
            let st = sin_theta_x[x];
            let mut num = [0.0_f32; 3];

            for s in 0..SAMPLE_COUNT {
                // cos(theta + d_theta) = cos(theta)*cos(d_theta) - sin(theta)*sin(d_theta)
                let sample_ndotl = (ct * cos_d[s] - st * sin_d[s]).max(0.0);
                let diff = row_diffs[s];
                num[0] += sample_ndotl * diff[0];
                num[1] += sample_ndotl * diff[1];
                num[2] += sample_ndotl * diff[2];
            }

            let out_rgb = [
                (num[0] * inv_den[0]).clamp(0.0, 1.0),
                (num[1] * inv_den[1]).clamp(0.0, 1.0),
                (num[2] * inv_den[2]).clamp(0.0, 1.0),
            ];
            bytes.push((linear_to_srgb(out_rgb[0]) * 255.0).round() as u8);
            bytes.push((linear_to_srgb(out_rgb[1]) * 255.0).round() as u8);
            bytes.push((linear_to_srgb(out_rgb[2]) * 255.0).round() as u8);
            bytes.push(255);
        }
    }

    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sss_lut_shows_warm_red_bleed_near_terminator() {
        let lut = generate_penner_sss_lut();
        assert_eq!(lut.len(), (SSS_LUT_WIDTH * SSS_LUT_HEIGHT * 4) as usize);
        // Sample high-curvature row near terminator (ndotl slightly negative: u ~ 0.45)
        let x = ((0.45 * SSS_LUT_WIDTH as f32) as u32).min(SSS_LUT_WIDTH - 1);
        let y = SSS_LUT_HEIGHT - 4;
        let idx = ((y * SSS_LUT_WIDTH + x) * 4) as usize;
        let r = lut[idx];
        let g = lut[idx + 1];
        let b = lut[idx + 2];
        assert!(r > g && r > b, "expected warm red bleed at terminator, got ({r}, {g}, {b})");
    }
}
