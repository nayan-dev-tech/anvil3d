<div align="center">

# Anvil3D

**A fast, lightweight, open-source 3D creation suite & reusable pure-Rust engine — built for smooth performance on every PC, from integrated legacy GPUs to modern workstations.**

[![CI](https://github.com/nayan-dev-tech/anvil3d/actions/workflows/ci.yml/badge.svg)](https://github.com/nayan-dev-tech/anvil3d/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.95%2B%20(Edition%202024)-orange?logo=rust)](https://www.rust-lang.org/)
[![Graphics](https://img.shields.io/badge/Graphics-Vulkan%20%7C%20DX12%20%7C%20Metal%20%7C%20OpenGL-2ea44f)](#universal-graphics-api-support)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux%20%7C%20macOS-informational)](#system-requirements)
[![Status](https://img.shields.io/badge/Status-Milestone%201%20Complete-yellow)](#roadmap)

[**System Requirements**](#system-requirements) · [**Graphics APIs**](#universal-graphics-api-support) · [**Real Benchmarks**](#verified-low-end-pc-benchmarks) · [**Embed in Any App**](#use-in-any-app-not-just-one-editor) · [**Quick Start**](#quick-start) · [**Roadmap**](#roadmap)

</div>

---

## Why Anvil3D?

Most full-featured 3D suites are massive, heavy on RAM, slow to cold-start, and lag on older laptops or integrated GPUs. **Anvil3D** aims to combine the power of a complete 3D workflow (**modeling, booleans, texture painting, rigging, animation, and AI-native MCP**) with:

- **100% Pure Rust** — memory-safe, zero Python/Blender bridge overhead, tiny single-binary footprint (`~13.5 MB` stripped).
- **Zero-Lag on Low-End PCs** — **redraws only on change** (`~0%` idle CPU), copy-on-write `Arc` undo (`0.005 ms/tx`), GPU-friendly downlevel shaders, lazy subsystem loading, and planned tiled texture updates & GPU skinning.
- **Runs on Any Modern or Legacy GPU** — built on [`wgpu`](https://github.com/gfx-rs/wgpu) so it automatically picks the best backend available on your machine (**Vulkan, DirectX 12, Metal, or OpenGL 3.3–4.6 / GLES 3.0+**).
- **Open & Reusable Everywhere** — designed as modular Cargo crates, not a closed monolith, so game engines, CAD tools, DCC pipelines, and AI agents can embed Anvil3D directly.
- **Beginner-Friendly & Transparent** — clean dark studio UI, `F3` live command search, clear shortcuts, built-in `--bench` telemetry, and `GPL-3.0-or-later` license.

> **Current Status:** **Milestone 1 Complete** — core scene graph, transactional CoW undo/redo, `.anvil` save/load, downlevel-safe `wgpu` viewport (6 shading modes + gizmos), and `--bench` CLI are working and tested today. Modeling/booleans, glTF I/O, native MCP, texture painting, rigging, and animation ship step-by-step in [Milestones 2–14](#roadmap).
>
> *Disclaimer: Anvil3D is an independent open-source project and is not affiliated with the Blender Foundation. Blender is a trademark of the Blender Foundation.*

---

## Verified Low-End PC Benchmarks

Measured directly with `anvil3d --bench` (`1280×720`, release build, stripped) on a **2012-era integrated GPU with NO Vulkan and NO DX12**:

| Hardware | Spec |
|---|---|
| CPU | Intel Core i7-3770 (4C / 8T @ 3.40 GHz) |
| RAM | 8 GB DDR3 |
| GPU | **Intel HD Graphics 4000** (`OpenGL 4.0 WGL`, driver `10.18.10.5161`) |

| Metric | Measured Result | Target |
|---|---|---|
| **GPU Initialization** | `151.5 ms` | `< 400 ms` |
| **Cold Start → 1st Rendered Frame** | **`170.7 ms`** | `< 500 ms` |
| **Process RAM at Startup** | **`8.5 MB`** | `< 30 MB` |
| **Steady RAM (100k-tri scene)** | **`47.0 MB`** | `≤ 80 MB` |
| **Default Scene (12 tris, PBR)** | `1.71 ms/frm` (**`583.1 FPS`**) | `≥ 60 FPS` |
| **~10k Tris (9,600 tris, 13 draws)** | `1.94 ms/frm` (**`515.7 FPS`**) | `≥ 60 FPS` |
| **~100k Tris (99,200 tris, 28 draws)** | `4.01 ms/frm` (**`249.4 FPS`**) | `≥ 30–60 FPS` |
| **20× CoW Undo Transactions (100k scene)** | **`0.104 ms`** (`0.005 ms/tx`, `0 MB` RAM jump) | `< 5 ms` |
| **Release Binary Size (`anvil3d.exe`)** | **`13.46 MB`** | `< 20 MB` |

*(Reproduce on your own PC anytime with `anvil3d --bench`!)*

---

## Universal Graphics API Support

Anvil3D writes standard **WGSL** shaders compiled via `wgpu` + `naga` to whichever native API your PC, OS, or host app supports — including the latest APIs on new GPUs and **OpenGL / GLES** fallback on older GPUs:

| Graphics API | Platform | Selection Flag | Best For |
|---|---|---|---|
| **Vulkan** (up to 1.3+) | Windows, Linux, Android | `--backend vulkan` | Modern NVIDIA, AMD, Intel Arc GPUs & Linux desktops |
| **DirectX 12** | Windows 10 / 11 | `--backend dx12` | Modern Windows GPUs with WDDM 2.x+ drivers |
| **Metal** | macOS (Apple Silicon & Intel) | `--backend metal` | Best native performance on Mac |
| **OpenGL / GLES** (3.3–4.6 / ES 3.0+) | Windows, Linux | `--backend gl` | **Legacy GPUs (e.g., Intel HD 4000), VMs, older drivers, universal compatibility** |
| **Auto (Default)** | All platforms | `--backend auto` | Automatically picks the best working GPU backend (`PRIMARY \| GL`) |

**Why it doesn't crash on old GPUs:**
- Baseline rendering targets **downlevel WebGPU / OpenGL 4.0 / GLES 3.0 limits** — no mandatory compute shaders, no storage buffers, no bindless textures, and no `POLYGON_MODE_LINE` requirement (wireframes use a universal deduplicated edge-line buffer).
- Advanced GPU acceleration (compute baking, GPU raytracing, SSBO skinning) is designed as **optional capability-gated upgrades** on modern Vulkan/DX12/Metal/OpenGL 4.3+ hardware, with deterministic CPU fallbacks on older GPUs.

---

## System Requirements

### Minimum Requirements (Legacy / Low-End PCs)
- **OS:** Windows 10 (64-bit) · Ubuntu 22.04+ / Debian 12+ / Fedora 39+ (64-bit) · macOS 13+ (Ventura)
- **CPU:** Dual-core 64-bit processor (`x86_64` or `aarch64`, SSE4.2 recommended)
- **RAM:** **2 GB** system memory (4 GB recommended for heavy textures/scenes)
- **GPU:** Any GPU supporting **OpenGL 3.3 / 4.0**, OpenGL ES 3.0, DirectX 12, Vulkan 1.1+, or Metal (tested on **Intel HD Graphics 4000**, 2012)
- **Storage:** **50 MB** free disk space (binary is ~13.5 MB)
- **Display:** `1280×720` recommended (minimum window `640×420`)

### Recommended Requirements (Smooth Large-Scene Creation)
- **OS:** Windows 11 (64-bit) · Modern Linux (64-bit, Wayland/X11) · macOS 14+ (Apple Silicon M1 or newer)
- **CPU:** Quad-core+ processor (4C/8T or better)
- **RAM:** **8–16 GB** (for high-poly sculpting, 4K/8K tiled textures, and simulations)
- **GPU:** Vulkan 1.2+, DirectX 12, Metal 3, or OpenGL 4.6 capable GPU with **2+ GB VRAM**
- **Storage:** 1+ GB SSD space for project files, textures, and caches

---

## Use in Any App (Not Just One Editor!)

Anvil3D is architected as **clean, decoupled Rust crates** so you can reuse its core scene graph, undo system, downlevel renderer, and upcoming modeling/paint/rig/anim/MCP engines inside **any** application:

```mermaid
flowchart TD
    UI["anvil3d-ui (Desktop App & CLI)"] --> CORE["anvil3d-core (Scene, CoW Undo, Diff, Telemetry)"]
    UI --> RENDER["anvil3d-render (wgpu: Vulkan / DX12 / Metal / OpenGL)"]
    HOST["Your Rust App / Engine / CAD Tool"] --> CORE
    HOST --> RENDER
    RENDER --> CORE
    MODEL["anvil3d-modeling (M3: CSG Booleans, BMesh, UV)"] --> CORE
    PAINT["anvil3d-paint (M5: Tiled CoW PBR Paint & Bake)"] --> CORE
    RIG["anvil3d-rig (M6: Armatures, IK, Skinning)"] --> CORE
    ANIM["anvil3d-anim (M7: F-Curves, NLA, Shape Keys)"] --> CORE
    IO["anvil3d-io (M2: glTF 2.0 / GLB, OBJ, STEP, USD...)"] --> CORE
    MCP["anvil3d-mcp (M4: Native In-Process AI Tool Server)"] --> CORE
```

- **For 3D Artists & Beginners:** Standalone desktop app with calm UX, familiar shortcuts (`G`/`R`/`S`, `X`/`Y`/`Z`, `MMB` orbit, `Ctrl+Z` undo, `F3` search), and standard **glTF 2.0** workflows *(M2)* for **Godot, Unity, Unreal Engine, Bevy, Three.js, and Blender**.
- **For Rust Developers & Tool Makers:** Depend on `anvil3d-core` (zero GPU deps!) or `anvil3d-render` (plug into any `wgpu` surface or run headless for automated thumbnails, CI checks, and web/cloud services).
- **For AI Agents:** Milestone 4 embeds a native **Model Context Protocol (MCP)** server directly over the scene graph with transactional undo/rollback — zero Python bridge required.

---

## Quick Start

### Option 1 — Download Prebuilt Binary (No Rust Required)
Check the [**Releases**](https://github.com/nayan-dev-tech/anvil3d/releases) page for packaged builds for:
- **Windows** (`x86_64`) — extract zip and run `anvil3d.exe`
- **Linux** (`x86_64`) — extract tar.gz and run `./anvil3d`
- **macOS** (`aarch64` Apple Silicon) — extract tar.gz and run `./anvil3d`

*(If you run into a GPU driver quirk on an older PC, launch with `./anvil3d --backend gl`.)*

### Option 2 — Build from Source

**Prerequisites:** [Rust stable `>= 1.95`](https://rustup.rs/) (Edition 2024).
- **Windows:** Visual Studio Build Tools ("Desktop development with C++")
- **Linux (Ubuntu/Debian):**
  ```sh
  sudo apt-get update
  sudo apt-get install -y libxkbcommon-dev libwayland-dev libgl1-mesa-dev libgtk-3-dev pkg-config
  ```
- **macOS:** Xcode Command Line Tools (`xcode-select --install`)

```sh
git clone https://github.com/nayan-dev-tech/anvil3d.git
cd anvil3d

# Launch the interactive 3D viewport
cargo run --release --bin anvil3d

# Force a specific graphics backend (auto | vulkan | dx12 | metal | gl)
cargo run --release --bin anvil3d -- --backend gl

# Run the real-hardware benchmark (startup ms, FPS, RAM RSS)
cargo run --release --bin anvil3d -- --bench

# Open a saved .anvil project directly
cargo run --release --bin anvil3d -- --open scene.anvil

# Run automated checks & unit tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Controls (Milestone 1)

| Action | Shortcut |
|---|---|
| Orbit camera | `MMB` drag (or `RMB` drag / `Alt+LMB` drag) |
| Pan camera | `Shift+MMB` drag |
| Zoom | Mouse Wheel |
| Select object | `LMB` click |
| Focus selection | `Home` or `.` |
| Move / Rotate / Scale | `G` / `R` / `S` (press `X`/`Y`/`Z` to lock axis, `LMB`/`Enter` confirm, `RMB`/`Esc` cancel) |
| Toggle Wireframe | `Z` |
| Duplicate / Delete | `Shift+D` / `X` or `Delete` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Shift+Z` (or `Ctrl+Y`) |
| Save / Open `.anvil` | `Ctrl+S` / `Ctrl+O` |
| Live Command Search | `F3` |

---

## Troubleshooting

- **Black screen or GPU adapter error on old Windows PC / VM:** Try `anvil3d --backend gl` and ensure your GPU driver is up to date (OpenGL 3.3+ or Mesa/software GL).
- **Linux Wayland/X11 startup error:** Confirm `libxkbcommon-dev`, `libwayland-dev`, and `libgl1-mesa-dev` (or runtime equivalents) are installed.
- **Want to report a hardware issue?** Run `anvil3d --bench` and paste the output into a [Bug Report](https://github.com/nayan-dev-tech/anvil3d/issues/new/choose).

---

## Roadmap

We build **one thoroughly tested, benchmarked milestone at a time**. See the complete architecture and Blender 4.2 feature parity matrix in [PLAN.md](PLAN.md).

- [x] **M0** — Toolchain, `GPL-3.0-or-later` licensing, CI, cross-platform release workflow & repo hygiene
- [x] **M1** — Core scene graph, CoW `Arc` undo/redo + `SceneDiff`, `.anvil` I/O, downlevel-safe `wgpu` viewport (6 shade modes + gizmos), telemetry & HD 4000 benchmarks
- [ ] **M2** — **glTF 2.0 / GLB Import & Export** (async loading, `mikktspace` tangents, validation, zero panics)
- [ ] **M3** — **Modeling & Booleans** (`sculta-core` watertight CSG booleans, BMesh-style editing, modifiers, Catmull-Clark subsurf, UV unwrap/pack)
- [ ] **M4** — **Native In-Process MCP Server** (typed tools inspired by `rust-blender-mcp`, atomic batch up to 200 calls, visual `look` diagnostics, zero Python bridge)
- [ ] **M5** — **Tiled Texture Painting & Baking** (TextureCraft-inspired CoW tiles, PBR layers/masks, dirty-tile GPU upload, AO/curvature/normal/thickness bake)
- [ ] **M6** — **Rigging & GPU Skinning** (armatures, LBS + dual-quaternion uniform-palette skinning, auto-weights, weight paint, IK constraints)
- [ ] **M7** — **Animation** (timeline, F-Curves/Graph Editor, Dope Sheet, Actions, NLA blending, Shape Keys)
- [ ] **M8–M14** — Full parity expansion: Sculpt Mode & Dyntopo, Shader Nodes & Smart Materials, Geometry Nodes, Physics/Particles/Cloth/Fluid, OBJ/STL/3MF/STEP/FBX/USD/`.blend` import, Path Tracer, Compositor, VSE, Grease Pencil, and sandboxed Extensions (WASM/Rhai)

---

## License & Third-Party Credits

Anvil3D is open-source software licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — see [LICENSE](LICENSE).

Full upstream license audits, copyright notices, and reuse rules live in [THIRD_PARTY.md](THIRD_PARTY.md) and [`LICENSES/`](LICENSES/):
- [**Blender**](https://github.com/blender/blender) (`GPL-2.0-or-later` — algorithm ports, module by module; trademarks excluded)
- [**Sculta** (formerly Forma)](https://github.com/wrong-nebula/sculta) (`GPL-3.0-or-later` — planned polyhedral modeling & CSG boolean reuse)
- [**TextureCraft**](https://github.com/storytold/texturecraft) (`MIT OR Apache-2.0` — planned tiled texel/paint/compose patterns; `docs/brand/` excluded)
- [**ArmorPaint**](https://github.com/armory3d/armory) (`Zlib` — painting UX, shader & baking reference)
- [**EL4CTEO/rust-blender-mcp**](https://github.com/EL4CTEO/rust-blender-mcp) (`Apache-2.0` — native MCP tool schemas & transactional rollback design; Python bridge excluded)

---

## Contributing & Support

Contributions, bug reports, hardware benchmarks (especially on older GPUs & Linux/macOS!), and feature ideas are warmly welcome!
- Read [CONTRIBUTING.md](CONTRIBUTING.md) and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)
- Report vulnerabilities privately via [SECURITY.md](SECURITY.md)
- If you find Anvil3D useful, **please give the repo a ⭐ Star** to help others discover it!
