//! `anvil3d` binary entry point.

mod app;
mod bench;

use anvil3d_render::Renderer;
use std::time::Instant;

fn main() {
    let process_start = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();

    let mut run_bench = false;
    let mut backend_pref: Option<String> = None;
    let mut open_path: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--bench" => run_bench = true,
            "--version" | "-V" => {
                println!("anvil3d {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--help" | "-h" => {
                println!(
                    "Anvil3D {} — pure-Rust 3D suite (GPL-3.0-or-later)\n\
                     Usage:\n  \
                       anvil3d [--open <scene.anvil>] [--backend auto|vulkan|dx12|metal|gl]\n  \
                       anvil3d --bench [--backend auto|vulkan|dx12|metal|gl]\n  \
                       anvil3d --version",
                    env!("CARGO_PKG_VERSION")
                );
                return;
            }
            "--backend" => {
                if let Some(val) = args.get(i + 1) {
                    backend_pref = Some(val.clone());
                    i += 1;
                }
            }
            "--open" => {
                if let Some(val) = args.get(i + 1) {
                    open_path = Some(val.clone());
                    i += 1;
                }
            }
            other => {
                eprintln!("Unknown argument: {other} (try --help)");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    if run_bench {
        if let Err(err) = bench::run_headless_bench(backend_pref.as_deref()) {
            eprintln!("Benchmark failed: {err}");
            std::process::exit(1);
        }
        return;
    }

    let backends = Renderer::select_backends(backend_pref.as_deref());
    let wgpu_setup = eframe::egui_wgpu::WgpuConfiguration {
        wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(
            eframe::egui_wgpu::WgpuSetupCreateNew {
                instance_descriptor: wgpu::InstanceDescriptor {
                    backends,
                    ..wgpu::InstanceDescriptor::new_without_display_handle()
                },
                power_preference: wgpu::PowerPreference::LowPower,
                device_descriptor: std::sync::Arc::new(|adapter| wgpu::DeviceDescriptor {
                    label: Some("anvil3d_gui_device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                        .using_resolution(adapter.limits()),
                    experimental_features: wgpu::ExperimentalFeatures::disabled(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                    trace: wgpu::Trace::Off,
                }),
                ..eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle()
            },
        ),
        ..Default::default()
    };

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Anvil3D — Milestone 1")
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([640.0, 420.0]),
        renderer: eframe::Renderer::Wgpu,
        depth_buffer: 24,
        wgpu_options: wgpu_setup,
        ..Default::default()
    };

    let res = eframe::run_native(
        "Anvil3D",
        native_options,
        Box::new(move |cc| Ok(Box::new(app::AnvilApp::new(cc, process_start, open_path)))),
    );
    if let Err(err) = res {
        eprintln!("Failed to run Anvil3D: {err}");
        std::process::exit(1);
    }
}
