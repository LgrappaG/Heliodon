//! OKLab 3-swatch canvas sampler (`fc_sample_canvas_rgba` backend).

use crate::color::{
    linear_rgb_to_srgb_u8, linear_srgb_to_oklab, oklab_to_linear_srgb, srgb_to_linear,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanvasSampleResult {
    pub key_rgba: [u8; 4],
    pub mid_rgba: [u8; 4],
    pub shadow_rgba: [u8; 4],
    pub estimated_kelvin: u32,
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
    let r = key_lin[0].max(1e-4);
    let b = key_lin[2].max(1e-4);
    let warmth = ((r - b) / (r + b)).clamp(-1.0, 1.0);
    let estimated_kelvin = (5600.0 - warmth * 3400.0).round().clamp(1800.0, 12000.0) as u32;

    Ok(CanvasSampleResult {
        key_rgba,
        mid_rgba,
        shadow_rgba,
        estimated_kelvin,
    })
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
