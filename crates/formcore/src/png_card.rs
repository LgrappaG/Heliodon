//! Portable PNG Preset Card (`iTXt` `heliodon_state_v2`) & 3-Slot Contact Sheet camera resolution.

use crate::pipeline::{encode_rgba8_png, RenderError};
use crate::state::{resolve_asset_id_with_fallback, CameraSlot, HeliodonState};

pub const HELIODON_PNG_ITXT_KEYWORD: &str = "heliodon_state_v2";
pub const MAX_PNG_ITXT_PAYLOAD_BYTES: usize = 256 * 1024;
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Standard IEEE 802.3 CRC32 (reflected polynomial `0xEDB88320`).
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Encodes tightly packed RGBA8 pixels into PNG bytes and embeds `heliodon_state_v2` `iTXt`.
pub fn encode_rgba8_png_with_state(
    width: u32,
    height: u32,
    rgba8: &[u8],
    state: &HeliodonState,
) -> Result<Vec<u8>, RenderError> {
    let base = encode_rgba8_png(width, height, rgba8)?;
    inject_png_itxt_state(&base, state)
}

/// Injects an uncompressed UTF-8 `iTXt` (`heliodon_state_v2`) chunk immediately before `IEND`.
pub fn inject_png_itxt_state(
    png_bytes: &[u8],
    state: &HeliodonState,
) -> Result<Vec<u8>, RenderError> {
    state
        .validate()
        .map_err(|e| RenderError::PngEncode(e.to_string()))?;
    if png_bytes.len() < 8 || &png_bytes[..8] != PNG_SIGNATURE {
        return Err(RenderError::PngEncode("invalid PNG signature".into()));
    }
    let json_bytes =
        serde_json::to_vec(state).map_err(|e| RenderError::PngEncode(e.to_string()))?;
    if json_bytes.len() > MAX_PNG_ITXT_PAYLOAD_BYTES {
        return Err(RenderError::PngEncode(format!(
            "heliodon_state_v2 payload {} exceeds {} byte limit",
            json_bytes.len(),
            MAX_PNG_ITXT_PAYLOAD_BYTES
        )));
    }

    let mut pos = 8_usize;
    let mut iend_offset: Option<(usize, usize)> = None;
    while pos < png_bytes.len() {
        let header_end = pos
            .checked_add(8)
            .ok_or_else(|| RenderError::PngEncode("PNG chunk offset overflow".into()))?;
        if header_end > png_bytes.len() {
            return Err(RenderError::PngEncode("truncated PNG chunk header".into()));
        }
        let len = u32::from_be_bytes([
            png_bytes[pos],
            png_bytes[pos + 1],
            png_bytes[pos + 2],
            png_bytes[pos + 3],
        ]) as usize;
        let chunk_type = &png_bytes[pos + 4..pos + 8];
        let total_end = header_end
            .checked_add(len)
            .and_then(|v| v.checked_add(4))
            .ok_or_else(|| RenderError::PngEncode("PNG chunk length overflow".into()))?;
        if total_end > png_bytes.len() {
            return Err(RenderError::PngEncode("truncated PNG chunk body".into()));
        }
        if chunk_type == b"IEND" {
            iend_offset = Some((pos, total_end));
            break;
        }
        pos = total_end;
    }

    let (iend_start, iend_end) =
        iend_offset.ok_or_else(|| RenderError::PngEncode("missing IEND chunk".into()))?;

    let mut chunk_data =
        Vec::with_capacity(HELIODON_PNG_ITXT_KEYWORD.len() + 5 + json_bytes.len());
    chunk_data.extend_from_slice(HELIODON_PNG_ITXT_KEYWORD.as_bytes());
    chunk_data.push(0); // keyword NUL
    chunk_data.push(0); // compression flag: uncompressed
    chunk_data.push(0); // compression method
    chunk_data.push(0); // empty language tag NUL
    chunk_data.push(0); // empty translated keyword NUL
    chunk_data.extend_from_slice(&json_bytes);

    let chunk_len = u32::try_from(chunk_data.len())
        .map_err(|_| RenderError::PngEncode("iTXt chunk too large".into()))?;

    let mut crc_input = Vec::with_capacity(4 + chunk_data.len());
    crc_input.extend_from_slice(b"iTXt");
    crc_input.extend_from_slice(&chunk_data);
    let crc = crc32_ieee(&crc_input);

    let mut out = Vec::with_capacity(png_bytes.len() + 12 + chunk_data.len());
    out.extend_from_slice(&png_bytes[..iend_start]);
    out.extend_from_slice(&chunk_len.to_be_bytes());
    out.extend_from_slice(b"iTXt");
    out.extend_from_slice(&chunk_data);
    out.extend_from_slice(&crc.to_be_bytes());
    out.extend_from_slice(&png_bytes[iend_start..iend_end]);
    Ok(out)
}

/// Parses `heliodon_state_v2` `iTXt` metadata from a PNG byte buffer using procedural fallback.
pub fn parse_png_heliodon_state(png_bytes: &[u8]) -> Option<HeliodonState> {
    parse_png_heliodon_state_with_fallback(png_bytes, &[])
}

/// Parses `heliodon_state_v2` `iTXt` metadata from PNG bytes and resolves `asset_id` against `available_user_assets`.
/// Returns `None` on foreign, truncated, bad-CRC, oversized (`>256 KB`), or invalid PNGs.
pub fn parse_png_heliodon_state_with_fallback(
    png_bytes: &[u8],
    available_user_assets: &[String],
) -> Option<HeliodonState> {
    if png_bytes.len() < 8 || &png_bytes[..8] != PNG_SIGNATURE {
        return None;
    }

    let mut pos = 8_usize;
    while pos < png_bytes.len() {
        let header_end = pos.checked_add(8)?;
        if header_end > png_bytes.len() {
            return None;
        }
        let len = u32::from_be_bytes([
            png_bytes[pos],
            png_bytes[pos + 1],
            png_bytes[pos + 2],
            png_bytes[pos + 3],
        ]) as usize;
        let chunk_type = &png_bytes[pos + 4..pos + 8];
        let data_start = header_end;
        let data_end = data_start.checked_add(len)?;
        let crc_end = data_end.checked_add(4)?;
        if crc_end > png_bytes.len() {
            return None;
        }

        if chunk_type == b"iTXt" {
            let expected_crc = u32::from_be_bytes([
                png_bytes[data_end],
                png_bytes[data_end + 1],
                png_bytes[data_end + 2],
                png_bytes[data_end + 3],
            ]);
            let actual_crc = crc32_ieee(&png_bytes[pos + 4..data_end]);
            if actual_crc != expected_crc {
                return None;
            }
            let data = &png_bytes[data_start..data_end];
            if let Some(kw_nul) = data.iter().position(|&b| b == 0) {
                if &data[..kw_nul] == HELIODON_PNG_ITXT_KEYWORD.as_bytes() {
                    // Need at least: compression_flag (1), compression_method (1), lang NUL, trans NUL.
                    if kw_nul + 5 > data.len() {
                        return None;
                    }
                    let comp_flag = data[kw_nul + 1];
                    let comp_method = data[kw_nul + 2];
                    if comp_flag != 0 || comp_method != 0 {
                        return None;
                    }
                    let after_comp = &data[kw_nul + 3..];
                    let lang_nul = after_comp.iter().position(|&b| b == 0)?;
                    let after_lang = &after_comp[lang_nul + 1..];
                    let trans_nul = after_lang.iter().position(|&b| b == 0)?;
                    let text_bytes = &after_lang[trans_nul + 1..];
                    if text_bytes.len() > MAX_PNG_ITXT_PAYLOAD_BYTES {
                        return None;
                    }
                    let json_str = std::str::from_utf8(text_bytes).ok()?;
                    let mut state = HeliodonState::from_json_str(json_str).ok()?;
                    state.asset.asset_id = resolve_asset_id_with_fallback(
                        &state.asset.asset_id,
                        available_user_assets,
                    );
                    return Some(state);
                }
            }
        }

        if chunk_type == b"IEND" {
            break;
        }
        pos = crc_end;
    }

    None
}

/// Resolves the 3 cameras for a 3-Slot Contact Sheet, falling back to canonical
/// `Front / 3/4 / Side` views for any unsaved camera slot.
pub fn resolve_contact_sheet_cameras(state: &HeliodonState) -> [CameraSlot; 3] {
    const CANONICAL: [(f32, f32); 3] = [
        (0.0, 4.0),  // Front
        (38.0, 6.0), // 3/4
        (86.0, 4.0), // Side
    ];
    let cam = &state.camera;
    std::array::from_fn(|i| {
        if let Some(ref saved) = cam.slots[i] {
            saved.clone()
        } else {
            CameraSlot {
                yaw_deg: CANONICAL[i].0,
                pitch_deg: CANONICAL[i].1,
                distance: cam.distance,
                target: cam.target,
                projection: cam.projection,
                focal_length_mm: cam.focal_length_mm,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_standard_check_vector() {
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    }
}
