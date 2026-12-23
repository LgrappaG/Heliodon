//! OKLab 3-swatch canvas sampler (`fc_sample_canvas_rgba` backend).

use serde::{Deserialize, Serialize};

use crate::color::{
    linear_rgb_to_srgb_u8, linear_srgb_to_oklab, oklab_to_linear_srgb, srgb_to_linear,
};
use crate::gizmo_controller::{camera_basis, dir_to_spherical};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanvasSampleResult {
    pub key_rgba: [u8; 4],
    pub mid_rgba: [u8; 4],
    pub shadow_rgba: [u8; 4],
    pub estimated_kelvin: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefLightAnalysis {
    pub key_color_srgb: [u8; 3],
    pub key_kelvin: u32,
    pub key_intensity: f32,
    pub fill_color_srgb: [u8; 3],
    pub fill_kelvin: u32,
    pub fill_intensity: f32,
    pub ambient_color_srgb: [u8; 3],
    pub ambient_intensity: f32,
    pub notan_threshold_bias: f32,
    pub confidence: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KeyAngleEstimate {
    pub azimuth_deg: f32,
    pub elevation_deg: f32,
    pub cam_space_dir: [f32; 3],
    pub world_dir: [f32; 3],
    pub used_fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SampleError {
    InvalidDimensions,
    BufferLengthMismatch,
    NoOpaquePixels,
}

impl core::fmt::Display for SampleError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidDimensions => write!(f, "canvas sample width and height must be > 0"),
            Self::BufferLengthMismatch => write!(f, "canvas sample buffer length != width * height * 4"),
            Self::NoOpaquePixels => write!(f, "canvas sample contains no opaque pixels"),
        }
    }
}

impl std::error::Error for SampleError {}

/// Extracts 3 perceptual OKLab lightness-stratified swatches (`key`, `mid`, `shadow`) and
/// estimates correlated color temperature in Kelvin (`1800..=12000`) from an RGBA8 canvas thumbnail.
pub fn sample_canvas_rgba8(
    rgba8: &[u8],
    width: u32,
    height: u32,
) -> Result<CanvasSampleResult, SampleError> {
    if width == 0 || height == 0 {
        return Err(SampleError::InvalidDimensions);
    }
    let expected_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or(SampleError::InvalidDimensions)?;
    if rgba8.len() != expected_len {
        return Err(SampleError::BufferLengthMismatch);
    }

    let pixel_count = (width as usize) * (height as usize);
    let mut oklab_all: Vec<[f32; 3]> = Vec::with_capacity(pixel_count);
    let mut oklab_filtered: Vec<[f32; 3]> = Vec::with_capacity(pixel_count);
    for px in rgba8.chunks_exact(4) {
        if px[3] < 16 {
            continue;
        }
        let lin = [
            srgb_to_linear(px[0] as f32 / 255.0),
            srgb_to_linear(px[1] as f32 / 255.0),
            srgb_to_linear(px[2] as f32 / 255.0),
        ];
        let lab = linear_srgb_to_oklab(lin);
        oklab_all.push(lab);
        let chroma = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
        // Exclude white/neutral paper background and near-black neutral lineart noise.
        let is_white_paper = lab[0] > 0.90 && chroma < 0.045;
        let is_black_lineart = lab[0] < 0.14 && chroma < 0.045;
        if !is_white_paper && !is_black_lineart {
            oklab_filtered.push(lab);
        }
    }

    if oklab_all.is_empty() {
        return Err(SampleError::NoOpaquePixels);
    }

    let mut oklab_pixels = if oklab_filtered.len() >= 4 {
        oklab_filtered
    } else {
        oklab_all
    };

    oklab_pixels.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let n = oklab_pixels.len();
    let t1 = n / 3;
    let t2 = (2 * n) / 3;

    let avg_lab = |slice: &[[f32; 3]]| -> [f32; 3] {
        if slice.is_empty() {
            return oklab_pixels[n / 2];
        }
        let mut sum = [0.0_f32; 3];
        for p in slice {
            sum[0] += p[0];
            sum[1] += p[1];
            sum[2] += p[2];
        }
        let inv = 1.0 / slice.len() as f32;
        [sum[0] * inv, sum[1] * inv, sum[2] * inv]
    };

    let shadow_lab = avg_lab(&oklab_pixels[..t1.max(1)]);
    let mid_lab = avg_lab(&oklab_pixels[t1..t2.max(t1 + 1).min(n)]);
    let key_lab = avg_lab(&oklab_pixels[t2.min(n - 1)..]);

    let to_rgba = |lab: [f32; 3]| -> [u8; 4] {
        let lin = oklab_to_linear_srgb(lab);
        let srgb = linear_rgb_to_srgb_u8(lin);
        [srgb[0], srgb[1], srgb[2], 255]
    };

    let key_rgba = to_rgba(key_lab);
    let mid_rgba = to_rgba(mid_lab);
    let shadow_rgba = to_rgba(shadow_lab);

    // Estimate Kelvin from key swatch linear R vs B balance.
    let key_lin = oklab_to_linear_srgb(key_lab);
    let estimated_kelvin = kelvin_from_linear_rgb(key_lin);

    Ok(CanvasSampleResult {
        key_rgba,
        mid_rgba,
        shadow_rgba,
        estimated_kelvin,
    })
}

fn kelvin_from_linear_rgb(lin: [f32; 3]) -> u32 {
    let r = lin[0].max(1e-4);
    let b = lin[2].max(1e-4);
    let warmth = ((r - b) / (r + b)).clamp(-1.0, 1.0);
    (5600.0 - warmth * 3400.0).round().clamp(1800.0, 12000.0) as u32
}

/// Extracts Key/Fill/Ambient lighting colors, Kelvin, intensities, and signed Notan `threshold_bias`
/// from an sRGB RGBA8 reference photo using OKLab clustering (white-paper & lineart resilient).
///
/// Sign convention matches `resolve_post.wgsl` (`l_star = clamp(oklab_l + bias, 0, 1)`):
/// bright high-key images yield a negative bias (`< 0`), dark low-key images yield a positive bias (`> 0`).
pub fn analyze_ref_photo_lighting_and_value(
    rgba8: &[u8],
    width: u32,
    height: u32,
) -> Result<RefLightAnalysis, SampleError> {
    if width == 0 || height == 0 {
        return Err(SampleError::InvalidDimensions);
    }
    let expected_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or(SampleError::InvalidDimensions)?;
    if rgba8.len() != expected_len {
        return Err(SampleError::BufferLengthMismatch);
    }

    let pixel_count = (width as usize) * (height as usize);
    let mut oklab_all: Vec<[f32; 3]> = Vec::with_capacity(pixel_count);
    let mut oklab_filtered: Vec<[f32; 3]> = Vec::with_capacity(pixel_count);
    for px in rgba8.chunks_exact(4) {
        if px[3] < 16 {
            continue;
        }
        let lin = [
            srgb_to_linear(px[0] as f32 / 255.0),
            srgb_to_linear(px[1] as f32 / 255.0),
            srgb_to_linear(px[2] as f32 / 255.0),
        ];
        let lab = linear_srgb_to_oklab(lin);
        oklab_all.push(lab);
        let chroma = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
        let is_white_paper = lab[0] > 0.90 && chroma < 0.045;
        let is_black_lineart = lab[0] < 0.14 && chroma < 0.045;
        if !is_white_paper && !is_black_lineart {
            oklab_filtered.push(lab);
        }
    }

    if oklab_all.is_empty() {
        return Err(SampleError::NoOpaquePixels);
    }

    let filtered_count = oklab_filtered.len();
    let all_count = oklab_all.len();
    let mut oklab_pixels = if filtered_count >= 4 {
        oklab_filtered
    } else {
        oklab_all
    };

    oklab_pixels.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let n = oklab_pixels.len();
    let p10 = oklab_pixels[(n * 10) / 100][0];
    let median_l = oklab_pixels[n / 2][0];
    let p90 = oklab_pixels[((n * 90) / 100).min(n - 1)][0];
    let spread = (p90 - p10).max(0.0);

    if filtered_count < 4 || spread < 0.03 {
        return Ok(RefLightAnalysis {
            key_color_srgb: [230, 230, 230],
            key_kelvin: 5500,
            key_intensity: 2.2,
            fill_color_srgb: [128, 128, 128],
            fill_kelvin: 5500,
            fill_intensity: 0.45,
            ambient_color_srgb: [64, 64, 64],
            ambient_intensity: 0.35,
            notan_threshold_bias: 0.0,
            confidence: (spread * 4.0).clamp(0.0, 0.15),
        });
    }

    let avg_lab = |slice: &[[f32; 3]]| -> [f32; 3] {
        if slice.is_empty() {
            return oklab_pixels[n / 2];
        }
        let mut sum = [0.0_f32; 3];
        for p in slice {
            sum[0] += p[0];
            sum[1] += p[1];
            sum[2] += p[2];
        }
        let inv = 1.0 / slice.len() as f32;
        [sum[0] * inv, sum[1] * inv, sum[2] * inv]
    };

    let q1 = (n / 4).max(1);
    let f0 = (n / 6).min(n - 1);
    let f1 = (n / 2).max(f0 + 1).min(n);
    let q3 = ((3 * n) / 4).min(n - 1);

    let ambient_lab = avg_lab(&oklab_pixels[..q1]);
    let fill_lab = avg_lab(&oklab_pixels[f0..f1]);
    let key_lab = avg_lab(&oklab_pixels[q3..]);

    let key_lin = oklab_to_linear_srgb(key_lab);
    let fill_lin = oklab_to_linear_srgb(fill_lab);
    let ambient_lin = oklab_to_linear_srgb(ambient_lab);

    let key_color_srgb = linear_rgb_to_srgb_u8(key_lin);
    let fill_color_srgb = linear_rgb_to_srgb_u8(fill_lin);
    let ambient_color_srgb = linear_rgb_to_srgb_u8(ambient_lin);

    let key_kelvin = kelvin_from_linear_rgb(key_lin);
    let fill_kelvin = kelvin_from_linear_rgb(fill_lin);
    let contrast_ratio = (key_lab[0] - ambient_lab[0]).clamp(0.05, 0.95);
    let key_intensity = (1.6 + contrast_ratio * 2.2).clamp(0.8, 5.0);
    let fill_intensity = (0.15 + fill_lab[0] * 0.95).clamp(0.05, 2.0);
    let ambient_intensity = (0.12 + ambient_lab[0] * 0.70).clamp(0.05, 1.5);

    let notan_threshold_bias = (0.52 - median_l).clamp(-0.35, 0.35);
    let coverage = (filtered_count as f32 / all_count.max(1) as f32).clamp(0.0, 1.0);
    let confidence = ((spread / 0.45).clamp(0.0, 1.0) * (0.4 + 0.6 * coverage)).clamp(0.2, 1.0);

    Ok(RefLightAnalysis {
        key_color_srgb,
        key_kelvin,
        key_intensity,
        fill_color_srgb,
        fill_kelvin,
        fill_intensity,
        ambient_color_srgb,
        ambient_intensity,
        notan_threshold_bias,
        confidence,
    })
}

/// Estimates 3D Heliodon spherical Key Light `(azimuth_deg, elevation_deg)` from normalized `[0, 1]`
/// Highlight and Shadow pins on the reference image via distance-based hemisphere projection.
///
/// Uses camera basis `(right, up, cam_dir)` where `+cam_dir` faces the camera (Front) and
/// `-cam_dir` sits behind the subject (Rim), avoiding the planar `nz = 0` degeneracy.
pub fn estimate_key_direction_from_pins(
    highlight_uv: [f32; 2],
    shadow_uv: [f32; 2],
    cam_yaw_deg: f32,
    cam_pitch_deg: f32,
    flip_h: bool,
    is_rim: bool,
) -> KeyAngleEstimate {
    let valid_inputs = highlight_uv.iter().all(|v| v.is_finite())
        && shadow_uv.iter().all(|v| v.is_finite())
        && cam_yaw_deg.is_finite()
        && cam_pitch_deg.is_finite();

    let raw_dx = highlight_uv[0] - shadow_uv[0];
    let dx = if flip_h { -raw_dx } else { raw_dx };
    let dy = -(highlight_uv[1] - shadow_uv[1]);
    let len = dx.hypot(dy);

    let (nx, ny, nz, used_fallback) = if !valid_inputs || len < 1e-4 {
        let fx = 0.45_f32;
        let fy = 0.45_f32;
        let fz_abs = (1.0 - fx * fx - fy * fy).sqrt();
        (fx, fy, if is_rim { -fz_abs } else { fz_abs }, true)
    } else {
        let r = (len * 2.2).clamp(0.05, 0.92);
        let nx = (dx / len) * r;
        let ny = (dy / len) * r;
        let nz_abs = (1.0 - r * r).max(0.0).sqrt();
        (nx, ny, if is_rim { -nz_abs } else { nz_abs }, false)
    };

    let safe_yaw = if cam_yaw_deg.is_finite() { cam_yaw_deg } else { 0.0 };
    let safe_pitch = if cam_pitch_deg.is_finite() {
        cam_pitch_deg.clamp(-89.0, 89.0)
    } else {
        0.0
    };
    let (right, up, cam_dir) = camera_basis(safe_yaw, safe_pitch);
    let world_dir = (right * nx + up * ny + cam_dir * nz).normalize_or_zero();
    let (azimuth_deg, elevation_deg) = dir_to_spherical(world_dir, 0.0);

    KeyAngleEstimate {
        azimuth_deg,
        elevation_deg,
        cam_space_dir: [nx, ny, nz],
        world_dir: world_dir.to_array(),
        used_fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampler_separates_shadow_mid_key_and_warm_kelvin() {
        let mut buf = Vec::new();
        // 1/3 dark cool shadow, 1/3 neutral mid, 1/3 warm bright key
        for _ in 0..16 {
            buf.extend_from_slice(&[30, 34, 48, 255]);
        }
        for _ in 0..16 {
            buf.extend_from_slice(&[128, 126, 124, 255]);
        }
        for _ in 0..16 {
            buf.extend_from_slice(&[245, 210, 165, 255]);
        }

        let res = sample_canvas_rgba8(&buf, 8, 6).unwrap();
        assert!(res.shadow_rgba[0] < res.mid_rgba[0]);
        assert!(res.mid_rgba[0] < res.key_rgba[0]);
        assert!(res.estimated_kelvin < 5500, "warm key should estimate <5500K, got {}", res.estimated_kelvin);
    }

    #[test]
    fn test_canvas_sampler_white_bg_resilience() {
        let total = 64 * 64;
        let white_count = (total * 75) / 100;
        let warm_count = (total * 15) / 100;
        let cool_count = total - white_count - warm_count;

        let mut buf = Vec::with_capacity(total * 4);
        for _ in 0..white_count {
            buf.extend_from_slice(&[255, 255, 255, 255]);
        }
        for _ in 0..warm_count {
            buf.extend_from_slice(&[245, 165, 85, 255]);
        }
        for _ in 0..cool_count {
            buf.extend_from_slice(&[70, 120, 210, 255]);
        }

        let res = sample_canvas_rgba8(&buf, 64, 64).unwrap();
        assert!(
            res.key_rgba[0] > res.key_rgba[2] + 40,
            "Key swatch must capture warm orange rather than #FFFFFF paper: {:?}",
            res.key_rgba
        );
        assert!(
            res.shadow_rgba[2] > res.shadow_rgba[0] + 40,
            "Shadow/fill swatch must capture cool blue: {:?}",
            res.shadow_rgba
        );
        assert!(
            res.estimated_kelvin < 5000,
            "Warm key over white paper should estimate < 5000K, got {}",
            res.estimated_kelvin
        );
    }
}
