# Contributing to Heliodon

Thank you for helping improve Heliodon. Contributions from both 2D artists and developers are welcome.

## Ways to Contribute

- **Bug reports & device testing:** Report rendering glitches, UI clipping (`320px` Krita docker, Android foldables/tablets), or Krita 5/6 issues via [Issues](https://github.com/LgrappaG/Heliodon/issues).
- **Lighting presets & 3D study assets:** Propose classic portrait rigs, HDRI environments, or anatomy study heads (all bundled assets must be compatible with `GPL-3.0-only`, such as CC0).
- **Platform ports & code fixes:** Linux/macOS packaging for Tauri or Krita (`formcore-ffi` `.so`/`.dylib`), shader improvements, UI polish, and Android updates.

## Submitting Changes

1. Open an issue or start a thread in [Discussions](https://github.com/LgrappaG/Heliodon/discussions) before starting large architectural changes.
2. Follow the setup and test commands in [BUILDING.md](BUILDING.md).
3. Keep pull requests focused:
   - Run `cargo test -p formcore` if you changed Rust/WGSL code.
   - Run `pnpm --dir apps/desktop exec tsc --noEmit` and `pnpm --dir apps/desktop test -- --run` if you changed the PC UI.
   - Run `ruff check plugins/krita-heliodon` and `pytest plugins/krita-heliodon/tests` if you changed the Krita plugin.
4. Keep project design constraints intact: avoid pure `#000000` blacks in UI surfaces, keep numeric readouts tabular, and verify narrow-width behavior (`320px`) on Krita.

## Licensing

Heliodon is licensed under `GPL-3.0-only` ([LICENSE](LICENSE)). Any code or assets you submit must be compatible with GNU GPLv3 and will be distributed under the project's license.
