# Third-Party Sources, Licenses & Reuse Audit

This project is licensed under **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)**.

Every upstream repository reviewed before coding is documented below, along with its verified license, copyright notice, compatibility with `GPL-3.0-or-later`, what we plan to reuse, and what we must **not** reuse.

> **Disclaimer:** This document records engineering license checks performed against primary repository files and SPDX headers. It is not formal legal advice. Before publishing major releases or adding new dependencies/files, verify every copied or ported file's individual SPDX header and copyright notice.

---

## Summary Compatibility Matrix

| Source | Repository / Ref | Verified License | GPL-3.0-or-later Compatible? | Planned Role |
|---|---|---|---|---|
| **Blender** | [`blender/blender`](https://github.com/blender/blender) (`blender-v4.2-release`) | `GPL-2.0-or-later` (most core files; per-file SPDX varies) | **Yes** (only `GPL-2.0-or-later` / permissive files; **not** `GPL-2.0-only` or incompatible `extern/` libs) | Port selected algorithms module by module; preserve SPDX headers |
| **Forma → Sculta** | [`wrong-nebula/sculta`](https://github.com/wrong-nebula/sculta) (`main`, v0.4.8-dev; `wrong-nebula/forma` redirects here) | `GPL-3.0-or-later` | **Yes** (exact license match) | Reuse `sculta-core` polyhedral modeling, BVH, repair, and CSG booleans |
| **TextureCraft** | [`storytold/texturecraft`](https://github.com/storytold/texturecraft) (`main`, v0.7.4) | `MIT OR Apache-2.0` (code & original assets); **brand excluded** | **Yes** (permissive; keep copyright, license & `NOTICE`) | Reuse tiled texel storage, layer/mask painting, compose & baking patterns/code |
| **ArmorPaint** | [`armory3d/armory`](https://github.com/armory3d/armory) (`/paint`; `armory3d/armorpaint` redirects here) | `Zlib` (`zlib/libpng License`) | **Yes** (permissive; preserve notice, mark altered code) | Feature/UX/shader reference; selectively port algorithms from C to Rust |
| **rust-blender-mcp** | [`EL4CTEO/rust-blender-mcp`](https://github.com/EL4CTEO/rust-blender-mcp) (`main`, v0.7.0) | `Apache-2.0` | **Yes** (one-way compatible with `GPL-3.0-or-later`) | Reuse typed MCP tool schemas, diff/transaction semantics & server protocol |

---

## Detailed Audits & Copyright Notices

### 1. Blender (4.2 LTS Source)

- **Upstream:** `https://github.com/blender/blender` (tag `blender-v4.2-release`)
- **Files Inspected:** `COPYING`, `doc/license/SPDX-license-identifiers.txt`, `doc/license/GPL-license.txt`, `doc/license/GPL3-license.txt`, `doc/license/` directory listing, sample header `source/blender/blenkernel/BKE_mesh.hh`.
- **Verified License:** `COPYING` references `doc/license/GPL-license.txt`. Individual Blender source files carry SPDX headers such as:
  ```text
  SPDX-FileCopyrightText: 2023 Blender Authors
  SPDX-License-Identifier: GPL-2.0-or-later
  ```
  `doc/license/SPDX-license-identifiers.txt` also lists `GPL-3.0-or-later`, `LGPL-2.1-or-later`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `BSL-1.0`, `MIT`, `MPL-2.0`, and `Zlib` for various components/libraries.
- **Local Installer Files Observed (Reference Only):**
  - `blender-4.2.23-windows-x64.msi` (`ProductName = Blender`, `ProductVersion = 4.2.23`, `341,106,688` bytes)
  - `blender-3.6.23-windows-x64.msi` (`322,850,816` bytes)
  - Existing local Blender 3.6 installation used purely as an optional visual/export reference
  - These `.msi` installers are compiled binaries, **not** source code. We must **not** extract, copy, disassemble, or redistribute any files/DLLs/assets from them in our GitHub repository. An installed Blender 4.2 may be used locally as a read-only behavioral/export test oracle.
- **What Can Be Reused:** Algorithms ported module by module from Blender `4.2` source files verified to carry `GPL-2.0-or-later`, `GPL-3.0-or-later`, or permissive SPDX headers (e.g., BMesh topological ops, modifier math, Catmull-Clark/subdiv conventions, dual quaternion skinning, UV unwrapping/packing, F-Curve Bezier/easing evaluation, NLA blending, IK solvers). Every ported module must retain the original `SPDX-FileCopyrightText` line(s) and record the exact upstream path and commit SHA.
- **What Cannot Be Reused:**
  - Any file licensed `GPL-2.0-only` or third-party code inside `extern/` / `lib/` with GPLv3-incompatible licenses.
  - The **Blender** name, logo, and trademarks (owned by the Blender Foundation). Our open-source repository must use its own original name and branding.
  - Bundled binary payloads or non-code assets without checking their individual licenses.

---

### 2. Forma → Sculta (`wrong-nebula/sculta`)

- **Upstream:** `https://github.com/wrong-nebula/sculta` (GitHub redirects `wrong-nebula/forma` → `wrong-nebula/sculta`; inspected `main`, workspace version `0.4.8-dev`)
- **Files Inspected:** `LICENSE` (GNU GPL v3, 675 lines), `Cargo.toml`, `crates/sculta-core/Cargo.toml`, `crates/sculta-core/src/` listing, `crates/sculta-core/src/lib.rs`, `README.md`.
- **Verified License:** `GPL-3.0-or-later` (declared in workspace `Cargo.toml`; no `NOTICE` file). `edition = "2021"`, `rust-version = "1.82"`.
- **Notice to Keep:** Preserve the GPL-3.0-or-later header, GNU GPL v3 `LICENSE` text, and credit `Sculta authors (https://github.com/wrong-nebula/sculta)` for reused crates/modules.
- **What Can Be Reused:**
  - `crates/sculta-core` (minimal deps: `serde`, `serde_json`, `thiserror`, `smallvec`): double-precision polyhedral mesh kernel, `boolean` (BVH-localized CSG with coplanar tie-breaking & retry), `bvh4`, `bevel_pro`, `cdt`, `curves`, `deform`, `features`, `invariants`, `primitives`, `remesh`, `repair`, `sdf_blend`, `selector`, `sketch2d`, `step_brep`, `uv`, `export`/`import` helpers.
  - Later optional reference/reuse: `sculta-lang`, `sculta-print`, `sculta-cad`.
- **What Cannot / Should Not Be Reused:**
  - `Maathony/forma-rust-blender` returned HTTP 404 (not available).
  - Do **not** embed `sculta-cli`, `sculta-server`, `sculta-wasm`, or the standalone `sculta-mcp` server shell; we build one unified app + native `mcp` crate over our shared scene/undo system.
  - Check individual file headers before copying any file from `crates/sculta-core` in case any sub-module credits a separate upstream author.
  - Note: Sculta focuses on watertight polyhedral/CAD solids; organic free-form sculpting, arbitrary non-manifold game-mesh topology, and multires still require our BMesh-style editing layer in `modeling`.

---

### 3. TextureCraft (`storytold/texturecraft`)

- **Upstream:** `https://github.com/storytold/texturecraft` (inspected `main`, workspace version `0.7.4`)
- **Files Inspected:** `NOTICE`, `ATTRIBUTION.md` (header), `Cargo.toml`, `README.md`, crate `Cargo.toml` license lines for `core`, `texel`, `geom`, `compose`, `bake`, `paint`, `formats`, `render`, `engine`.
- **Verified License:** `MIT OR Apache-2.0` (`LICENSE-MIT`, `LICENSE-APACHE`; `edition = "2024"`, `resolver = "3"`).
- **Copyright / Notice to Keep:**
  ```text
  TextureCraft
  Copyright (c) 2026 ArtCraft Team and the TextureCraft contributors.
  Licensed under the MIT License or the Apache License, Version 2.0, at your option.
  ```
  When reusing code, retain both the copyright notice and applicable MIT/Apache-2.0 license text plus relevant third-party entries from TextureCraft's `NOTICE` (e.g., `same-file`, `mikktspace`, `icu_normalizer`, etc., if pulled in).
- **What Can Be Reused:**
  - Architecture and selected Rust modules from `crates/texel` (copy-on-write tiled texel engine), `crates/paint`, `crates/compose` (layer stack, masks, per-channel blending), `crates/bake` (AO, curvature, thickness, normal, position map baking), `crates/geom`, `crates/formats`, and `crates/automation` patterns.
  - Note: Verify `wgpu` version compatibility with our low-end Intel HD 4000 target (OpenGL 4.0 / no Vulkan / no DX12) before importing `crates/render` or `crates/ui-egui` directly.
- **What Cannot Be Reused:**
  - **`docs/brand/`** — explicitly **NOT open source** per `NOTICE` (`docs/brand/LICENSE-brand.txt`). Do **not** copy the ArtCraft name, wordmark, logos, or TextureCraft app icon.
  - Any bundled asset in `assets/` or `vendor/` unless its specific row in TextureCraft's `ATTRIBUTION.md` is audited and its license file copied (for example, `studio_small_09_512.hdr` by Sergej Majboroda / Poly Haven is `CC0-1.0` and may be used with attribution; `craft-fonts` must carry their `OFL-*.txt` files if ever used).

---

### 4. ArmorPaint (`armory3d/armory` → `/paint`)

- **Upstream:** `https://github.com/armory3d/armory` (GitHub redirects `armory3d/armorpaint` → `armory3d/armory`; inspected `main`, `paint/` directory)
- **Files Inspected:** `license.md`, `readme.md`, `paint/readme.md`, `paint/sources/` listing, `paint/plugins/` listing.
- **Verified License:** The zlib/libpng License (`license.md`).
  ```text
  # The zlib/libpng License
  https://github.com/armory3d/armory
  ```
- **What Can Be Reused:**
  - **Legally:** zlib/libpng is fully compatible with `GPL-3.0-or-later`. Algorithms and ideas can be ported or reused provided we do not misrepresent origin, mark altered source versions clearly, and retain the zlib notice if source text is redistributed.
  - **Engineering plan:** Use ArmorPaint primarily as a **feature, UX, and shader reference** (layer/mask UX, brush engine options, triplanar projection, procedural node-to-shader compilation, bake passes like curvature/AO/ID/bent-normal, UV island dilation/padding). Port specific algorithms cleanly into Rust in `crates/paint`.
- **What Cannot / Should Not Be Reused:**
  - Do **not** vendor the C/Iron/Kinc/MiniC runtime (`base/`, `paint/project.c`, `paint/sources/*.c`) — it requires Clang + Vulkan SDK on Windows, mixes C into our pure-Rust workspace, and conflicts with our Intel HD 4000 (OpenGL 4.0) low-end target.
  - Do **not** redistribute paid pre-compiled ArmorPaint binaries or use ArmorPaint trademarks/branding.
  - Audit individual files inside `paint/plugins/` and `paint/assets/` before referencing or porting any specific plugin or asset.

---

### 5. `EL4CTEO/rust-blender-mcp`

- **Upstream:** `https://github.com/EL4CTEO/rust-blender-mcp` (inspected `main`, workspace version `0.7.0`)
- **Files Inspected:** `LICENSE` (Apache-2.0, 201 lines), `Cargo.toml`, `README.md`, `crates/` listing, `crates/proto/src/`, `crates/server/src/`.
- **Verified License:** `Apache-2.0` (`authors = ["EL4CTEO"]`, `edition = "2024"`, `resolver = "3"`; no `NOTICE` file).
- **Notice to Keep:** Preserve the Apache License 2.0 text, copyright attribution (`Copyright EL4CTEO` / `rust-blender-mcp contributors`), and note all modifications made to adapted schemas/code. Because `Apache-2.0` is compatible one-way with `GPL-3.0-or-later`, the combined application is distributed under `GPL-3.0-or-later`.
- **What Can Be Reused:**
  - Typed tool design covering 21 tools: `scene`, `inspect`, `look`, `measure`, `object`, `modifier`, `mesh_edit`, `set`, `material`, `nodes`, `uv`, `bake`, `assets`, `animate`, `stage`, `render`, `file`, `undo`, `session`, `exec`, `batch` — plus 4 prompts (`game_asset`, `product_render`, `print_ready`, `review_scene`) and 3 resources (`app://scene`, `app://file`, `app://instances` — renamed from `blender://`).
  - Transactional execution model: every mutating tool call = one undo step, structured scene diff in reply, automatic rollback on error, `batch` up to 200 calls atomically.
  - Visual diagnostics design: camera/viewport/wireframe/clay/face-orientation/material/UV views, zoomed crop, image diff, labelled multi-angle sheet.
  - Selected pure-Rust schema/geometry/server code from `crates/proto`, `crates/geom`, and `crates/server` (adapted to call our `core` scene/undo directly in-process).
- **What Cannot Be Reused (Design & Policy):**
  - `crates/bridge` (Blender Python extension bridge) and `crates/server/src/post_worker.py` — explicitly excluded; our app has **no Blender process and no Python bridge**.
  - Remote model library tokens (`Sketchfab`, `Poly Pizza`) must never be bundled or enabled silently; optional opt-in only.
  - Do **not** reuse Blender trademarked names in tool URIs, binary names, or marketing.

---

## Re-Check Policy for Future Milestones

Whenever a new crate or file is added to the repository:
1. Verify its SPDX license identifier (compatible with `GPL-3.0-or-later`: `GPL-3.0-or-later`, `GPL-2.0-or-later`, `LGPL-2.1-or-later`, `Apache-2.0`, `MIT`, `BSD-2-Clause`, `BSD-3-Clause`, `Zlib`, `ISC`, `MPL-2.0`, `BSL-1.0`, `CC0-1.0` for assets).
2. Add an entry here (author, source URL, version/commit SHA, license, modifications).
3. Keep verbatim license texts in `LICENSES/` (to be created upon Milestone 1 approval alongside root `LICENSE` = GNU GPL v3.0).
4. Run `cargo-deny` (once installed in CI) to enforce allowed licenses automatically on every GitHub pull request.
