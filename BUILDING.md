# Building & Architecture

Developer reference for Heliodon's shared Rust renderer, platform bridges, shaders, and build targets.

## Architecture Overview

All three clients share the same Rust rendering core and uniform contracts:

- **`crates/formcore` (`wgpu` 31.x / WGSL):** Three-stage event-driven GPU pipeline (0% GPU usage when idle):
  1. `shaders/shadow.wgsl` — Depth shadow map pass.
  2. `shaders/forward_pbr.wgsl` — Forward HDR PBR + Skin SSS LUT lighting with an `R8Unorm` shadow terminator MRT attachment.
  3. `shaders/resolve_post.wgsl` — OKLab / Rec.709 grayscale, Notan 2T/3T/5T thresholding, and single-pass 13-tap Vogel-disk squint blur.
- **`crates/formcore-io`:** Native asset importers (`.glb`/`.gltf`, `.obj`, `.fbx` via `ufbx`, `.hdr`), unit-sphere normalization, MikkTSpace tangent generation, 64-joint rig mapping, and embedded built-in busts (`assets/builtin/model1.glb`–`model5.glb`).
- **`crates/formcore-ffi`:** C99 FFI DLL (`contracts/formcore.h`) with `catch_unwind` FFI guards and double-buffered state mailbox for Krita.
- **`crates/formcore-jni`:** Android NDK JNI bridge binding `SurfaceView` (`ANativeWindow`) synchronously to `wgpu::Surface` and `FormCore`.
- **`crates/formcore-wasm`:** WASM/WebGPU bindings (`wasm32-unknown-unknown`) for browser/WebGPU builds.
- **`contracts/`:** Canonical C ABI (`formcore.h`), 16-byte aligned uniform layouts (`gpu_uniforms.wgsl`, `gpu_uniforms.rs`), and JSON schemas (`state_schema.json`, `preset_schema.json`).
- **`apps/desktop`:** Windows PC Studio (Tauri v2 + React 19 + TypeScript).
- **`plugins/krita-heliodon`:** Embedded Krita Docker (`320px` min width), Python `ctypes` + `qt_compat.py` (PyQt5 on Krita 5 / PyQt6 on Krita 6).
- **`apps/android`:** Kotlin Jetpack Compose + `SurfaceView` (`minSdk = 26`, `arm64-v8a` / `x86_64`).

## Prerequisites

- **Core / Desktop:** Rust (`rustc` + `cargo`), MSVC C++ Build Tools (Windows), Node.js 20+ with `pnpm`, and optionally `naga-cli` for offline WGSL checks.
- **Krita Plugin:** Python 3.10+, `ruff`, `pytest`, and `PyQt5` or `PyQt6`.
- **Android:** JDK 17+, Android SDK & NDK, `cargo-ndk`, and Rust Android targets (`aarch64-linux-android`, `x86_64-linux-android`).

Run the Windows environment check script first:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\doctor.ps1
```

## Verification & Build Commands

### Core Renderer & Contracts

```powershell
# Unit tests, WGSL shader validation, and golden-image render tests
cargo test -p formcore

# Uniform struct 16-byte alignment test
rustc --test contracts\gpu_uniforms.rs
.\gpu_uniforms.exe

# Offline WGSL shader check
naga crates\formcore\shaders\shadow.wgsl
naga crates\formcore\shaders\forward_pbr.wgsl
naga crates\formcore\shaders\resolve_post.wgsl

# WASM compile check
cargo check -p formcore --target wasm32-unknown-unknown --no-default-features --features wasm
```

### Windows PC Studio (`apps/desktop`)

```powershell
pnpm --dir apps/desktop install
pnpm --dir apps/desktop exec tsc --noEmit
pnpm --dir apps/desktop test -- --run
pnpm --dir apps/desktop tauri build --no-bundle
```

The standalone release executable is written to `apps/desktop/src-tauri/target/release/heliodon-desktop.exe`.

### Krita Plugin (`plugins/krita-heliodon`)

```powershell
# Build C ABI DLL
cargo build --release -p formcore-ffi

# Lint & headless UI / FFI smoke tests
ruff check plugins/krita-heliodon
$env:QT_QPA_PLATFORM = 'offscreen'
python -m pytest plugins/krita-heliodon/tests -v

# Install locally into %APPDATA%\krita\pykrita\ (close Krita first)
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install_krita_win.ps1
```

### Android (`apps/android`)

Compile `libformcore_jni.so` into `apps/android/app/src/main/jniLibs/` before running Gradle:

```powershell
cargo ndk -t arm64-v8a -t x86_64 -o apps/android/app/src/main/jniLibs build --release --manifest-path crates/formcore-jni/Cargo.toml
cd apps/android
.\gradlew.bat testDebugUnitTest
.\gradlew.bat assembleDebug
```
