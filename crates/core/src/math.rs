//! Transforms, bounding boxes, and ray intersection helpers (Z-up right-handed).

use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Local TRS transform in right-handed Z-up world coordinates (matching Blender 4.2).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Self = Self {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    pub fn from_translation(translation: Vec3) -> Self {
        Self {
            translation,
            ..Self::IDENTITY
        }
    }

    pub fn from_trs(translation: Vec3, rotation: Quat, scale: Vec3) -> Self {
        Self {
            translation,
            rotation: rotation.normalize_or_identity(),
            scale,
        }
    }

    /// Returns Euler XYZ angles in degrees for UI display/editing.
    pub fn euler_degrees(&self) -> Vec3 {
        let (x, y, z) = self.rotation.to_euler(EulerRot::XYZ);
        Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees())
    }

    /// Sets rotation from Euler XYZ angles in degrees.
    pub fn set_euler_degrees(&mut self, degrees: Vec3) {
        self.rotation = Quat::from_euler(
            EulerRot::XYZ,
            degrees.x.to_radians(),
            degrees.y.to_radians(),
            degrees.z.to_radians(),
        )
        .normalize_or_identity();
    }

    pub fn to_matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(
            self.scale,
            self.rotation.normalize_or_identity(),
            self.translation,
        )
    }

    pub fn sanitize(&mut self) {
        if !self.translation.is_finite() {
            self.translation = Vec3::ZERO;
        }
        if !self.rotation.is_finite() || self.rotation.length_squared() < 1e-8 {
            self.rotation = Quat::IDENTITY;
        } else {
            self.rotation = self.rotation.normalize();
        }
        if !self.scale.is_finite() {
            self.scale = Vec3::ONE;
        }
    }
}

/// Axis-aligned bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub const ZERO: Self = Self {
        min: Vec3::ZERO,
        max: Vec3::ZERO,
    };

    pub fn from_points(points: impl IntoIterator<Item = Vec3>) -> Self {
        let mut iter = points.into_iter();
        let Some(first) = iter.next() else {
            return Self::ZERO;
        };
        let mut min = first;
        let mut max = first;
        for p in iter {
            min = min.min(p);
            max = max.max(p);
        }
        Self { min, max }
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }

    pub fn radius(&self) -> f32 {
        (self.size() * 0.5).length()
    }

    /// Returns the world-space AABB enclosing this local AABB transformed by `mat`.
    pub fn transform(&self, mat: Mat4) -> Self {
        let corners = [
            Vec3::new(self.min.x, self.min.y, self.min.z),
            Vec3::new(self.max.x, self.min.y, self.min.z),
            Vec3::new(self.min.x, self.max.y, self.min.z),
            Vec3::new(self.max.x, self.max.y, self.min.z),
            Vec3::new(self.min.x, self.min.y, self.max.z),
            Vec3::new(self.max.x, self.min.y, self.max.z),
            Vec3::new(self.min.x, self.max.y, self.max.z),
            Vec3::new(self.max.x, self.max.y, self.max.z),
        ];
        Self::from_points(corners.into_iter().map(|c| mat.transform_point3(c)))
    }

    /// Slab-method ray-AABB intersection returning distance `t >= 0` on hit.
    pub fn intersect_ray(&self, ray: Ray) -> Option<f32> {
        let mut t_min = 0.0_f32;
        let mut t_max = f32::INFINITY;

        for axis in 0..3 {
            let origin = ray.origin[axis];
            let dir = ray.dir[axis];
            let b_min = self.min[axis];
            let b_max = self.max[axis];

            if dir.abs() < 1e-8 {
                if origin < b_min || origin > b_max {
                    return None;
                }
            } else {
                let inv = 1.0 / dir;
                let mut t0 = (b_min - origin) * inv;
                let mut t1 = (b_max - origin) * inv;
                if t0 > t1 {
                    std::mem::swap(&mut t0, &mut t1);
                }
                t_min = t_min.max(t0);
                t_max = t_max.min(t1);
                if t_min > t_max {
                    return None;
                }
            }
        }
        Some(t_min)
    }
}

/// 3D ray with origin and normalized direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray {
    pub fn new(origin: Vec3, dir: Vec3) -> Self {
        Self {
            origin,
            dir: dir.normalize_or(Vec3::X),
        }
    }

    pub fn point_at(&self, t: f32) -> Vec3 {
        self.origin + self.dir * t
    }

    /// Intersects the ray with a plane defined by point `plane_origin` and unit `plane_normal`.
    pub fn intersect_plane(&self, plane_origin: Vec3, plane_normal: Vec3) -> Option<f32> {
        let denom = self.dir.dot(plane_normal);
        if denom.abs() < 1e-6 {
            return None;
        }
        let t = (plane_origin - self.origin).dot(plane_normal) / denom;
        if t >= 0.0 { Some(t) } else { None }
    }
}

/// Trait helper for normalizing with a safe fallback when near zero.
trait NormalizeOrIdentity {
    fn normalize_or_identity(self) -> Self;
}

impl NormalizeOrIdentity for Quat {
    fn normalize_or_identity(self) -> Self {
        if self.is_finite() && self.length_squared() > 1e-8 {
            self.normalize()
        } else {
            Self::IDENTITY
        }
    }
}

/// Right-handed look-at view matrix (column-major, `wgpu` / Z-up friendly).
pub fn rh_look_at(eye: Vec3, center: Vec3, up: Vec3) -> Mat4 {
    let f = (center - eye).normalize_or(Vec3::NEG_X);
    let s = f.cross(up).normalize_or(Vec3::Y);
    let u = s.cross(f);
    Mat4::from_cols(
        glam::Vec4::new(s.x, u.x, -f.x, 0.0),
        glam::Vec4::new(s.y, u.y, -f.y, 0.0),
        glam::Vec4::new(s.z, u.z, -f.z, 0.0),
        glam::Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
    )
}

/// Right-handed perspective projection matrix mapping depth to `[0, 1]` NDC (`wgpu` convention).
pub fn rh_perspective_zo(fov_y_radians: f32, aspect_ratio: f32, z_near: f32, z_far: f32) -> Mat4 {
    let half_tan = (fov_y_radians * 0.5).tan().max(1e-5);
    let f = 1.0 / half_tan;
    let inv_range = 1.0 / (z_near - z_far);
    Mat4::from_cols(
        glam::Vec4::new(f / aspect_ratio.max(0.05), 0.0, 0.0, 0.0),
        glam::Vec4::new(0.0, f, 0.0, 0.0),
        glam::Vec4::new(0.0, 0.0, z_far * inv_range, -1.0),
        glam::Vec4::new(0.0, 0.0, z_far * z_near * inv_range, 0.0),
    )
}
