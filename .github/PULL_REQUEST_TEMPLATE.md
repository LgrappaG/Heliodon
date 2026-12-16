## Summary

<!-- Briefly describe what this PR changes and why. -->

## Platforms Affected

- [ ] Core Renderer (`crates/formcore*`)
- [ ] Windows PC Studio (`apps/desktop`)
- [ ] Krita Docker (`plugins/krita-heliodon`)
- [ ] Android (`apps/android`)
- [ ] Docs / Community

## Verification

- [ ] `cargo test -p formcore`
- [ ] `pnpm --dir apps/desktop exec tsc --noEmit && pnpm --dir apps/desktop test -- --run`
- [ ] `ruff check plugins/krita-heliodon` and `pytest plugins/krita-heliodon/tests`
- [ ] Tested manually on target platform

## License

- [ ] I confirm my contribution is compatible with `GPL-3.0-only` ([LICENSE](LICENSE)).
