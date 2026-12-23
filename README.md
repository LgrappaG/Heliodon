# Heliodon

Heliodon is a calibrated 3D lighting, form, and value reference tool for 2D illustrators, available on Windows PC, inside Krita as a dockable panel, and on Android.

![Heliodon Windows PC Studio](media/pc-studio.gif)

Unlike general 3D model viewers, Heliodon keeps the workspace calibrated to dark studio neutral or 50% middle gray (`#808080`) with zero pure `#000000` crush, so light falloff, shadow shapes, and tonal values read accurately while you paint.

## What You Can Do

<img align="right" width="235" src="media/pc-compact.jpg" alt="Heliodon PC Compact Always-on-Top Overlay" />

- **Direct lighting & presets:** Drag lights straight in the viewport or switch between 5 classic portrait setups (`Rembrandt`, `Loop`, `Split`, `Butterfly`, `Rim Drama`), plus Warm Key ↔ Cool Bounce coupling, 512px Gobo light projection (Blinds, Foliage, Window, or custom PNG), and PCSS-lite contact-hardening shadows.
- **4-light studio rig:** Shape Key, Fill, Area, and Rim lights independently using Kelvin color temperature or custom RGB with solo and mute toggles.
- **Value, guides & shadow checks:** Toggle grayscale (perceptual OKLab or Rec.709), 2/3/5-tone Notan blocks, Squint blur, Form vs. Cast Shadow isolation, shadow terminator line, 3D Loomis cranial guides, 1P/2P perspective grids, and a 50% gray calibration backdrop.
- **Reference Photo Studio (PC):** Load reference photos in Underlay, Overlay, or side-by-side Diptych view with Notan/Squint/Flip-H parity, automatic lighting/value analysis, and highlight/shadow pin key-light matching.
- **Heads, forms & custom imports:** Study 5 built-in sculpted heads, an articulated 64-joint 3D hand rig with thumb IK, and 6 basic geometry primitives, or drop in your own `.glb`, `.gltf`, `.obj`, `.fbx`, and `.hdr` files (and delete imported ones right from the list).
- **Materials, cards & lenses:** Switch between `Matte Clay`, `Skin SSS`, `Metallic`, `Fresnel`, `Toon Cel`, custom `MatCap` PNG, or custom roughness/metallic shaders with `24mm`–`135mm` lenses or orthographic projection, and save/restore PNG Scene Cards or export 3-Slot Contact Sheets.
- **PC Compact mode:** Shrink the desktop window into a pin-on-top translucent overlay (`Opacity 100%`) beside your canvas.
- **Krita canvas bridge & Canvas Overlay:** Sample colors straight from your active Krita painting into the 3D rig's light temperature, paste the lighted bust as a reference image with adjustable opacity (`10%`–`100%`), stamp a paint layer, float the bust transparently right over Krita's canvas, or toggle the Value HUD from the Studio Menu (`⋯`).

<br clear="both" />

## Download & Install

Grab the files for your platform from the [v0.2.0 Release](https://github.com/LgrappaG/Heliodon/releases/tag/v0.2.0).

> **Windows 11 Smart App Control Note (`0xc0e90002` / `WinError 4551`):** Current Windows binaries (`heliodon-desktop.exe` and `formcore.dll`) are unsigned open-source builds. If Windows blocks loading them, first right-click the downloaded `.zip` (or extracted `.dll`/`.exe`) -> **Properties -> Unblock**. If **Windows 11 Smart App Control** is actively turned on, Microsoft's policy blocks unsigned binaries (`0xc0e90002` / `WinError 4551`) unless Smart App Control is turned off in *Windows Security -> App & browser control -> Smart App Control* (note that Windows 11 requires an OS reset to re-enable Smart App Control once disabled).

### Windows PC Studio (`Heliodon-v0.2.0-windows-x64-portable.zip`)

1. Download `Heliodon-v0.2.0-windows-x64-portable.zip` and extract it anywhere.
2. Run `heliodon-desktop.exe`.

Requires Windows 10/11 x64 and Microsoft Edge WebView2 (pre-installed on Windows 11). Built-in heads are bundled inside the executable; presets and imported models are saved under `%APPDATA%\Heliodon\`.

### Krita Plugin — Windows x64 (`Heliodon-v0.2.0-krita-win64.zip`)

![Heliodon Krita Docker](media/krita-docker.gif)

Supports **Krita 5** and **Krita 6** on Windows x64 (`320px` minimum docker width).

**Option 1 — Import directly inside Krita (recommended for first-time install):**

1. Download `Heliodon-v0.2.0-krita-win64.zip` (keep it zipped).
2. In Krita, open `Tools -> Scripts -> Import Python Plugin from File...` and select the `.zip`.
3. Confirm enabling **Heliodon**, then restart Krita.
4. Open `Settings -> Dockers -> Heliodon`.

**Option 2 — Update an existing install or install manually:**

Close Krita first so `formcore.dll` is not in use, extract the zip, and run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File install_krita.ps1
```

Or copy `krita_heliodon\` and `krita_heliodon.desktop` into `%APPDATA%\krita\pykrita\`, then enable **Heliodon** in `Settings -> Configure Krita -> Python Plugin Manager` and restart Krita.

### Android (`Heliodon-v0.2.0-android.apk`)

Requires Android 8.0+ (API 26+, `arm64-v8a` or `x86_64`). `v0.2.0` is debug-signed for sideloading (Android APK unchanged from `v0.1.0`–`v0.1.3`).

1. Download `Heliodon-v0.2.0-android.apk` on your phone or tablet.
2. Tap the `.apk`, allow installing from unknown apps for your browser or file manager if asked, and finish setup.

Or install from PC via ADB:

```powershell
adb install Heliodon-v0.2.0-android.apk
```

## Contributing & Community

Ideas, bug reports, portrait lighting presets, CC0/GPL-compatible 3D study heads, Linux/macOS packaging, and Krita 6 or Android device testing are welcome.

- Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.
- Read [BUILDING.md](BUILDING.md) for architecture notes, shader pipeline details, and local build commands.
- Share lighting setups, ask questions, or propose ideas in [Discussions](https://github.com/LgrappaG/Heliodon/discussions).
- Report bugs or request features in [Issues](https://github.com/LgrappaG/Heliodon/issues).
- View project contributors on [Contributors](https://github.com/LgrappaG/Heliodon/graphs/contributors).

## License

GNU General Public License v3.0 (`GPL-3.0-only`). See [LICENSE](LICENSE).
