//! Validates all WGSL shaders against `contracts/gpu_uniforms.wgsl` and Naga 31.

use naga::front::wgsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};

const CONTRACT_UNIFORMS: &str = include_str!("../../../contracts/gpu_uniforms.wgsl");

fn validate_shader(name: &str, src: &str) {
    assert!(
        src.starts_with(CONTRACT_UNIFORMS),
        "{name} must start verbatim with contracts/gpu_uniforms.wgsl"
    );

    let module = wgsl::parse_str(src)
        .unwrap_or_else(|err| panic!("{name} failed WGSL parse:\n{}", err.emit_to_string(src)));
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    validator
        .validate(&module)
        .unwrap_or_else(|err| panic!("{name} failed Naga validation:\n{err:?}"));
}

#[test]
fn all_stage_shaders_share_contract_and_pass_naga_31() {
    validate_shader("shadow.wgsl", include_str!("../shaders/shadow.wgsl"));
    validate_shader("forward_pbr.wgsl", include_str!("../shaders/forward_pbr.wgsl"));
    validate_shader("resolve_post.wgsl", include_str!("../shaders/resolve_post.wgsl"));
    validate_shader("gizmo_lights.wgsl", include_str!("../shaders/gizmo_lights.wgsl"));
}
