//! Headless GPU benchmark harness for measuring startup, FPS, and RAM RSS on real hardware.

use anvil3d_core::{
    MeshData, Object, ObjectKind, OrbitCamera, PrimitiveKind, Scene, ShadeMode, Transform,
    process_rss_mb,
};
use anvil3d_render::{GizmoDrawMode, HeadlessContext, RenderOptions};
use glam::Vec3;
use std::time::Instant;

pub fn run_headless_bench(backend_pref: Option<&str>) -> Result<(), String> {
    let start = Instant::now();
    let width = 1280u32;
    let height = 720u32;

    println!("=== Anvil3D Milestone 1 Benchmark ({width}x{height}) ===");
    let rss_start = process_rss_mb();

    let mut ctx = HeadlessContext::new(width, height, backend_pref)
        .map_err(|e| format!("GPU init failed: {e}"))?;
    let gpu_init_ms = start.elapsed().as_secs_f64() * 1000.0;
    println!("Adapter:      {}", ctx.adapter_label());
    println!("Driver:       {}", ctx.adapter_info.driver_info);
    println!("Device Type:  {:?}", ctx.adapter_info.device_type);
    println!("GPU Init:     {gpu_init_ms:.1} ms");
    println!("RSS Start:    {rss_start:.1} MB");

    let cam = OrbitCamera::default();
    let opts = RenderOptions {
        shade_mode: ShadeMode::RenderedPbr,
        show_grid: true,
        show_selection_wire: true,
        gizmo_mode: GizmoDrawMode::Move,
        gizmo_origin: Some(Vec3::new(0.0, 0.0, 1.0)),
        gizmo_scale: 1.2,
        clear_color: [0.024, 0.027, 0.034, 1.0],
    };

    // 1. Default startup scene (first frame time + readback sanity check)
    let default_scene = Scene::default_startup();
    let t_first = Instant::now();
    let first_stats = ctx.render(&default_scene, &cam, opts);
    let first_frame_ms = t_first.elapsed().as_secs_f64() * 1000.0;
    let total_cold_ms = start.elapsed().as_secs_f64() * 1000.0;
    let rgba = ctx
        .readback_rgba()
        .map_err(|e| format!("readback failed: {e}"))?;
    let bg = [rgba[0] as i32, rgba[1] as i32, rgba[2] as i32];
    let non_bg_pixels = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| {
            (px[0] as i32 - bg[0]).abs()
                + (px[1] as i32 - bg[1]).abs()
                + (px[2] as i32 - bg[2]).abs()
                > 12
        })
        .count();
    println!(
        "Cold->1stFrm: {total_cold_ms:.1} ms (1st render: {first_frame_ms:.2} ms, {} tris, {} draws, bg=({},{},{}), {non_bg_pixels} lit px)",
        first_stats.triangles, first_stats.draw_calls, bg[0], bg[1], bg[2]
    );
    bench_scene(&mut ctx, "Default (cube)", &default_scene, &cam, opts, 60);

    // 2. ~10k triangles (10 spheres ~1k tris each)
    let scene_10k = build_stress_scene(10, 32, 16);
    bench_scene(&mut ctx, "~10k tris", &scene_10k, &cam, opts, 60);

    // 3. ~100k triangles (25 high-density spheres ~4k tris each)
    let scene_100k = build_stress_scene(25, 64, 32);
    bench_scene(&mut ctx, "~100k tris", &scene_100k, &cam, opts, 40);

    // 4. Undo snapshot speed test (CoW Arc cloning)
    let mut undo_scene = scene_100k.clone();
    let mut undo = anvil3d_core::UndoStack::new(64);
    let t_undo = Instant::now();
    for i in 0..20 {
        let _ = undo.transaction(&mut undo_scene, format!("Move {i}"), |s| {
            let first = s.objects.handles().next();
            if let Some(h) = first
                && let Some(o) = s.objects.get_mut(h)
            {
                o.transform.translation.x += 0.1;
            }
            Ok(())
        });
    }
    let undo_ms = t_undo.elapsed().as_secs_f64() * 1000.0;
    println!(
        "20x CoW Undo Tx on 100k scene: {undo_ms:.3} ms ({:.3} ms/tx) | RSS after: {:.1} MB",
        undo_ms / 20.0,
        process_rss_mb()
    );

    println!("=== Benchmark Complete ===");
    Ok(())
}

fn bench_scene(
    ctx: &mut HeadlessContext,
    label: &str,
    scene: &Scene,
    cam: &OrbitCamera,
    opts: RenderOptions,
    frames: usize,
) {
    // Warm up GPU pipeline, shader compilation & mesh uploads.
    let mut stats = ctx.render(scene, cam, opts);
    for _ in 0..4 {
        stats = ctx.render(scene, cam, opts);
    }
    let t0 = Instant::now();
    for _ in 0..frames {
        let _ = ctx.render(scene, cam, opts);
    }
    let total_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let avg_ms = total_ms / frames as f64;
    let fps = 1000.0 / avg_ms.max(0.0001);
    let rss = process_rss_mb();
    println!(
        "{label:15} | {:>7} tris | {:>3} draws | {:>6.2} ms/frm | {:>6.1} FPS | RSS {:>5.1} MB",
        stats.triangles, stats.draw_calls, avg_ms, fps, rss
    );
}

fn build_stress_scene(count: usize, segs: u32, rings: u32) -> Scene {
    let mut scene = Scene::empty("Bench");
    scene.add_light(anvil3d_core::LightKind::Sun, Vec3::new(5.0, -5.0, 8.0));
    let shared_mesh = scene.meshes.insert(MeshData::uv_sphere(0.65, segs, rings));
    let side = (count as f32).sqrt().ceil() as usize;
    for i in 0..count {
        let x = ((i % side) as f32 - side as f32 * 0.5) * 1.8;
        let y = ((i / side) as f32 - side as f32 * 0.5) * 1.8;
        let obj = scene.objects.insert(Object {
            name: format!("Sphere.{i:03}"),
            parent: None,
            collection: scene.default_collection,
            transform: Transform::from_translation(Vec3::new(x, y, 0.7)),
            visible: true,
            locked: false,
            kind: ObjectKind::Mesh {
                mesh: shared_mesh,
                material: scene.default_material,
            },
            tags: Vec::new(),
        });
        if i == 0 {
            scene.selection.insert(obj);
            scene.active_object = Some(obj);
        }
    }
    // Keep unused import warning away cleanly.
    let _ = PrimitiveKind::Cube;
    scene
}
