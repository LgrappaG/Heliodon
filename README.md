# Heliodon

Heliodon is a 3D lighting, form, and value reference instrument for 2D illustrators, running on Windows PC, inside Krita as a narrow dockable panel, and on Android.

![Heliodon Windows PC Studio](media/pc-studio.jpg)

A standard 3D viewport fights painters because dark `#000000` UI chrome skews perceived value, scene tools bury key light controls behind camera gizmos, and continuous render loops burn GPU cycles while you draw. Heliodon keeps the viewport calibrated to `#1D1F24` Dark Studio or 50% neutral gray (`#808080`), isolates a shared three-stage `wgpu`/WGSL renderer (`formcore`) that drops to 0% GPU usage when idle, and exposes lighting, optical lens, and tonal breakdowns in one pass.

<p align="center">
  <img src="media/krita-docker.jpg" alt="Heliodon Krita Docker at narrow width alongside canvas" width="60%" />
  <img src="media/pc-compact.jpg" alt="Heliodon PC Compact Always-on-Top Overlay" width="32%" />
</p>

## What It Does

All three targets run the same Rust `formcore` rendering pipeline: depth shadow pass, forward HDR + `R8Unorm` terminator mask, and a post-resolve pass for OKLab / Rec.709 grayscale, Notan 2-tone / 3-tone / 5-tone thresholding, and single-pass 13-tap Vogel-disk squint blur.

- **Lighting rig & presets:** 1 to 4 lights (`Key`, `Fill`, `Area`, `Rim`) with Kelvin temperature (`#FFEDDE` / RGB), solo/mute switches, and 5 studio defaults (`Rembrandt`, `Loop`, `Split`, `Butterfly`, `Rim Drama`).
- **Subjects & import:** 5 embedded sculpted busts (`Model 01`–`Model 05`), 6 procedural geometry primitives, plus drag-and-drop import/deletion for custom `.glb`, `.gltf`, `.obj`, `.fbx`, and `.hdr` files normalized into `%APPDATA%\Heliodon\assets\user\` (Windows).
- **Materials & camera:** `Matte Clay`, `Skin SSS`, `Metallic`, `Fresnel`, and custom albedo/roughness/metallic controls alongside `24mm`–`135mm` perspective or orthographic framing.
- **PC Compact mode:** Collapses Windows PC Studio into a pin-on-top translucent reference overlay (`Opacity 100%`) with quick value and framing toggles.
- **Krita bridge:** Docks down to `320px` width inside Krita 5 (PyQt5) and Krita 6 (PyQt6), samples `64×64` patches from your active painting document into a 3-swatch color temperature strip (`Apply` / `Undo`), pastes references or stamps a paint layer directly onto the canvas, and stays synced with PC Studio presets via `%APPDATA%\Heliodon\`.

## Download & Install

Grab the archive for your platform from the [v0.1.0 Release](https://github.com/LgrappaG/Heliodon/releases/tag/v0.1.0).

### Windows PC Studio (`Heliodon-v0.1.0-windows-x64-portable.zip`)

1. Download `Heliodon-v0.1.0-windows-x64-portable.zip` and extract it to any folder.
2. Run `heliodon-desktop.exe`.

Requires Windows 10/11 x64 and Microsoft Edge WebView2 (pre-installed on Windows 11). Built-in models are embedded in the binary; presets and imported assets are stored in `%APPDATA%\Heliodon\`.

### Krita Docker — Windows x64 (`Heliodon-v0.1.0-krita-win64.zip`)

Supports Krita 5 (`PyQt5`) and Krita 6 (`PyQt6`) on Windows x64. Close Krita before installing so `formcore.dll` is not file-locked.

**PowerShell installer (recommended):**

1. Download and extract `Heliodon-v0.1.0-krita-win64.zip`.
2. Right-click inside the extracted folder or run PowerShell:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File install_krita.ps1
   ```
3. Launch Krita, open `Settings -> Configure Krita -> Python Plugin Manager`, enable **Heliodon**, and restart Krita.
4. Open `Settings -> Dockers -> Heliodon`.

**Manual install:**

Copy both the `krita_heliodon\` folder (containing `*.py`, `fonts\`, and `formcore.dll`) and `heliodon.desktop` into `%APPDATA%\krita\pykrita\`, then enable **Heliodon** in Krita's Python Plugin Manager and restart.

### Android (`Heliodon-v0.1.0-android.apk`)

Requires Android 8.0+ (API 26+, `arm64-v8a` or `x86_64`). `v0.1.0` is debug-signed for direct sideloading.

1. Download `Heliodon-v0.1.0-android.apk` on your phone or tablet.
2. Open the `.apk`, allow installation from unknown apps for your browser or file manager if prompted, and complete setup.

Or install over USB with ADB:

```powershell
adb install Heliodon-v0.1.0-android.apk
```

## Building from Source

Prerequisites: Rust (`rustc` + `cargo`), Node.js 20+ with `pnpm`, Python 3.10+ (for Krita tests/lint), and Android SDK/NDK with `cargo-ndk` if rebuilding native Android `.so` binaries.

**Core renderer tests & checks:**

```powershell
cargo test -p formcore
```

**Windows PC Studio (Tauri v2 + React):**

```powershell
pnpm --dir apps/desktop install
pnpm --dir apps/desktop test -- --run
pnpm --dir apps/desktop tauri build --no-bundle
```

**Krita C ABI DLL & local plugin install (Windows):**

```powershell
cargo build --release -p formcore-ffi
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install_krita_win.ps1
```

**Android APK:**

Build `libformcore_jni.so` into `apps/android/app/src/main/jniLibs/` first, then package with Gradle:

```powershell
cargo ndk -t arm64-v8a -t x86_64 -o apps/android/app/src/main/jniLibs build --release --manifest-path crates/formcore-jni/Cargo.toml
cd apps/android
.\gradlew.bat assembleDebug
```

## License

GNU General Public License v3.0 (`GPL-3.0-only`). See [LICENSE](LICENSE).
