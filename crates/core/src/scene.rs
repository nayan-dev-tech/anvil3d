//! Core scene graph, materials, lights, cameras, collections, dirty tracking, and `.anvil` I/O.

use crate::error::{CoreError, Result};
use crate::id::{Arena, Handle};
use crate::math::{Aabb, Ray, Transform};
use crate::mesh::{MeshData, PrimitiveKind};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_SCENE_UID: AtomicU64 = AtomicU64::new(1);

fn fresh_scene_uid() -> u64 {
    NEXT_SCENE_UID.fetch_add(1, Ordering::Relaxed)
}

/// Magic header bytes for native `.anvil` project files.
pub const PROJECT_MAGIC: &[u8; 8] = b"ANVIL3D\0";
pub const PROJECT_FORMAT_VERSION: u32 = 1;
const MAX_PROJECT_JSON_BYTES: u64 = 256 * 1024 * 1024; // 256 MiB safety cap

/// Bitflags describing which subsystems need refreshing after a scene edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DirtyFlags(pub u32);

impl DirtyFlags {
    pub const NONE: Self = Self(0);
    pub const TRANSFORM: Self = Self(1 << 0);
    pub const GEOMETRY: Self = Self(1 << 1);
    pub const TOPOLOGY: Self = Self(1 << 2);
    pub const MATERIAL: Self = Self(1 << 3);
    pub const TEXTURE_TILES: Self = Self(1 << 4);
    pub const SKIN: Self = Self(1 << 5);
    pub const CAMERA: Self = Self(1 << 6);
    pub const SELECTION: Self = Self(1 << 7);
    pub const UI_ONLY: Self = Self(1 << 8);
    pub const ALL: Self = Self(0x1FF);

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub fn clear(&mut self) {
        self.0 = 0;
    }
}

/// Principled-style PBR material parameters (textures attach in Milestone 5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emission: [f32; 3],
    pub double_sided: bool,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: "Material".to_string(),
            base_color: [0.78, 0.78, 0.80, 1.0],
            metallic: 0.0,
            roughness: 0.45,
            emission: [0.0, 0.0, 0.0],
            double_sided: false,
        }
    }
}

/// Viewport / scene shading display mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ShadeMode {
    Solid,
    #[default]
    RenderedPbr,
    Clay,
    FaceOrientation,
    Wireframe,
    UvDiag,
}

impl ShadeMode {
    pub const ALL: &'static [Self] = &[
        Self::Solid,
        Self::RenderedPbr,
        Self::Clay,
        Self::FaceOrientation,
        Self::Wireframe,
        Self::UvDiag,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::RenderedPbr => "PBR",
            Self::Clay => "Clay",
            Self::FaceOrientation => "Face Orient",
            Self::Wireframe => "Wireframe",
            Self::UvDiag => "UV Diag",
        }
    }

    pub fn shader_id(self) -> u32 {
        match self {
            Self::Solid => 0,
            Self::RenderedPbr => 1,
            Self::Clay => 2,
            Self::FaceOrientation => 3,
            Self::Wireframe => 4,
            Self::UvDiag => 5,
        }
    }
}

/// Light types supported in the scene graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightKind {
    Sun,
    Point,
    Spot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub kind: LightKind,
    pub color: [f32; 3],
    pub intensity: f32,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            kind: LightKind::Sun,
            color: [1.0, 0.96, 0.90],
            intensity: 2.6,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraData {
    pub fov_degrees: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for CameraData {
    fn default() -> Self {
        Self {
            fov_degrees: 45.0,
            near: 0.05,
            far: 500.0,
        }
    }
}

/// Interactive Z-up orbit camera driving the 3D viewport.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OrbitCamera {
    pub target: Vec3,
    /// Azimuth around Z axis (radians).
    pub yaw: f32,
    /// Elevation from XY plane (radians, clamped to avoid gimbal lock).
    pub pitch: f32,
    pub distance: f32,
    pub fov_degrees: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: Vec3::new(0.0, 0.0, 0.0),
            yaw: 0.72,
            pitch: 0.48,
            distance: 7.2,
            fov_degrees: 45.0,
            near: 0.05,
            far: 500.0,
        }
    }
}

impl OrbitCamera {
    pub fn eye(&self) -> Vec3 {
        let (sin_p, cos_p) = self.pitch.sin_cos();
        let (sin_y, cos_y) = self.yaw.sin_cos();
        let dir = Vec3::new(cos_p * cos_y, cos_p * sin_y, sin_p);
        self.target + dir * self.distance.max(0.1)
    }

    pub fn forward(&self) -> Vec3 {
        (self.target - self.eye()).normalize_or(Vec3::NEG_X)
    }

    pub fn right(&self) -> Vec3 {
        self.forward().cross(Vec3::Z).normalize_or(Vec3::Y)
    }

    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward()).normalize_or(Vec3::Z)
    }

    pub fn view_matrix(&self) -> Mat4 {
        crate::math::rh_look_at(self.eye(), self.target, Vec3::Z)
    }

    pub fn proj_matrix(&self, aspect: f32) -> Mat4 {
        let a = aspect.max(0.05);
        crate::math::rh_perspective_zo(self.fov_degrees.to_radians(), a, self.near, self.far)
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.proj_matrix(aspect) * self.view_matrix()
    }

    pub fn orbit(&mut self, delta_yaw: f32, delta_pitch: f32) {
        self.yaw += delta_yaw;
        let limit = std::f32::consts::FRAC_PI_2 - 0.02;
        self.pitch = (self.pitch + delta_pitch).clamp(-limit, limit);
    }

    pub fn pan(&mut self, delta_right: f32, delta_up: f32) {
        let scale = self.distance * 0.0016;
        self.target += self.right() * (-delta_right * scale) + self.up() * (delta_up * scale);
    }

    pub fn zoom(&mut self, wheel_delta: f32) {
        let factor = (1.0 - wheel_delta * 0.12).clamp(0.5, 1.8);
        self.distance = (self.distance * factor).clamp(0.25, 250.0);
    }

    pub fn focus_aabb(&mut self, aabb: Aabb) {
        self.target = aabb.center();
        let radius = aabb.radius().max(0.5);
        self.distance = (radius * 2.8).clamp(0.8, 200.0);
    }

    /// Generates a world-space ray from normalized device coordinates `[-1, 1]`.
    pub fn ray_from_ndc(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> Ray {
        let inv_vp = self.view_proj(aspect).inverse();
        let near_p = inv_vp.project_point3(Vec3::new(ndc_x, ndc_y, 0.0));
        let far_p = inv_vp.project_point3(Vec3::new(ndc_x, ndc_y, 1.0));
        Ray::new(near_p, far_p - near_p)
    }
}

/// Discriminated object payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ObjectKind {
    Mesh {
        mesh: Handle<MeshData>,
        material: Handle<Material>,
    },
    Light(Light),
    Camera(CameraData),
    Empty,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub name: String,
    pub visible: bool,
    pub parent: Option<Handle<Collection>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub name: String,
    pub parent: Option<Handle<Object>>,
    pub collection: Handle<Collection>,
    pub transform: Transform,
    pub visible: bool,
    pub locked: bool,
    pub kind: ObjectKind,
    pub tags: Vec<String>,
}

/// Single shared source-of-truth scene graph.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    /// Ephemeral unique runtime ID distinguishing separate scenes for GPU cache invalidation.
    #[serde(skip, default = "fresh_scene_uid")]
    pub uid: u64,
    pub name: String,
    pub objects: Arena<Object>,
    pub meshes: Arena<MeshData>,
    pub materials: Arena<Material>,
    pub collections: Arena<Collection>,
    pub default_collection: Handle<Collection>,
    pub default_material: Handle<Material>,
    pub selection: BTreeSet<Handle<Object>>,
    pub active_object: Option<Handle<Object>>,
    pub ambient_sky: [f32; 3],
    pub ambient_ground: [f32; 3],
    #[serde(skip)]
    pub dirty: DirtyFlags,
}

impl Scene {
    pub fn empty(name: impl Into<String>) -> Self {
        let mut collections = Arena::new();
        let default_collection = collections.insert(Collection {
            name: "Scene Collection".to_string(),
            visible: true,
            parent: None,
        });
        let mut materials = Arena::new();
        let default_material = materials.insert(Material {
            name: "Default Clay".to_string(),
            base_color: [0.76, 0.77, 0.80, 1.0],
            metallic: 0.05,
            roughness: 0.42,
            emission: [0.0, 0.0, 0.0],
            double_sided: false,
        });
        Self {
            uid: fresh_scene_uid(),
            name: name.into(),
            objects: Arena::new(),
            meshes: Arena::new(),
            materials,
            collections,
            default_collection,
            default_material,
            selection: BTreeSet::new(),
            active_object: None,
            ambient_sky: [0.22, 0.27, 0.36],
            ambient_ground: [0.09, 0.08, 0.07],
            dirty: DirtyFlags::ALL,
        }
    }

    /// Creates the default startup scene: one subtle cube, ground reference not needed (grid handles it),
    /// one sun light, and one camera object.
    pub fn default_startup() -> Self {
        let mut scene = Self::empty("Untitled");

        let cube_mat = scene.materials.insert(Material {
            name: "Anvil Default".to_string(),
            base_color: [0.78, 0.80, 0.84, 1.0],
            metallic: 0.12,
            roughness: 0.38,
            emission: [0.0, 0.0, 0.0],
            double_sided: false,
        });
        let cube_mesh = scene.meshes.insert(MeshData::cube(2.0));
        let cube_obj = scene.objects.insert(Object {
            name: "Cube".to_string(),
            parent: None,
            collection: scene.default_collection,
            transform: Transform::from_translation(Vec3::new(0.0, 0.0, 1.0)),
            visible: true,
            locked: false,
            kind: ObjectKind::Mesh {
                mesh: cube_mesh,
                material: cube_mat,
            },
            tags: Vec::new(),
        });

        let mut sun_tf = Transform::from_translation(Vec3::new(4.0, -4.0, 6.0));
        sun_tf.set_euler_degrees(Vec3::new(38.0, 18.0, 32.0));
        scene.objects.insert(Object {
            name: "Sun".to_string(),
            parent: None,
            collection: scene.default_collection,
            transform: sun_tf,
            visible: true,
            locked: false,
            kind: ObjectKind::Light(Light::default()),
            tags: Vec::new(),
        });

        let mut cam_tf = Transform::from_translation(Vec3::new(5.5, -4.8, 3.8));
        cam_tf.set_euler_degrees(Vec3::new(62.0, 0.0, 48.0));
        scene.objects.insert(Object {
            name: "Camera".to_string(),
            parent: None,
            collection: scene.default_collection,
            transform: cam_tf,
            visible: true,
            locked: false,
            kind: ObjectKind::Camera(CameraData::default()),
            tags: Vec::new(),
        });

        scene.selection.insert(cube_obj);
        scene.active_object = Some(cube_obj);
        scene.dirty = DirtyFlags::ALL;
        scene
    }

    pub fn unique_object_name(&self, base: &str) -> String {
        let exists = |candidate: &str| self.objects.iter().any(|(_, o)| o.name == candidate);
        if !exists(base) {
            return base.to_string();
        }
        for i in 1..10_000 {
            let candidate = format!("{base}.{i:03}");
            if !exists(&candidate) {
                return candidate;
            }
        }
        format!("{base}.copy")
    }

    /// Adds a mesh primitive object and selects it.
    pub fn add_primitive(&mut self, kind: PrimitiveKind, location: Vec3) -> Handle<Object> {
        let base_name = kind.display_name();
        let name = self.unique_object_name(base_name);
        let mesh = self.meshes.insert(MeshData::primitive(kind));
        let mat = self.default_material;
        let obj = self.objects.insert(Object {
            name,
            parent: None,
            collection: self.default_collection,
            transform: Transform::from_translation(location),
            visible: true,
            locked: false,
            kind: ObjectKind::Mesh {
                mesh,
                material: mat,
            },
            tags: Vec::new(),
        });
        self.selection.clear();
        self.selection.insert(obj);
        self.active_object = Some(obj);
        self.dirty
            .insert(DirtyFlags::TOPOLOGY.union(DirtyFlags::SELECTION));
        obj
    }

    /// Adds a light object and selects it.
    pub fn add_light(&mut self, kind: LightKind, location: Vec3) -> Handle<Object> {
        let base = match kind {
            LightKind::Sun => "Sun",
            LightKind::Point => "Point Light",
            LightKind::Spot => "Spot Light",
        };
        let name = self.unique_object_name(base);
        let obj = self.objects.insert(Object {
            name,
            parent: None,
            collection: self.default_collection,
            transform: Transform::from_translation(location),
            visible: true,
            locked: false,
            kind: ObjectKind::Light(Light {
                kind,
                ..Light::default()
            }),
            tags: Vec::new(),
        });
        self.selection.clear();
        self.selection.insert(obj);
        self.active_object = Some(obj);
        self.dirty
            .insert(DirtyFlags::TOPOLOGY.union(DirtyFlags::SELECTION));
        obj
    }

    /// Computes world transform matrix safely (protects against corrupt parent cycles).
    pub fn world_matrix(&self, handle: Handle<Object>) -> Mat4 {
        let mut chain = smallvec::SmallVec::<[Mat4; 8]>::new();
        let mut current = Some(handle);
        let mut hops = 0usize;
        while let Some(id) = current {
            if hops >= 64 {
                break;
            }
            let Some(obj) = self.objects.get(id) else {
                break;
            };
            chain.push(obj.transform.to_matrix());
            current = obj.parent;
            hops += 1;
        }
        let mut mat = Mat4::IDENTITY;
        for local in chain.into_iter().rev() {
            mat *= local;
        }
        mat
    }

    /// Sets an object's parent, rejecting self-parenting and ancestor cycles.
    pub fn set_parent(
        &mut self,
        child: Handle<Object>,
        new_parent: Option<Handle<Object>>,
    ) -> Result<()> {
        if !self.objects.contains(child) {
            return Err(CoreError::ObjectNotFound(child.to_string()));
        }
        if let Some(p) = new_parent {
            if !self.objects.contains(p) {
                return Err(CoreError::ObjectNotFound(p.to_string()));
            }
            let mut cursor = Some(p);
            let mut hops = 0usize;
            while let Some(id) = cursor {
                if id == child || hops >= 128 {
                    return Err(CoreError::HierarchyCycle);
                }
                cursor = self.objects.get(id).and_then(|o| o.parent);
                hops += 1;
            }
        }
        if let Some(obj) = self.objects.get_mut(child) {
            obj.parent = new_parent;
        }
        self.dirty.insert(DirtyFlags::TRANSFORM);
        Ok(())
    }

    pub fn is_effectively_visible(&self, handle: Handle<Object>) -> bool {
        let Some(obj) = self.objects.get(handle) else {
            return false;
        };
        if !obj.visible {
            return false;
        }
        let mut col = Some(obj.collection);
        let mut hops = 0usize;
        while let Some(cid) = col {
            if hops >= 64 {
                break;
            }
            let Some(c) = self.collections.get(cid) else {
                break;
            };
            if !c.visible {
                return false;
            }
            col = c.parent;
            hops += 1;
        }
        true
    }

    /// Returns the world-space sun direction pointing TOWARDS the light.
    pub fn primary_sun(&self) -> (Vec3, [f32; 3], f32) {
        for (id, obj) in self.objects.iter() {
            if !self.is_effectively_visible(id) {
                continue;
            }
            if let ObjectKind::Light(light) = &obj.kind
                && light.kind == LightKind::Sun
            {
                let world = self.world_matrix(id);
                let dir = world
                    .transform_vector3(Vec3::Z)
                    .normalize_or(Vec3::new(0.45, -0.55, 0.70).normalize());
                return (dir, light.color, light.intensity);
            }
        }
        (
            Vec3::new(0.45, -0.55, 0.70).normalize(),
            [1.0, 0.96, 0.90],
            2.2,
        )
    }

    /// Total triangle count across visible mesh objects.
    pub fn visible_triangle_count(&self) -> usize {
        self.objects
            .iter()
            .filter(|(id, _)| self.is_effectively_visible(*id))
            .filter_map(|(_, o)| match o.kind {
                ObjectKind::Mesh { mesh, .. } => {
                    self.meshes.get(mesh).map(MeshData::triangle_count)
                }
                _ => None,
            })
            .sum()
    }

    /// Computes combined world AABB of the current selection (or all visible meshes if none).
    pub fn focus_bounds(&self) -> Option<Aabb> {
        let mut points = Vec::new();
        let use_sel = !self.selection.is_empty();
        for (id, obj) in self.objects.iter() {
            if use_sel && !self.selection.contains(&id) {
                continue;
            }
            if !self.is_effectively_visible(id) {
                continue;
            }
            let world = self.world_matrix(id);
            match obj.kind {
                ObjectKind::Mesh { mesh, .. } => {
                    if let Some(m) = self.meshes.get(mesh) {
                        let wa = m.aabb.transform(world);
                        points.push(wa.min);
                        points.push(wa.max);
                    }
                }
                _ => {
                    let p = world.transform_point3(Vec3::ZERO);
                    points.push(p - Vec3::splat(0.5));
                    points.push(p + Vec3::splat(0.5));
                }
            }
        }
        if points.is_empty() {
            None
        } else {
            Some(Aabb::from_points(points))
        }
    }

    /// Picks the closest visible mesh object intersected by `ray` (coarse AABB hit).
    pub fn pick_object(&self, ray: Ray) -> Option<Handle<Object>> {
        let mut best: Option<(f32, Handle<Object>)> = None;
        for (id, obj) in self.objects.iter() {
            if !self.is_effectively_visible(id) || obj.locked {
                continue;
            }
            let ObjectKind::Mesh { mesh, .. } = obj.kind else {
                continue;
            };
            let Some(m) = self.meshes.get(mesh) else {
                continue;
            };
            let world_aabb = m.aabb.transform(self.world_matrix(id));
            if let Some(t) = world_aabb.intersect_ray(ray)
                && best.is_none_or(|(bt, _)| t < bt)
            {
                best = Some((t, id));
            }
        }
        best.map(|(_, id)| id)
    }

    /// Deletes the given objects, detaching any orphaned children, and removes unused selection entries.
    pub fn delete_objects(&mut self, targets: &[Handle<Object>]) {
        let target_set: BTreeSet<_> = targets.iter().copied().collect();
        for id in &target_set {
            self.objects.remove(*id);
            self.selection.remove(id);
            if self.active_object == Some(*id) {
                self.active_object = None;
            }
        }
        let child_ids: Vec<_> = self
            .objects
            .iter()
            .filter_map(|(id, o)| o.parent.filter(|p| target_set.contains(p)).map(|_| id))
            .collect();
        for cid in child_ids {
            if let Some(obj) = self.objects.get_mut(cid) {
                obj.parent = None;
            }
        }
        if self.active_object.is_none() {
            self.active_object = self.selection.iter().next().copied();
        }
        self.prune_unused_meshes();
        self.dirty
            .insert(DirtyFlags::TOPOLOGY.union(DirtyFlags::SELECTION));
    }

    /// Duplicates objects, sharing mesh & material handles (CoW instancing for low RAM).
    pub fn duplicate_objects(&mut self, targets: &[Handle<Object>]) -> Vec<Handle<Object>> {
        let mut created = Vec::new();
        for id in targets {
            let Some(orig) = self.objects.get(*id).cloned() else {
                continue;
            };
            let mut copy = orig;
            copy.name = self.unique_object_name(&copy.name);
            copy.transform.translation += Vec3::new(1.5, 0.0, 0.0);
            created.push(self.objects.insert(copy));
        }
        if !created.is_empty() {
            self.selection.clear();
            for id in &created {
                self.selection.insert(*id);
            }
            self.active_object = created.last().copied();
            self.dirty
                .insert(DirtyFlags::TOPOLOGY.union(DirtyFlags::SELECTION));
        }
        created
    }

    /// Removes mesh data-blocks no longer referenced by any object.
    pub fn prune_unused_meshes(&mut self) {
        let used: BTreeSet<_> = self
            .objects
            .iter()
            .filter_map(|(_, o)| match o.kind {
                ObjectKind::Mesh { mesh, .. } => Some(mesh),
                _ => None,
            })
            .collect();
        let dead: Vec<_> = self
            .meshes
            .handles()
            .filter(|h| !used.contains(h))
            .collect();
        for h in dead {
            self.meshes.remove(h);
        }
    }

    /// Saves the scene to a compact pure-Rust gzip+JSON `.anvil` file atomically.
    pub fn save_to_file(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let json = serde_json::to_vec(self)?;
        let tmp_path = path.with_extension("anvil.tmp");
        let file = std::fs::File::create(&tmp_path)?;
        let mut encoder = GzEncoder::new(file, Compression::fast());
        encoder.write_all(PROJECT_MAGIC)?;
        encoder.write_all(&PROJECT_FORMAT_VERSION.to_le_bytes())?;
        encoder.write_all(&(json.len() as u64).to_le_bytes())?;
        encoder.write_all(&json)?;
        encoder.finish()?;
        std::fs::rename(&tmp_path, path)?;
        Ok(())
    }

    /// Loads and validates a `.anvil` project file without panicking on corrupt data.
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self> {
        let file = std::fs::File::open(path.as_ref())?;
        let mut decoder = GzDecoder::new(file);

        let mut magic = [0u8; 8];
        decoder
            .read_exact(&mut magic)
            .map_err(|_| CoreError::InvalidProjectFile("missing ANVIL3D header".to_string()))?;
        if &magic != PROJECT_MAGIC {
            return Err(CoreError::InvalidProjectFile(
                "magic bytes mismatch".to_string(),
            ));
        }

        let mut ver_bytes = [0u8; 4];
        decoder
            .read_exact(&mut ver_bytes)
            .map_err(|_| CoreError::InvalidProjectFile("truncated version".to_string()))?;
        let version = u32::from_le_bytes(ver_bytes);
        if version == 0 || version > PROJECT_FORMAT_VERSION {
            return Err(CoreError::UnsupportedVersion {
                found: version,
                supported: PROJECT_FORMAT_VERSION,
            });
        }

        let mut len_bytes = [0u8; 8];
        decoder
            .read_exact(&mut len_bytes)
            .map_err(|_| CoreError::InvalidProjectFile("truncated payload length".to_string()))?;
        let expected_len = u64::from_le_bytes(len_bytes);
        if expected_len > MAX_PROJECT_JSON_BYTES {
            return Err(CoreError::InvalidProjectFile(
                "payload exceeds safety limit".to_string(),
            ));
        }

        let mut buf = Vec::new();
        decoder
            .take(MAX_PROJECT_JSON_BYTES + 1)
            .read_to_end(&mut buf)?;
        if buf.len() as u64 != expected_len {
            return Err(CoreError::InvalidProjectFile(
                "payload length mismatch".to_string(),
            ));
        }

        let mut scene: Scene = serde_json::from_slice(&buf)?;
        scene.uid = fresh_scene_uid();
        scene.dirty = DirtyFlags::ALL;
        Ok(scene)
    }

    /// Estimates memory held by mesh buffers (rough lower bound for telemetry).
    pub fn estimated_mesh_bytes(&self) -> usize {
        self.meshes.iter().map(|(_, m)| m.estimated_bytes()).sum()
    }

    /// Replaces a mesh handle with a new `Arc<MeshData>`, bumping version.
    pub fn replace_mesh(&mut self, handle: Handle<MeshData>, data: MeshData) -> Result<()> {
        if !self.meshes.replace(handle, Arc::new(data)) {
            return Err(CoreError::MeshNotFound(handle.to_string()));
        }
        self.dirty.insert(DirtyFlags::GEOMETRY);
        Ok(())
    }
}
