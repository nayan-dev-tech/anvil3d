//! Shared triangle mesh representation and built-in primitive generators.

use crate::math::Aabb;
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::f32::consts::{PI, TAU};

/// Interleaved GPU-ready vertex layout (48 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable, Serialize, Deserialize)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

impl Vertex {
    pub const fn new(position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> Self {
        Self {
            position,
            normal,
            uv,
            color: [1.0, 1.0, 1.0, 1.0],
        }
    }
}

/// Built-in mesh primitive types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrimitiveKind {
    Cube,
    Plane,
    UvSphere,
    Cylinder,
    Cone,
    Torus,
}

impl PrimitiveKind {
    pub const ALL: &'static [Self] = &[
        Self::Cube,
        Self::Plane,
        Self::UvSphere,
        Self::Cylinder,
        Self::Cone,
        Self::Torus,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Cube => "Cube",
            Self::Plane => "Plane",
            Self::UvSphere => "UV Sphere",
            Self::Cylinder => "Cylinder",
            Self::Cone => "Cone",
            Self::Torus => "Torus",
        }
    }
}

/// Copy-on-write mesh buffer stored inside `Arena<MeshData>` as `Arc<MeshData>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshData {
    pub name: String,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// Unique undirected wireframe edge index pairs (computed lazily or on build).
    /// Allows crisp wireframe rendering on downlevel GPUs (OpenGL 4.0 / GLES 3.0)
    /// without requiring `POLYGON_MODE_LINE`.
    pub wire_indices: Vec<u32>,
    pub aabb: Aabb,
}

impl MeshData {
    pub fn new(name: impl Into<String>, vertices: Vec<Vertex>, indices: Vec<u32>) -> Self {
        let aabb = Aabb::from_points(vertices.iter().map(|v| Vec3::from_array(v.position)));
        let wire_indices = build_wire_indices(&indices);
        Self {
            name: name.into(),
            vertices,
            indices,
            wire_indices,
            aabb,
        }
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    pub fn estimated_bytes(&self) -> usize {
        self.vertices.len() * std::mem::size_of::<Vertex>()
            + self.indices.len() * std::mem::size_of::<u32>()
            + self.wire_indices.len() * std::mem::size_of::<u32>()
    }

    pub fn recompute_aabb(&mut self) {
        self.aabb = Aabb::from_points(self.vertices.iter().map(|v| Vec3::from_array(v.position)));
    }

    pub fn primitive(kind: PrimitiveKind) -> Self {
        match kind {
            PrimitiveKind::Cube => Self::cube(2.0),
            PrimitiveKind::Plane => Self::plane(4.0, 4.0, 1),
            PrimitiveKind::UvSphere => Self::uv_sphere(1.0, 32, 16),
            PrimitiveKind::Cylinder => Self::cylinder(1.0, 2.0, 32),
            PrimitiveKind::Cone => Self::cone(1.0, 2.0, 32),
            PrimitiveKind::Torus => Self::torus(1.0, 0.35, 36, 18),
        }
    }

    /// Generates a Z-up unit-centered cube with hard face normals and clean UVs.
    pub fn cube(size: f32) -> Self {
        let h = size * 0.5;
        let faces: [([Vec3; 4], Vec3); 6] = [
            // +X
            (
                [
                    Vec3::new(h, -h, -h),
                    Vec3::new(h, h, -h),
                    Vec3::new(h, h, h),
                    Vec3::new(h, -h, h),
                ],
                Vec3::X,
            ),
            // -X
            (
                [
                    Vec3::new(-h, h, -h),
                    Vec3::new(-h, -h, -h),
                    Vec3::new(-h, -h, h),
                    Vec3::new(-h, h, h),
                ],
                Vec3::NEG_X,
            ),
            // +Y
            (
                [
                    Vec3::new(h, h, -h),
                    Vec3::new(-h, h, -h),
                    Vec3::new(-h, h, h),
                    Vec3::new(h, h, h),
                ],
                Vec3::Y,
            ),
            // -Y
            (
                [
                    Vec3::new(-h, -h, -h),
                    Vec3::new(h, -h, -h),
                    Vec3::new(h, -h, h),
                    Vec3::new(-h, -h, h),
                ],
                Vec3::NEG_Y,
            ),
            // +Z (top)
            (
                [
                    Vec3::new(-h, -h, h),
                    Vec3::new(h, -h, h),
                    Vec3::new(h, h, h),
                    Vec3::new(-h, h, h),
                ],
                Vec3::Z,
            ),
            // -Z (bottom)
            (
                [
                    Vec3::new(-h, h, -h),
                    Vec3::new(h, h, -h),
                    Vec3::new(h, -h, -h),
                    Vec3::new(-h, -h, -h),
                ],
                Vec3::NEG_Z,
            ),
        ];

        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut vertices = Vec::with_capacity(24);
        let mut indices = Vec::with_capacity(36);
        let mut wire_indices = Vec::with_capacity(48);

        for (corners, n) in faces {
            let base = vertices.len() as u32;
            for (c, uv) in corners.into_iter().zip(uvs) {
                vertices.push(Vertex::new(c.to_array(), n.to_array(), uv));
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            wire_indices.extend_from_slice(&[
                base,
                base + 1,
                base + 1,
                base + 2,
                base + 2,
                base + 3,
                base + 3,
                base,
            ]);
        }

        let aabb = Aabb::from_points(vertices.iter().map(|v| Vec3::from_array(v.position)));
        Self {
            name: "Cube".to_string(),
            vertices,
            indices,
            wire_indices,
            aabb,
        }
    }

    /// Generates a subdivided XY ground plane (normal +Z).
    pub fn plane(width: f32, depth: f32, subdivisions: u32) -> Self {
        let segs = subdivisions.max(1);
        let hw = width * 0.5;
        let hd = depth * 0.5;
        let mut vertices = Vec::with_capacity(((segs + 1) * (segs + 1)) as usize);
        let mut indices = Vec::with_capacity((segs * segs * 6) as usize);

        for iy in 0..=segs {
            let v = iy as f32 / segs as f32;
            let y = -hd + v * depth;
            for ix in 0..=segs {
                let u = ix as f32 / segs as f32;
                let x = -hw + u * width;
                vertices.push(Vertex::new([x, y, 0.0], [0.0, 0.0, 1.0], [u, v]));
            }
        }
        let stride = segs + 1;
        for iy in 0..segs {
            for ix in 0..segs {
                let i0 = iy * stride + ix;
                let i1 = i0 + 1;
                let i2 = i0 + stride + 1;
                let i3 = i0 + stride;
                indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
            }
        }
        Self::new("Plane", vertices, indices)
    }

    /// Generates a Z-up UV sphere.
    pub fn uv_sphere(radius: f32, segments: u32, rings: u32) -> Self {
        let segs = segments.max(6);
        let rgs = rings.max(4);
        let mut vertices = Vec::with_capacity(((segs + 1) * (rgs + 1)) as usize);
        let mut indices = Vec::with_capacity((segs * rgs * 6) as usize);

        for ir in 0..=rgs {
            let v = ir as f32 / rgs as f32;
            let theta = v * PI; // 0 = +Z pole, PI = -Z pole
            let sin_t = theta.sin();
            let cos_t = theta.cos();
            for is in 0..=segs {
                let u = is as f32 / segs as f32;
                let phi = u * TAU;
                let n = Vec3::new(sin_t * phi.cos(), sin_t * phi.sin(), cos_t);
                let p = n * radius;
                vertices.push(Vertex::new(p.to_array(), n.to_array(), [u, 1.0 - v]));
            }
        }
        let stride = segs + 1;
        for ir in 0..rgs {
            for is in 0..segs {
                let a = ir * stride + is;
                let b = a + stride;
                let c = b + 1;
                let d = a + 1;
                if ir > 0 {
                    indices.extend_from_slice(&[a, b, d]);
                }
                if ir + 1 < rgs {
                    indices.extend_from_slice(&[b, c, d]);
                }
            }
        }
        Self::new("UV Sphere", vertices, indices)
    }

    /// Generates a capped Z-up cylinder.
    pub fn cylinder(radius: f32, height: f32, segments: u32) -> Self {
        let segs = segments.max(6);
        let hz = height * 0.5;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        // Side wall
        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let phi = u * TAU;
            let (sin_p, cos_p) = phi.sin_cos();
            let n = [cos_p, sin_p, 0.0];
            vertices.push(Vertex::new(
                [radius * cos_p, radius * sin_p, -hz],
                n,
                [u, 0.0],
            ));
            vertices.push(Vertex::new(
                [radius * cos_p, radius * sin_p, hz],
                n,
                [u, 1.0],
            ));
        }
        for i in 0..segs {
            let b = i * 2;
            indices.extend_from_slice(&[b, b + 2, b + 3, b, b + 3, b + 1]);
        }

        // Top cap (+Z)
        let top_center = vertices.len() as u32;
        vertices.push(Vertex::new([0.0, 0.0, hz], [0.0, 0.0, 1.0], [0.5, 0.5]));
        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let (s, c) = (u * TAU).sin_cos();
            vertices.push(Vertex::new(
                [radius * c, radius * s, hz],
                [0.0, 0.0, 1.0],
                [0.5 + 0.5 * c, 0.5 + 0.5 * s],
            ));
        }
        for i in 0..segs {
            indices.extend_from_slice(&[top_center, top_center + 1 + i, top_center + 2 + i]);
        }

        // Bottom cap (-Z)
        let bot_center = vertices.len() as u32;
        vertices.push(Vertex::new([0.0, 0.0, -hz], [0.0, 0.0, -1.0], [0.5, 0.5]));
        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let (s, c) = (u * TAU).sin_cos();
            vertices.push(Vertex::new(
                [radius * c, radius * s, -hz],
                [0.0, 0.0, -1.0],
                [0.5 + 0.5 * c, 0.5 - 0.5 * s],
            ));
        }
        for i in 0..segs {
            indices.extend_from_slice(&[bot_center, bot_center + 2 + i, bot_center + 1 + i]);
        }

        Self::new("Cylinder", vertices, indices)
    }

    /// Generates a capped Z-up cone.
    pub fn cone(radius: f32, height: f32, segments: u32) -> Self {
        let segs = segments.max(6);
        let hz = height * 0.5;
        let slope = radius / height.max(1e-4);
        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let (s, c) = (u * TAU).sin_cos();
            let n = Vec3::new(c, s, slope).normalize();
            vertices.push(Vertex::new(
                [radius * c, radius * s, -hz],
                n.to_array(),
                [u, 0.0],
            ));
            vertices.push(Vertex::new([0.0, 0.0, hz], n.to_array(), [u, 1.0]));
        }
        for i in 0..segs {
            let b = i * 2;
            indices.extend_from_slice(&[b, b + 2, b + 1]);
        }

        let bot_center = vertices.len() as u32;
        vertices.push(Vertex::new([0.0, 0.0, -hz], [0.0, 0.0, -1.0], [0.5, 0.5]));
        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let (s, c) = (u * TAU).sin_cos();
            vertices.push(Vertex::new(
                [radius * c, radius * s, -hz],
                [0.0, 0.0, -1.0],
                [0.5 + 0.5 * c, 0.5 - 0.5 * s],
            ));
        }
        for i in 0..segs {
            indices.extend_from_slice(&[bot_center, bot_center + 2 + i, bot_center + 1 + i]);
        }

        Self::new("Cone", vertices, indices)
    }

    /// Generates a Z-up torus around the Z axis.
    pub fn torus(major_radius: f32, minor_radius: f32, major_segs: u32, minor_segs: u32) -> Self {
        let ma = major_segs.max(8);
        let mi = minor_segs.max(6);
        let mut vertices = Vec::with_capacity(((ma + 1) * (mi + 1)) as usize);
        let mut indices = Vec::with_capacity((ma * mi * 6) as usize);

        for i in 0..=ma {
            let u = i as f32 / ma as f32;
            let (sin_u, cos_u) = (u * TAU).sin_cos();
            let ring_center = Vec3::new(major_radius * cos_u, major_radius * sin_u, 0.0);
            for j in 0..=mi {
                let v = j as f32 / mi as f32;
                let (sin_v, cos_v) = (v * TAU).sin_cos();
                let n = Vec3::new(cos_u * cos_v, sin_u * cos_v, sin_v).normalize();
                let p = ring_center + n * minor_radius;
                vertices.push(Vertex::new(
                    p.to_array(),
                    n.to_array(),
                    Vec2::new(u, v).to_array(),
                ));
            }
        }
        let stride = mi + 1;
        for i in 0..ma {
            for j in 0..mi {
                let a = i * stride + j;
                let b = a + stride;
                let c = b + 1;
                let d = a + 1;
                indices.extend_from_slice(&[a, b, d, b, c, d]);
            }
        }

        Self::new("Torus", vertices, indices)
    }
}

/// Builds deduplicated triangle edge line pairs for universal wireframe rendering.
pub fn build_wire_indices(tri_indices: &[u32]) -> Vec<u32> {
    let mut seen: HashSet<(u32, u32)> = HashSet::with_capacity(tri_indices.len());
    let mut out = Vec::with_capacity(tri_indices.len() * 2);
    for tri in tri_indices.as_chunks::<3>().0 {
        let edges = [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])];
        for (a, b) in edges {
            let key = if a < b { (a, b) } else { (b, a) };
            if seen.insert(key) {
                out.push(a);
                out.push(b);
            }
        }
    }
    out
}
