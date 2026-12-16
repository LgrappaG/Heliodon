//! Startup-generated 2D Penner Pre-Integrated Skin Scattering LUT (`128 x 64`, `Rgba8Unorm`).

use std::f32::consts::PI;

use crate::color::linear_to_srgb;

pub const SSS_LUT_WIDTH: u32 = 128;
pub const SSS_LUT_HEIGHT: u32 = 64;

/// Skin diffusion 6-Gaussian sum approximation (d'Eon / Penner).
fn skin_diffusion_profile(r: f32) -> [f32; 3] {
    const WEIGHTS: [(f32, [f32; 3]); 6] = [
        (0.0064, [0.233, 0.455, 0.649]),
        (0.0484, [0.100, 0.336, 0.344]),
        (0.1870, [0.118, 0.198, 0.000]),
        (0.5670, [0.113, 0.007, 0.007]),
        (1.9900, [0.358, 0.004, 0.000]),
        (7.4100, [0.078, 0.000, 0.000]),
    ];
    let mut rgb = [0.0_f32; 3];
    for (v, w) in WEIGHTS {
        let g = (1.0 / (2.0 * PI * v).sqrt()) * (-r * r / (2.0 * v)).exp();
        rgb[0] += w[0] * g;
        rgb[1] += w[1] * g;
        rgb[2] += w[2] * g;
    }
    rgb
}

/// Generates the `128 x 64` RGBA8 Penner Pre-Integrated Skin LUT (sRGB-encoded bytes).
/// - U axis (`x`): `ndotl * 0.5 + 0.5` mapped from `theta in [0, PI]`.
/// - V axis (`y`): curvature `1 / radius` mapped from `[0.02, 1.8]`.
pub fn generate_penner_sss_lut() -> Vec<u8> {
    let mut bytes = Vec::with_capacity((SSS_LUT_WIDTH * SSS_LUT_HEIGHT * 4) as usize);
    let steps = 48_i32;

    for y in 0..SSS_LUT_HEIGHT {
        let v = (y as f32 + 0.5) / SSS_LUT_HEIGHT as f32;
        let inv_r = 0.02 + v * 1.78;
        let radius = 1.0 / inv_r;

        for x in 0..SSS_LUT_WIDTH {
            let u = (x as f32 + 0.5) / SSS_LUT_WIDTH as f32;
            let ndotl = (u * 2.0 - 1.0).clamp(-1.0, 1.0);
            let theta = ndotl.acos();

            let mut num = [0.0_f32; 3];
            let mut den = [0.0_f32; 3];

            for i in -steps..=steps {
                let d_theta = (i as f32 / steps as f32) * (PI * 0.5);
                let sample_ndotl = (theta + d_theta).cos().max(0.0);
                let arc = (2.0 * radius * (d_theta * 0.5).sin()).abs();
                let r_mm = arc * 2.5;
                let diff = skin_diffusion_profile(r_mm);

                for c in 0..3 {
                    num[c] += sample_ndotl * diff[c];
                    den[c] += diff[c];
                }
            }

            let out_rgb = [
                (num[0] / den[0].max(1e-5)).clamp(0.0, 1.0),
                (num[1] / den[1].max(1e-5)).clamp(0.0, 1.0),
                (num[2] / den[2].max(1e-5)).clamp(0.0, 1.0),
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
