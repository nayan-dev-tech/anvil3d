# Master Architecture & Milestone Plan

> **Status:** Awaiting User Approval — **No application code written yet.**
>
> **License:** `GPL-3.0-or-later` (original project name TBD before first public GitHub push — do **not** use "Blender", "ArmorPaint", or "TextureCraft" trademarks).
>
> **License Audit:** See [THIRD_PARTY.md](THIRD_PARTY.md).

---

## 1. Honest Target Reality & Reference Hardware

This plan is engineered specifically to run **smoothly without lag or hangs on low-end PCs** and to be open-source ready on GitHub.

### Reference Machine Detected
| Spec | Detected Value | Engineering Implication |
|---|---|---|
| CPU | Intel Core i7-3770 (4C / 8T @ 3.40 GHz) | Keep heavy ops multi-threaded (Rayon) with bounded queues; never block UI thread |
| RAM | 7.89 GB | Hard budget: idle ≤ 80 MB RSS; typical mid-poly scene ≤ 250 MB; copy-on-write undo & tiled textures |
| GPU | **Intel HD Graphics 4000** (Driver `10.18.10.5161`) | **Critical:** No Vulkan, no DX12, no OpenGL 4.3 Compute Shaders. Hardware API on Windows is **OpenGL 4.0 (WGL)** / **D3D11 FL11_0** |
| Disk Free | 69.9 GB (`C:`) | Plenty of space for Rust toolchain, `target/`, and test fixtures |
| Build Tools | Visual Studio 2022 Build Tools (MSVC); Rust stable & Git installed in Milestone 0 | Target `x86_64-pc-windows-msvc` with Rust `>= 1.95` (Edition 2024) |
| Blender Refs | Local Blender 4.2.23 LTS & 3.6.23 LTS installers (reference only) | Binary `.msi` is **never** extracted into the repo; algorithms come from `blender-v4.2-release` source only. Blender 4.2 may be used locally as a read-only output test oracle |

### Critical Low-End Rendering Decision (Intel HD 4000)
`wgpu` natively supports Vulkan, DX12, Metal, and OpenGL/GLES (`wgpu::Backends::GL` via WGL on Windows). It does **not** have a native DX11 backend.
Therefore, `crates/render` will:
1. Target **downlevel WebGPU / OpenGL 4.0 / GLES 3.0 limits** by default (NO mandatory compute shaders, NO bindless arrays, NO storage buffers in vertex shaders on the baseline path).
2. Auto-select `Vulkan → DX12 → Metal → GL`, seamlessly falling back to **GL (WGL)** on older GPUs like Intel HD 4000, plus a documented **software fallback** for headless CI/MCP testing and broken drivers.
3. Keep shaders simple (`GLSL 330` / `ES 300`-friendly WGSL) so Intel's legacy Ivy Bridge shader compiler compiles cleanly and fast.
4. Implement **GPU skinning via vertex-shader uniform matrix palette** (e.g., 64–128 bones per draw call chunk, falling back to storage buffer only when adapter limits allow).
5. Support **optional compute acceleration** behind capability checks (for baking, particles, and GPU raytracing on modern GPUs) with deterministic CPU Rayon fallbacks on HD 4000.

---

## 2. Full Blender 4.2 Parity Vision vs. Phased Roadmap

You asked for **all Blender 4.2 features, nothing left out, easier to use, zero lag on low-end PCs, and thoroughly tested**. Blender 4.2 represents ~25+ years of C/C++ engineering across dozens of huge subsystems. To keep the project **shippable, bug-free, and genuinely fast** instead of stalling half-built, every single Blender 4.2 domain is tracked below across **Phase 1 (Milestones 1–7, your requested build order)** and **Phase 2+ (Long-Term Full Parity Roadmap)** — nothing is forgotten.

### Blender 4.2 Feature Coverage Matrix

| Blender 4.2 Subsystem | Phase 1 (Milestones 1–7) | Phase 2+ (Full Parity Expansion) |
|---|---|---|
| **Core Scene, Collections, Data-Blocks, Outliner, Undo** | Arena/generational IDs, scene graph, transforms, collections, instancing, CoW undo/redo, dirty tracking | Full library linking/overrides, asset browser, packing/unpacking, `.blend` reader/writer (read-only import first) |
| **Viewport & Shading** | Orbit/pan/zoom, grid, axes, selection/gizmos (G/R/S + visual handles), solid/wireframe/clay/face-orientation/UV/PBR preview, lazy redraw | EEVEE-style real-time shadows/SSR/SSAO/volumetrics, Cycles-class CPU/GPU path tracer, Light Groups, HDRI world nodes |
| **I/O Formats** | glTF 2.0 / GLB import & export (meshes, PBR, cameras, lights, skins, animations) | OBJ, STL, PLY, 3MF, STEP (`sculta-core`), FBX, USD, Alembic, Collada, SVG, OpenEXR, TIFF, HDR, PSD, `.blend` |
| **Mesh Modeling & Booleans** | Primitives, edit mode (vert/edge/face), extrude, inset, bevel, loop cut, knife, bridge, merge, normals, mirror, solidify, array, subsurf (Catmull-Clark), boolean (Sculta CSG), smooth SDF blend, repair/lint | Full BMesh parity (all edit ops, spin, screw, poke, triangulate, bisect, rip), curves/NURBS/surfaces, metaballs, 3D text, remesh/voxel, decimate, full modifier stack parity |
| **Sculpting & Retopology** | Basic grab/smooth brush hook (after modeling core) | Full dynamic topology (Dyntopo), multiresolution sculpting, voxel remesh, face sets, masks, cloth/elastic/pose brushes, quad retopology |
| **UV Editing** | Auto box/smart unwrap, island pack, seam marking, UV viewport diagnostics | LSCM/ABF++ conformal unwrap, UDIM tiles, UDIMS bake/paint, pins, live unwrap, stretch heatmaps |
| **Texture Painting & Materials** | Tiled CoW textures (TextureCraft-inspired), PBR channels (albedo/roughness/metallic/normal/height/emission), layers, masks, brush stamping, undo per stroke, dirty-tile GPU upload, Principled-style PBR shader, mesh map baking (AO/normal/curvature/thickness) | Full procedural node graph (Shader Nodes, Smart Materials, ArmorPaint-inspired triplanar/generators/filters), 2D UV view paint sync, clone/smear/fill/gradient tools, particle/decal painting, OCIO color management |
| **Rigging & Weighting** | Armatures/bones, parent/child hierarchy, edit/pose modes, bone roll/mirror, linear-blend & dual-quaternion GPU skinning, automatic bone-heat/distance weights, weight paint mode, core constraints (IK 2-bone/CCD, Copy Transforms/Rot/Loc, Track To, Limit) | Full Rigify-style auto-rig templates, B-Bones (bendy bones), full constraint catalog, drivers, corrective smooth/lattice/mesh deform, muscle/jiggle helpers, pose library |
| **Animation** | Keyframes, timeline, dope sheet, F-Curve editor (Linear/Constant/Bezier/easing), playback & FPS lock, actions, NLA strips & blending, shape keys (morph targets), onion skinning basics | Full Graph Editor handles/modifiers, NLA transitions/tweaks, motion paths, baking actions, camera switching, Grease Pencil / 2D animation |
| **MCP (AI-Native Control)** | Built directly in-process over `core` scene & undo; grows with every milestone; 21 typed tools modeled on `rust-blender-mcp` + transactional batch/diff/rollback + headless visual `look` | Full coverage of sculpt, physics, node graphs, compositor, VSE, asset libraries (opt-in), scripted macro DSL (Sculta-Pipe / safe Rhai sandbox instead of Python) |
| **Geometry Nodes** | *(Deferred to Phase 2)* | Procedural field-based node graph, instancing, zones/loops, viewer node, reusable node groups |
| **Physics & Simulations** | *(Deferred to Phase 2)* | Rigid body, cloth, soft body, hair/curves, particles, fluid/smoke/fire (CPU fallback + optional GPU compute) |
| **Compositor, VSE & Motion Tracking** | *(Deferred to Phase 2)* | Real-time node compositor, Video Sequence Editor (strips, audio sync, FFmpeg optional), camera/object tracking, masking |
| **Easy-to-Use UX Extras** | Unified context toolbar, beginner-friendly keymap presets (Blender-compatible + Industry Standard), live search (`F3`), non-destructive action history, clear error banners | Interactive tutorials, presets library, multi-language i18n, plugin/extension API (sandboxed WASM/Rhai, no arbitrary native code risk) |

---

## 3. Cargo Workspace Architecture

One clean Cargo workspace with the exact 9 crates requested, plus strict dependency layering (no circular deps, no UI leaking into `core`, lazy Cargo features so unused subsystems cost zero startup RAM/time):

```text
app/  (Cargo workspace root, GPL-3.0-or-later)
├── Cargo.toml
├── LICENSE              # GNU GPL v3.0 text (added on approval)
├── THIRD_PARTY.md       # Already created
├── PLAN.md              # This file
├── LICENSES/            # Apache-2.0, MIT, Zlib, GPL-2.0 texts for attribution
├── crates/
│   ├── core/            # Scene graph, generational IDs, CoW Arc snapshots, undo/redo,
│   │                    # transactions + structural diffs, commands, task scheduler,
│   │                    # telemetry (FPS/RAM/frame-time/startup timers), units, settings
│   ├── render/          # wgpu downlevel-first renderer (GL 4.0 WGL / DX12 / Vulkan / Metal
│   │                    # + headless software readback), GPU skinning (uniform palette),
│   │                    # dirty-rect tiled texture uploader, PBR & diagnostic passes
│   │                    # (wire, clay, normals, face-orientation, UV, crop, image diff)
│   ├── modeling/        # Polyhedral kernel & CSG booleans (reusing sculta-core),
│   │                    # BMesh-style editable half-edge mesh for arbitrary edit mode,
│   │                    # primitives, modifiers, repair/invariants, UV unwrap/pack
│   ├── paint/           # Optional/lazy feature crate: tiled CoW texels (TextureCraft),
│   │                    # layers/masks/blend modes, brushes, dilation, CPU/GPU map baking
│   │                    # (AO, curvature, normal, thickness, position), PBR material graph
│   ├── rig/             # Armatures, pose evaluation, LBS + dual-quaternion skinning data,
│   │                    # auto-weights, weight painting ops, constraints & IK solvers
│   ├── anim/            # Timeline, keyframes, F-Curves (Bezier/easing), Actions, NLA
│   │                    # blending, Shape Keys, Drivers (safe expressions), playback clock
│   ├── io/              # glTF 2.0 / GLB first; later OBJ/STL/PLY/3MF/STEP/FBX/USD/EXR;
│   │                    # native compact project format (.zstd + versioned serde schema)
│   ├── mcp/             # Native in-process MCP server (stdio + opt-in loopback TCP+token)
│   │                    # sharing Arc<Mutex/RwLock<AppSession>> — NO Blender/Python bridge!
│   │                    # Typed tools modeled on EL4CTEO/rust-blender-mcp, transactional
│   │                    # batch (≤200 calls), scene diff replies, rollback, visual `look`
│   └── ui/              # Thin reactive desktop shell (winit + egui/eframe on shared wgpu
│                        # device, redraw-only-on-change), viewport, outliner, inspector,
│                        # modifier/paint/rig/anim panels, command palette, CLI binary entry
├── tests/               # Cross-crate integration, golden images, fuzz/property tests
└── .github/workflows/   # CI: fmt, clippy, test, release build & binary size check
```

### Shared Scene & Undo Architecture (`crates/core`)
- **Single Source of Truth:** `Scene` holds typed generational arenas (`Objects`, `Meshes`, `Materials`, `Textures`, `Armatures`, `Actions`, `Cameras`, `Lights`, `Collections`). Heavy buffers (`MeshData`, `ImageTile`, `SkinWeights`) are wrapped in `Arc<T>` for **copy-on-write (CoW)** sharing.
- **Transactional Undo/Redo:**
  - Every UI action, drag-end, paint stroke, or MCP `tool`/`batch` call executes inside `Transaction`.
  - Pushing an undo step snapshots only cheap `Arc` handles + changed metadata (**kilobytes, not megabytes**).
  - Failing mid-transaction (e.g., invalid boolean, assert failure, MCP batch error at call #47 of 200) **automatically rolls back** cleanly to the pre-transaction snapshot with zero partial state!
  - Structural `SceneDiff` is emitted automatically from snapshot comparisons — feeding **both** the UI history panel, incremental GPU buffer updates, and MCP tool responses.
- **Reactive Dirty Tracking:**
  - Fine-grained `DirtyFlags` (`TRANSFORM`, `GEOMETRY`, `TOPOLOGY`, `MATERIAL`, `TEXTURE_TILES`, `SKIN`, `CAMERA`, `UI_ONLY`).
  - Window event loop uses **wait mode** (`ControlFlow::Wait`), waking only on input, active animation playback, or completed background task — **0% idle CPU, minimal battery/heat**.
- **Lazy Feature Loading:**
  - Both compile-time Cargo feature flags (`paint`, `rig`, `anim`, `mcp`, `extra-formats`) **and** runtime lazy initialization (`OnceCell`/optional subsystem state): e.g., paint tile pools, bake pipelines, IK workspaces, and MCP tokio runtime consume **0 bytes and 0 ms startup** until opened/enabled.

### Code Quality & Safety Standards
- Workspace Clippy lints modeled on `sculta`: `unsafe_op_in_unsafe_fn = "warn"`, `unwrap_used = "warn"`, `panic_in_result_fn = "warn"`, `undocumented_unsafe_blocks = "warn"`, `todo = "warn"`, `dbg_macro = "warn"`, `clone_on_ref_ptr = "warn"`.
- Corrupt files or malformed MCP calls **never** crash the app — always return structured `Result<T, AppError>` with clear user-facing messages.
- Every bug fix ships with a regression test.
- Background jobs run on bounded worker threads with cancellation tokens and progress reporting (UI never freezes / hangs).

---

## 4. Performance Budgets (Measured Every Milestone on i7-3770 / 8 GB / HD 4000)

A built-in `--bench` / `core::telemetry` harness records and logs every milestone:
- **Startup Time:** cold launch → first presented viewport frame (Target M1: **< 500 ms** on HD 4000 release build; keep **< 1.0 s** even at M7).
- **Idle CPU:** **~0%** (no busy repaint loop; redraw count stays frozen when untouched).
- **Idle RAM (RSS):** M1 **≤ 60–80 MB**; loaded 100k-tri scene **≤ 200 MB**; painting 2K×2K RGBA tiled layers **≤ 350 MB** (only touched tiles allocated!).
- **Viewport FPS:** 10k tris **≥ 60 FPS**, 100k tris **≥ 30–60 FPS**, 20-bone skinned 20k-tri character **≥ 30–60 FPS** on Intel HD 4000 (measured at 1280×720).
- **GPU Upload:** Dirty-tile rect uploads only (e.g., 128×128 / 256×256 tiles — never re-upload full 4K/8K images per brush dab).
- **Binary Size:** Release stripped target M1 **< 12 MB**, M7 **< 30 MB**.

Each milestone report will include a before/after table of **Startup ms · Idle CPU · RAM RSS · FPS (10k/100k tris) · Binary MB · Test Pass Count**.

---

## 5. Exact Milestone Order (One Milestone at a Time)

Rule: For each milestone — **implement → test (unit + integration + manual check steps) → benchmark FPS/RAM/startup → commit → show you how to verify → stop and wait for your OK.**

### Milestone 0 — Toolchain & Repo Hygiene (Prerequisites)
- Confirm original project name (so we never infringe "Blender" trademark).
- Install Git and Rust stable (`>= 1.95`, `x86_64-pc-windows-msvc`, using Visual Studio 2022 Build Tools).
- Initialize git repo, add root `LICENSE` (GPL-3.0-or-later), `LICENSES/` verbatim third-party texts, `.gitignore`, `.github/workflows/ci.yml`, `CONTRIBUTING.md`, `SECURITY.md`, README skeleton.
- **Stop & check:** `rustc --version`, `cargo --version`, `git status`.

### Milestone 1 — Core + Viewport (`core`, `render`, `ui`)
- Workspace scaffold with all 9 crate stubs (clean boundaries, lints, lazy features).
- `core`: generational scene graph, transform hierarchy, collections, CoW `Arc` undo/redo (`Transaction`, `SceneDiff`), `DirtyFlags`, telemetry overlay/CLI `--bench`.
- `render`: `wgpu` downlevel-safe renderer verified on **Intel HD 4000 (OpenGL 4.0 WGL)** + headless readback path; infinite grid, axes, shaded/wireframe/clay/face-orientation modes, crisp selection outline, basic PBR lit shading (1 sun + ambient hemisphere).
- `ui`: clean dark low-contrast easy-to-use shell, redraw-only-on-change, Outliner, Properties Inspector, viewport camera (orbit/pan/zoom/focus), Move/Rotate/Scale gizmos + `G/R/S` modal transforms, `Ctrl+Z`/`Ctrl+Shift+Z`, FPS/RAM/draw-count HUD toggle.
- Native `.proj` save/load (minimal scene snapshot).
- **MCP growth:** `mcp` trait/dispatch interface defined inside `core` (not yet exposed over transport).
- **Tests & Check:** Unit tests for undo/redo rollback + transform math + dirty tracking; headless render snapshot test; run on HD 4000 and verify 0% idle CPU, startup, RAM, FPS.

### Milestone 2 — glTF 2.0 / GLB I/O (`io`)
- Robust glTF 2.0 / `.glb` import & export (meshes, normals, tangents via `mikktspace`, UVs, vertex colors, PBR materials/textures, hierarchy, cameras, lights; lossless round-trip preserves names/units).
- Graceful validation & error reporting (zero panics on malformed/truncated files).
- Async/background loading with progress bar and cancel button (zero UI hangs!).
- **Tests & Check:** Round-trip tests on standard cube/damaged-helmet-style fixtures, fuzz/malformed-file tests, optional output comparison vs. Blender 4.2 `.msi` (if installed locally). Measure load time & RAM on 100k-tri GLB.

### Milestone 3 — Modeling & Booleans (`modeling`)
- Integrate `sculta-core` (GPL-3.0-or-later) for strict watertight polyhedral ops, BVH-localized CSG booleans (`union`/`cut`/`intersect` + `smooth_*` SDF blends), `bevel`, `shell`, `repair`, `invariants` (watertight/non-manifold/boundary checks), and semantic selectors.
- Add BMesh-style editable mesh layer (non-manifold safe for game artists) with edit mode: Vertex/Edge/Face selection, Extrude, Inset, Bevel, Loop Cut, Merge, Delete/Fill, Normals recalc, Mirror, Solidify, Array, Catmull-Clark Subdivision (porting Blender 4.2 `GPL-2.0-or-later` algorithms with preserved SPDX headers).
- Non-destructive modifier stack evaluated lazily on dirty flag.
- Basic UV unwrap (box/smart) + island packing + UV diagnostic view.
- **Tests & Check:** Watertight invariant tests, boolean stress suite (coplanar faces, tangent cylinders, multi-hole patterns), modifier undo/redo round-trips, interactive latency benchmark on HD 4000.

### Milestone 4 — Native In-Process MCP (`mcp`)
- Built directly into the app (`--mcp` stdio mode + live GUI attach via loopback TCP with per-session random token, **no Blender, no Python**).
- Tool design adapted from `EL4CTEO/rust-blender-mcp` (Apache-2.0 notices preserved):
  - Initial live tools matching M1–M3: `scene`, `inspect`, `look` (multi-angle, wireframe, clay, face-orientation, UV, crop, image diff via headless renderer), `measure` (distances, raycast, sections, manifold checks), `object`, `modifier`, `mesh_edit`, `set`, `uv`, `file`, `undo`, `session`, `batch` (up to 200 atomic calls, single undo step, rollback on failure, compact `SceneDiff` reply).
  - Prompts: `game_asset`, `print_ready`, `review_scene`. Resources: `app://scene`, `app://file`, `app://instances`.
  - Safe `--read-only` flag; zero arbitrary shell/Python execution.
- **Tests & Check:** End-to-end JSON-RPC stdio tests, batch atomic rollback test (fail at step #10 → verify scene unchanged), latency benchmark (target sub-ms scene reads!), image verification test.

### Milestone 5 — Texture Painting & Baking (`paint`)
- Lazy-loaded paint subsystem (0 MB until Paint Mode opened).
- Reuse/adapt TextureCraft (`MIT OR Apache-2.0`, notices kept, no `docs/brand/`) tiled copy-on-write texel engine (e.g., 128×128 / 256×256 tiles) so even 4K/8K textures stay fast & low-RAM, uploading **only dirty tiles** to GPU.
- Layer stack: paint layers, fill layers, groups, masks, blend modes, per-channel PBR painting (Base Color, Roughness, Metallic, Normal/Height, Emission), brush dynamics (size, hardness, opacity, flow, spacing, jitter, symmetry), UV island dilation/padding (ArmorPaint reference).
- CPU Rayon (with optional GPU compute on capable GPUs) mesh-map baker: Ambient Occlusion, Curvature, Normal, Position, Thickness.
- Material properties + live PBR viewport sync + export packed ORM/albedo/normal PNG/TGA/EXR.
- **MCP growth:** add `material`, `nodes` (basic PBR material stack), `bake`, and paint-layer/stroke/export tools.
- **Tests & Check:** Tile CoW sharing & undo memory test, dirty-rect upload count verification, bake correctness tests, stroke FPS test on HD 4000 with 2K texture set.

### Milestone 6 — Rigging & GPU Skinning (`rig`)
- Armature object type: Edit Mode (add/extrude/subdivide/mirror/roll bones) & Pose Mode.
- Hierarchical bone transforms, automatic distance/heat-based vertex weights (referencing Blender 4.2 `GPL-2.0-or-later` algorithms with SPDX headers), manual Weight Paint mode (using tiled/sparse vertex-group updates + Undo).
- **GPU Skinning** in `render`: LBS + Dual Quaternion toggle, uniform matrix palette chunked for OpenGL 4.0 / Intel HD 4000 compatibility (SSBO upgrade path on newer GPUs).
- Core constraints: Copy Location/Rotation/Scale/Transforms, Limit Transforms, Track To / Damped Track, 2-Bone IK + CCD/FABRIK IK.
- glTF skin export/import round-trip verified in `io`.
- **MCP growth:** extend `object`/`inspect`/`set` + add rigging & weighting actions (create bone, parent, auto-weight, set constraint, pose).
- **Tests & Check:** Skinning rest-pose identity test, dual-quaternion volume preservation test, IK convergence test, glTF skin round-trip test, FPS benchmark on 20k-tri skinned character on HD 4000.

### Milestone 7 — Animation (`anim`)
- Timeline bar, play/pause/scrub, frame rate control, frame range, keyframe insertion (`I` / UI button / auto-key).
- F-Curve engine: Constant, Linear, Bezier (handles + Blender-compatible easing modes), Graph Editor & Dope Sheet UI.
- Actions (reusable clips) + NLA (Non-Linear Animation) track/strip blending (replace/add/multiply + crossfade).
- Shape Keys (morph targets) with GPU/CPU blending + glTF morph/animation round-trip.
- Playback lock & dirty-only redraw (when paused = 0% idle CPU; when playing = only dirty animated objects update!).
- **MCP growth:** add `animate`, `stage` (cameras/lights/render presets), and `render` (background multi-pass/multi-camera/frame-range output with progress & cancel).
- **Tests & Check:** F-Curve interpolation & tangent unit tests, NLA blend tests, glTF animation export/import round-trip (compare vs. Blender 4.2 oracle if installed), playback FPS & RAM stability soak test (zero memory leaks over 1,000 frames).

### Phase 2+ — Continued Full Blender 4.2 Parity Milestones (Tracked After M7)
1. **M8:** Full BMesh edit parity, curve/NURBS/text modeling, complete modifier stack, decimate/voxel remesh.
2. **M9:** Sculpt Mode (multires, Dyntopo, face sets, full brush library) & retopology tools.
3. **M10:** Full Procedural Shader Nodes, Smart Materials, ArmorPaint-inspired procedural masks & generators, UDIMs.
4. **M11:** Geometry Nodes (fields, instancing, zones, node groups).
5. **M12:** Physics & Simulations (rigid body, cloth, soft body, hair/curves, particles, fluid/smoke).
6. **M13:** Extended Formats (OBJ, STL, PLY, 3MF, STEP, FBX, USD, Alembic, `.blend` import) + Path-Tracer Renderer (`Cycles`-class progressive CPU/GPU).
7. **M14:** Compositor, Grease Pencil (2D animation), Video Sequence Editor, Motion Tracking, Asset Browser & sandboxed Extension API (WASM/Rhai).

---

## 6. Decisions Needed Before Coding (Please Confirm)

1. **Original Project Name:** What name do you want for the GitHub repo, binary, and crate prefix? (e.g., `craft3d`, `openforge3d`, `anvil3d`, `polycraft`, etc. — must **not** use "Blender" to avoid trademark issues.)
2. **Approve Milestone 0 + Milestone 1 Start:** Are you okay with:
   - Installing **Rust stable (`>= 1.85`, MSVC)** and **Git** (using your existing `VS2022BuildTools`)?
   - Reusing `sculta-core` (`GPL-3.0-or-later`), adapting TextureCraft (`MIT OR Apache-2.0`) texel/paint patterns (excluding `docs/brand/`), referencing ArmorPaint (`Zlib`) ideas, adapting `EL4CTEO/rust-blender-mcp` (`Apache-2.0`) tool design natively, and porting Blender 4.2 (`GPL-2.0-or-later`) algorithms module by module?
   - Using `wgpu` downlevel-safe backend (**OpenGL 4.0 WGL** on your Intel HD 4000) + `egui`/`eframe` for the reactive UI?
3. **Roadmap Scope Confirmation:** Confirm the phased approach above (M1–M7 core suite first, then M8–M14 expanding to full Blender 4.2 parity) so every milestone ships fast, tested, and bug-free.

**Waiting for your approval before creating the workspace or writing any code.**
