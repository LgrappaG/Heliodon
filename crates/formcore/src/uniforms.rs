//! Direct re-export of the locked `contracts/gpu_uniforms.rs` ABI.

#[allow(clippy::manual_is_multiple_of)]
#[path = "../../../contracts/gpu_uniforms.rs"]
mod contract_uniforms;

pub use contract_uniforms::*;
