# Contributing to Anvil3D

Thank you for helping build a fast, open-source, pure-Rust 3D creation suite!

## License

All contributions are licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**, matching [LICENSE](LICENSE).

## Third-Party Code & Attribution Rules

Before adding any dependency or porting code/algorithms from upstream projects:
1. Confirm license compatibility with `GPL-3.0-or-later` (`GPL-3.0-or-later`, `GPL-2.0-or-later`, `LGPL-2.1-or-later`, `MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `Zlib`, `ISC`, `MPL-2.0`, `CC0-1.0` for assets).
2. Preserve original copyright / `SPDX-FileCopyrightText` headers and notices.
3. Update [THIRD_PARTY.md](THIRD_PARTY.md) in the same commit.
4. Never copy trademarked names/logos or non-open-source assets (e.g., Blender branding, TextureCraft `docs/brand/`).

## Quality Checklist

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Every bug fix must include a regression test. Changes touching hot paths should report `--bench` results (startup ms, idle CPU, RAM RSS, FPS).
