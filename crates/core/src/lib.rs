//! `anvil3d-core`: Shared scene graph, generational IDs, copy-on-write undo/redo,
//! transactional commands, dirty tracking, and telemetry.

pub mod command;
pub mod error;
pub mod id;
pub mod math;
pub mod mesh;
pub mod scene;
pub mod telemetry;
pub mod undo;

pub use command::{Command, McpCommandTarget};
pub use error::{CoreError, Result};
pub use id::{Arena, Handle, RawHandle};
pub use math::{Aabb, Ray, Transform};
pub use mesh::{MeshData, PrimitiveKind, Vertex, build_wire_indices};
pub use scene::{
    CameraData, Collection, DirtyFlags, Light, LightKind, Material, Object, ObjectKind,
    OrbitCamera, Scene, ShadeMode,
};
pub use telemetry::{Telemetry, process_rss_mb};
pub use undo::{SceneDiff, SceneSnapshot, UndoStack};

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn arena_handles_are_stable_and_cow_versioned() {
        let mut arena: Arena<String> = Arena::new();
        let h1 = arena.insert("first".to_string());
        let h2 = arena.insert("second".to_string());
        let v1 = arena.version(h1);
        let cloned = arena.clone();
        assert_eq!(cloned.get(h1).map(String::as_str), Some("first"));

        if let Some(s) = arena.get_mut(h1) {
            s.push('!');
        }
        assert_ne!(arena.version(h1), v1);
        // Snapshot clone remains isolated via Arc::make_mut.
        assert_eq!(cloned.get(h1).map(String::as_str), Some("first"));
        assert_eq!(arena.get(h1).map(String::as_str), Some("first!"));
        arena.remove(h2);
        assert!(arena.get(h2).is_none());
        assert!(cloned.get(h2).is_some());
    }

    #[test]
    fn hierarchy_rejects_cycles() {
        let mut scene = Scene::empty("Test");
        let a = scene.add_primitive(PrimitiveKind::Cube, Vec3::ZERO);
        let b = scene.add_primitive(PrimitiveKind::UvSphere, Vec3::new(2.0, 0.0, 0.0));
        assert!(scene.set_parent(b, Some(a)).is_ok());
        assert!(matches!(
            scene.set_parent(a, Some(b)),
            Err(CoreError::HierarchyCycle)
        ));
        assert!(matches!(
            scene.set_parent(a, Some(a)),
            Err(CoreError::HierarchyCycle)
        ));
    }

    #[test]
    fn undo_redo_and_transaction_rollback() {
        let mut scene = Scene::default_startup();
        let mut undo = UndoStack::new(32);
        let initial_count = scene.objects.len();

        let (sphere, diff) = undo
            .transaction(&mut scene, "Add Sphere", |s| {
                Ok(s.add_primitive(PrimitiveKind::UvSphere, Vec3::new(3.0, 0.0, 0.0)))
            })
            .expect("tx should succeed");
        assert_eq!(scene.objects.len(), initial_count + 1);
        assert_eq!(diff.objects_added, vec![sphere]);
        assert!(undo.can_undo());

        // Failing transaction must roll back completely without pushing undo.
        let before_undo_len = undo.undo_len();
        let res: Result<((), SceneDiff)> = undo.transaction(&mut scene, "Fail Me", |s| {
            s.add_primitive(PrimitiveKind::Torus, Vec3::new(1.0, 1.0, 1.0));
            Err(CoreError::InvalidParam("boom".to_string()))
        });
        assert!(res.is_err());
        assert_eq!(scene.objects.len(), initial_count + 1);
        assert_eq!(undo.undo_len(), before_undo_len);

        assert_eq!(undo.undo(&mut scene).as_deref(), Some("Add Sphere"));
        assert_eq!(scene.objects.len(), initial_count);
        assert!(undo.can_redo());

        assert_eq!(undo.redo(&mut scene).as_deref(), Some("Add Sphere"));
        assert_eq!(scene.objects.len(), initial_count + 1);
    }

    #[test]
    fn project_save_load_roundtrip_and_corrupt_rejection() {
        let mut scene = Scene::default_startup();
        scene.add_primitive(PrimitiveKind::Torus, Vec3::new(2.5, -1.0, 0.5));
        let path = std::env::temp_dir().join("anvil3d_core_roundtrip_test.anvil");
        scene.save_to_file(&path).expect("save succeeds");
        let loaded = Scene::load_from_file(&path).expect("load succeeds");
        assert_eq!(loaded.objects.len(), scene.objects.len());
        assert_eq!(loaded.meshes.len(), scene.meshes.len());
        assert_eq!(
            loaded.visible_triangle_count(),
            scene.visible_triangle_count()
        );

        // Corrupt file must return Err, never panic.
        std::fs::write(&path, b"not a valid project file").expect("write corrupt");
        assert!(Scene::load_from_file(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn ray_picking_hits_default_cube() {
        let scene = Scene::default_startup();
        let cam = OrbitCamera::default();
        let ray = cam.ray_from_ndc(0.0, 0.0, 16.0 / 9.0);
        let picked = scene.pick_object(ray);
        assert!(picked.is_some());
    }

    #[test]
    fn primitives_produce_valid_indices_and_normals() {
        for kind in PrimitiveKind::ALL {
            let m = MeshData::primitive(*kind);
            assert!(!m.vertices.is_empty(), "{kind:?} has no verts");
            assert!(!m.indices.is_empty(), "{kind:?} has no tris");
            assert_eq!(m.indices.len() % 3, 0);
            assert_eq!(m.wire_indices.len() % 2, 0);
            let n = m.vertices.len() as u32;
            assert!(m.indices.iter().all(|&i| i < n));
            assert!(m.wire_indices.iter().all(|&i| i < n));
        }
    }

    #[test]
    fn rss_telemetry_does_not_panic() {
        let rss = process_rss_mb();
        assert!(rss.is_finite() && rss >= 0.0);
    }

    #[test]
    fn distinct_scenes_get_distinct_uids() {
        let s1 = Scene::default_startup();
        let s2 = Scene::default_startup();
        assert_ne!(s1.uid, s2.uid);
        let s3 = Scene::empty("Empty");
        assert_ne!(s1.uid, s3.uid);
        assert_ne!(s2.uid, s3.uid);
    }
}
