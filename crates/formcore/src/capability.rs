//! Dynamic swapchain selection and Tier 1 / Tier 2 GPU capability probing.

use wgpu::{Adapter, TextureFormat, TextureFormatFeatureFlags};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum CapabilityTier {
    /// High-precision HDR offscreen (`Rgba16Float`), `2048` (PC) / `1024` (Android) shadow.
    Tier1High = 1,
    /// Budget fallback (`Rgba8Unorm`), `512` shadow.
    Tier2Budget = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceTargetProfile {
    DesktopOrKrita,
    Android,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceSelection {
    pub format: TextureFormat,
    pub output_needs_srgb_encode: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TierConfig {
    pub tier: CapabilityTier,
    pub hdr_format: TextureFormat,
    pub shadow_map_size: u32,
    pub ibl_resolution: (u32, u32),
}

/// Queries `surface.get_capabilities(&adapter)` equivalents without ever hardcoding `Bgra8`.
/// Prefers sRGB swapchains (`output_needs_srgb_encode = false`); otherwise chooses the first
/// non-sRGB `Unorm` format and signals Stage 3 to apply sRGB encoding (`output_needs_srgb_encode = true`).
pub fn select_surface_format(formats: &[TextureFormat]) -> Option<SurfaceSelection> {
    if let Some(&srgb_fmt) = formats.iter().find(|f| f.has_srgb_suffix()) {
        return Some(SurfaceSelection {
            format: srgb_fmt,
            output_needs_srgb_encode: false,
        });
    }

    let fallback_fmt = formats
        .iter()
        .copied()
        .find(|f| {
            matches!(
                f,
                TextureFormat::Bgra8Unorm
                    | TextureFormat::Rgba8Unorm
                    | TextureFormat::Rgb10a2Unorm
            )
        })
        .or_else(|| formats.first().copied())?;

    Some(SurfaceSelection {
        format: fallback_fmt,
        output_needs_srgb_encode: !fallback_fmt.has_srgb_suffix(),
    })
}

/// Pure capability tier selector driven by `Rgba16Float` render+filter support and texture limits.
pub fn select_capability_tier(
    supports_rgba16f_render_and_filter: bool,
    max_texture_dim: u32,
    profile: SurfaceTargetProfile,
) -> TierConfig {
    let desired_shadow = match profile {
        SurfaceTargetProfile::DesktopOrKrita => 2048,
        SurfaceTargetProfile::Android => 1024,
    };

    if supports_rgba16f_render_and_filter && max_texture_dim >= desired_shadow {
        TierConfig {
            tier: CapabilityTier::Tier1High,
            hdr_format: TextureFormat::Rgba16Float,
            shadow_map_size: desired_shadow,
            ibl_resolution: (256, 128),
        }
    } else {
        TierConfig {
            tier: CapabilityTier::Tier2Budget,
            hdr_format: TextureFormat::Rgba8Unorm,
            shadow_map_size: max_texture_dim.min(512),
            ibl_resolution: (128, 64),
        }
    }
}

/// Probes a live `wgpu::Adapter` to determine the runtime capability tier.
pub fn probe_adapter_tier(
    adapter: &Adapter,
    profile: SurfaceTargetProfile,
    force_tier2: bool,
) -> TierConfig {
    if force_tier2 {
        return select_capability_tier(false, 2048, profile);
    }

    let features = adapter.get_texture_format_features(TextureFormat::Rgba16Float);
    let supports_hdr = features.allowed_usages.contains(
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
    ) && features.flags.contains(TextureFormatFeatureFlags::FILTERABLE);

    let max_dim = adapter.limits().max_texture_dimension_2d;
    select_capability_tier(supports_hdr, max_dim, profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_selection_never_hardcodes_bgra8_and_sets_srgb_flag() {
        let android_srgb = [TextureFormat::Rgba8UnormSrgb, TextureFormat::Rgba8Unorm];
        let sel = select_surface_format(&android_srgb).unwrap();
        assert_eq!(sel.format, TextureFormat::Rgba8UnormSrgb);
        assert!(!sel.output_needs_srgb_encode);

        let unorm_only = [TextureFormat::Rgba8Unorm, TextureFormat::Bgra8Unorm];
        let sel2 = select_surface_format(&unorm_only).unwrap();
        assert_eq!(sel2.format, TextureFormat::Rgba8Unorm);
        assert!(sel2.output_needs_srgb_encode);

        assert!(select_surface_format(&[]).is_none());
    }

    #[test]
    fn capability_tier_matrix_matches_adr() {
        let pc_t1 = select_capability_tier(true, 8192, SurfaceTargetProfile::DesktopOrKrita);
        assert_eq!(pc_t1.tier, CapabilityTier::Tier1High);
        assert_eq!(pc_t1.hdr_format, TextureFormat::Rgba16Float);
        assert_eq!(pc_t1.shadow_map_size, 2048);
        assert_eq!(pc_t1.ibl_resolution, (256, 128));

        let android_t1 = select_capability_tier(true, 4096, SurfaceTargetProfile::Android);
        assert_eq!(android_t1.tier, CapabilityTier::Tier1High);
        assert_eq!(android_t1.shadow_map_size, 1024);

        let budget_t2 = select_capability_tier(false, 2048, SurfaceTargetProfile::Android);
        assert_eq!(budget_t2.tier, CapabilityTier::Tier2Budget);
        assert_eq!(budget_t2.hdr_format, TextureFormat::Rgba8Unorm);
        assert_eq!(budget_t2.shadow_map_size, 512);
        assert_eq!(budget_t2.ibl_resolution, (128, 64));

        let tiny_limit_t2 = select_capability_tier(true, 1024, SurfaceTargetProfile::DesktopOrKrita);
        assert_eq!(tiny_limit_t2.tier, CapabilityTier::Tier2Budget);
    }
}
