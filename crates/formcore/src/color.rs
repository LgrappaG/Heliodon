//! Color space conversions (sRGB <-> Linear), Kelvin blackbody radiator, and OKLab.

/// Converts a single sRGB channel `[0, 1]` to linear light `[0, 1]`.
pub fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Converts a single linear light channel `[0, 1]` to sRGB `[0, 1]`.
pub fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Converts a `#RRGGBB` hex string into linear RGB `[f32; 3]`.
pub fn hex_to_linear_rgb(hex: &str) -> Result<[f32; 3], String> {
    let bytes = hex.as_bytes();
    if bytes.len() != 7 || bytes[0] != b'#' {
        return Err(format!("invalid hex color '{hex}', expected #RRGGBB"));
    }
    let parse_byte = |pair: &str| -> Result<f32, String> {
        let v = u8::from_str_radix(pair, 16)
            .map_err(|_| format!("invalid hex digits in '{hex}'"))?;
        Ok(srgb_to_linear(v as f32 / 255.0))
    };
    Ok([
        parse_byte(&hex[1..3])?,
        parse_byte(&hex[3..5])?,
        parse_byte(&hex[5..7])?,
    ])
}

/// Converts linear RGB `[0, 1]` to quantized 8-bit sRGB `[u8; 3]`.
pub fn linear_rgb_to_srgb_u8(rgb: [f32; 3]) -> [u8; 3] {
    [
        (linear_to_srgb(rgb[0]) * 255.0).round().clamp(0.0, 255.0) as u8,
        (linear_to_srgb(rgb[1]) * 255.0).round().clamp(0.0, 255.0) as u8,
        (linear_to_srgb(rgb[2]) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Formats `[u8; 3]` sRGB as `#RRGGBB`.
pub fn srgb_u8_to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

/// Computes Rec.709 relative luminance from linear sRGB.
pub fn rec709_luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// Converts linear sRGB `[0, 1]` to Bjorn Ottosson OKLab `(L, a, b)`.
pub fn linear_srgb_to_oklab(rgb: [f32; 3]) -> [f32; 3] {
    let l = 0.412_221_46 * rgb[0] + 0.536_332_55 * rgb[1] + 0.051_445_995 * rgb[2];
    let m = 0.211_903_5 * rgb[0] + 0.680_699_5 * rgb[1] + 0.107_396_96 * rgb[2];
    let s = 0.088_302_46 * rgb[0] + 0.281_718_85 * rgb[1] + 0.629_978_7 * rgb[2];

    let l_ = l.max(0.0).cbrt();
    let m_ = m.max(0.0).cbrt();
    let s_ = s.max(0.0).cbrt();

    [
        0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_,
        1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_,
        0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
    ]
}

/// Returns perceptual OKLab lightness `L*` in `[0, 1]`.
pub fn linear_srgb_to_oklab_l(rgb: [f32; 3]) -> f32 {
    linear_srgb_to_oklab(rgb)[0]
}

/// Converts OKLab `(L, a, b)` back to linear sRGB (unclamped if out of gamut).
pub fn oklab_to_linear_srgb(lab: [f32; 3]) -> [f32; 3] {
    let l_ = lab[0] + 0.396_337_78 * lab[1] + 0.215_803_76 * lab[2];
    let m_ = lab[0] - 0.105_561_346 * lab[1] - 0.063_854_17 * lab[2];
    let s_ = lab[0] - 0.089_484_18 * lab[1] - 1.291_485_5 * lab[2];

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

/// Converts color temperature in Kelvin (`1800..=12000`) to normalized linear sRGB.
/// Uses Tanner Helland's blackbody approximation converted from sRGB to linear space,
/// normalized so the brightest channel equals `1.0`.
pub fn kelvin_to_linear_rgb(kelvin: u32) -> [f32; 3] {
    let temp = (kelvin.clamp(1800, 12000) as f32) / 100.0;

    let r_srgb = if temp <= 66.0 {
        1.0
    } else {
        let x = temp - 60.0;
        (329.698_73 * x.powf(-0.133_204_76) / 255.0).clamp(0.0, 1.0)
    };

    let g_srgb = if temp <= 66.0 {
        ((99.470_8 * temp.ln() - 161.119_57) / 255.0).clamp(0.0, 1.0)
    } else {
        let x = temp - 60.0;
        (288.122_16 * x.powf(-0.075_514_846) / 255.0).clamp(0.0, 1.0)
    };

    let b_srgb = if temp >= 66.0 {
        1.0
    } else if temp <= 19.0 {
        0.0
    } else {
        let x = temp - 10.0;
        ((138.517_73 * x.ln() - 305.044_8) / 255.0).clamp(0.0, 1.0)
    };

    let lin = [
        srgb_to_linear(r_srgb),
        srgb_to_linear(g_srgb),
        srgb_to_linear(b_srgb),
    ];
    let peak = lin[0].max(lin[1]).max(lin[2]).max(1e-5);
    [lin[0] / peak, lin[1] / peak, lin[2] / peak]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_round_trip_is_accurate() {
        for v in [0.0_f32, 0.02, 0.18, 0.5, 0.85, 1.0] {
            let back = linear_to_srgb(srgb_to_linear(v));
            assert!((back - v).abs() < 1e-5, "v={v} back={back}");
        }
        // #808080 mid-gray sRGB is ~0.21586 linear
        let gray = hex_to_linear_rgb("#808080").unwrap();
        assert!((gray[0] - 0.21586).abs() < 0.002);
        assert_eq!(srgb_u8_to_hex(linear_rgb_to_srgb_u8(gray)), "#808080");
    }

    #[test]
    fn kelvin_blackbody_curve_is_monotonic() {
        let warm = kelvin_to_linear_rgb(2700);
        let neutral = kelvin_to_linear_rgb(6500);
        let cool = kelvin_to_linear_rgb(10000);

        assert!(warm[0] > warm[1] && warm[1] > warm[2], "2700K should be warm: {warm:?}");
        assert!(
            (neutral[0] - neutral[2]).abs() < 0.12,
            "6500K should be near white: {neutral:?}"
        );
        assert!(cool[2] > cool[0], "10000K should be cool blue: {cool:?}");
    }

    #[test]
    fn oklab_round_trip_matches_input() {
        let samples = [
            [0.9, 0.2, 0.1],
            [0.21586, 0.21586, 0.21586],
            [0.05, 0.45, 0.8],
        ];
        for rgb in samples {
            let lab = linear_srgb_to_oklab(rgb);
            let back = oklab_to_linear_srgb(lab);
            for c in 0..3 {
                assert!((back[c] - rgb[c]).abs() < 1e-4, "rgb={rgb:?} back={back:?}");
            }
        }
        let gray_l = linear_srgb_to_oklab_l([0.21586, 0.21586, 0.21586]);
        assert!((gray_l - 0.6).abs() < 0.02, "50% sRGB gray OKLab L* ~ 0.60, got {gray_l}");
    }
}
