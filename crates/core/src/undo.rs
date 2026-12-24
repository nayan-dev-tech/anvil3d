//! Copy-on-write transactional undo/redo system and structural `SceneDiff`.
//!
//! Every UI edit, drag commit, paint stroke, or MCP call executes inside a transaction:
//! - One undo step per committed change (cloning `Arc` handles, never raw vertex buffers)
//! - Automatic rollback on error with zero partial state
//! - Emits [`SceneDiff`] consumed by the UI History panel, renderer cache, and future MCP replies

use crate::error::Result;
use crate::id::{Arena, Handle};
use crate::mesh::MeshData;
use crate::scene::{Collection, DirtyFlags, Material, Object, Scene};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Cheap CoW snapshot of a [`Scene`].
#[derive(Debug, Clone)]
pub struct SceneSnapshot {
    pub label: String,
    objects: Arena<Object>,
    meshes: Arena<MeshData>,
    materials: Arena<Material>,
    collections: Arena<Collection>,
    selection: BTreeSet<Handle<Object>>,
    active_object: Option<Handle<Object>>,
    ambient_sky: [f32; 3],
    ambient_ground: [f32; 3],
}

impl SceneSnapshot {
    pub fn capture(scene: &Scene, label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            objects: scene.objects.clone(),
            meshes: scene.meshes.clone(),
            materials: scene.materials.clone(),
            collections: scene.collections.clone(),
            selection: scene.selection.clone(),
            active_object: scene.active_object,
            ambient_sky: scene.ambient_sky,
            ambient_ground: scene.ambient_ground,
        }
    }

    pub fn restore_into(&self, scene: &mut Scene) {
        scene.objects = self.objects.clone();
        scene.meshes = self.meshes.clone();
        scene.materials = self.materials.clone();
        scene.collections = self.collections.clone();
        scene.selection = self.selection.clone();
        scene.active_object = self.active_object;
        scene.ambient_sky = self.ambient_sky;
        scene.ambient_ground = self.ambient_ground;
        scene.dirty = DirtyFlags::ALL;
    }

    /// Computes a structural diff from `self` (before) to `after` (current scene).
    pub fn diff_against(&self, after: &Scene) -> SceneDiff {
        let mut diff = SceneDiff::default();

        for (h, ver, _) in after.objects.iter_versioned() {
            match self.objects.version(h) {
                None => {
                    diff.objects_added.push(h);
                    diff.dirty.insert(DirtyFlags::TOPOLOGY);
                }
                Some(old_ver) if old_ver != ver => {
                    diff.objects_modified.push(h);
                    diff.dirty.insert(DirtyFlags::TRANSFORM);
                }
                _ => {}
            }
        }
        for h in self.objects.handles() {
            if !after.objects.contains(h) {
                diff.objects_removed.push(h);
                diff.dirty.insert(DirtyFlags::TOPOLOGY);
            }
        }

        for (h, ver, _) in after.meshes.iter_versioned() {
            match self.meshes.version(h) {
                None => {
                    diff.meshes_added.push(h);
                    diff.dirty.insert(DirtyFlags::GEOMETRY);
                }
                Some(old_ver) if old_ver != ver => {
                    diff.meshes_modified.push(h);
                    diff.dirty.insert(DirtyFlags::GEOMETRY);
                }
                _ => {}
            }
        }
        for h in self.meshes.handles() {
            if !after.meshes.contains(h) {
                diff.meshes_removed.push(h);
                diff.dirty.insert(DirtyFlags::GEOMETRY);
            }
        }

        for (h, ver, _) in after.materials.iter_versioned() {
            if self.materials.version(h) != Some(ver) {
                diff.materials_changed.push(h);
                diff.dirty.insert(DirtyFlags::MATERIAL);
            }
        }
        for h in self.materials.handles() {
            if !after.materials.contains(h) {
                diff.materials_changed.push(h);
                diff.dirty.insert(DirtyFlags::MATERIAL);
            }
        }

        if self.selection != after.selection || self.active_object != after.active_object {
            diff.selection_changed = true;
            diff.dirty.insert(DirtyFlags::SELECTION);
        }

        diff
    }
}

/// Compact structural change report produced by every committed transaction.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SceneDiff {
    pub objects_added: Vec<Handle<Object>>,
    pub objects_removed: Vec<Handle<Object>>,
    pub objects_modified: Vec<Handle<Object>>,
    pub meshes_added: Vec<Handle<MeshData>>,
    pub meshes_removed: Vec<Handle<MeshData>>,
    pub meshes_modified: Vec<Handle<MeshData>>,
    pub materials_changed: Vec<Handle<Material>>,
    pub selection_changed: bool,
    pub dirty: DirtyFlags,
}

impl SceneDiff {
    pub fn is_empty(&self) -> bool {
        self.objects_added.is_empty()
            && self.objects_removed.is_empty()
            && self.objects_modified.is_empty()
            && self.meshes_added.is_empty()
            && self.meshes_removed.is_empty()
            && self.meshes_modified.is_empty()
            && self.materials_changed.is_empty()
            && !self.selection_changed
    }

    pub fn summary(&self) -> String {
        if self.is_empty() {
            return "no changes".to_string();
        }
        let mut parts = Vec::new();
        if !self.objects_added.is_empty() {
            parts.push(format!("+{} obj", self.objects_added.len()));
        }
        if !self.objects_removed.is_empty() {
            parts.push(format!("-{} obj", self.objects_removed.len()));
        }
        if !self.objects_modified.is_empty() {
            parts.push(format!("~{} obj", self.objects_modified.len()));
        }
        if !self.meshes_added.is_empty() || !self.meshes_modified.is_empty() {
            parts.push(format!(
                "~{} mesh",
                self.meshes_added.len() + self.meshes_modified.len()
            ));
        }
        if !self.materials_changed.is_empty() {
            parts.push(format!("~{} mat", self.materials_changed.len()));
        }
        if self.selection_changed {
            parts.push("sel".to_string());
        }
        parts.join(", ")
    }
}

/// Bounded copy-on-write undo/redo history.
#[derive(Debug)]
pub struct UndoStack {
    undo_stack: Vec<SceneSnapshot>,
    redo_stack: Vec<SceneSnapshot>,
    max_depth: usize,
    pub last_diff: Option<SceneDiff>,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new(128)
    }
}

impl UndoStack {
    pub fn new(max_depth: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_depth: max_depth.max(4),
            last_diff: None,
        }
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.last_diff = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    pub fn labels_newest_first(&self) -> impl Iterator<Item = &str> {
        self.undo_stack.iter().rev().map(|s| s.label.as_str())
    }

    /// Runs `f` inside an atomic transaction.
    ///
    /// - On `Ok(val)`: if the scene changed, pushes one undo step, clears redo, and returns `(val, diff)`.
    /// - On `Err(e)`: automatically restores the exact pre-transaction snapshot.
    pub fn transaction<T, F>(
        &mut self,
        scene: &mut Scene,
        label: impl Into<String>,
        f: F,
    ) -> Result<(T, SceneDiff)>
    where
        F: FnOnce(&mut Scene) -> Result<T>,
    {
        let label = label.into();
        let before = SceneSnapshot::capture(scene, label);
        match f(scene) {
            Ok(value) => {
                let diff = before.diff_against(scene);
                if !diff.is_empty() {
                    scene.dirty.insert(diff.dirty);
                    self.push_snapshot(before);
                    self.last_diff = Some(diff.clone());
                }
                Ok((value, diff))
            }
            Err(err) => {
                before.restore_into(scene);
                Err(err)
            }
        }
    }

    /// Pushes a pre-captured snapshot directly (used for interactive drag-release commits).
    pub fn commit_snapshot(&mut self, before: SceneSnapshot, after: &Scene) -> SceneDiff {
        let diff = before.diff_against(after);
        if !diff.is_empty() {
            self.push_snapshot(before);
            self.last_diff = Some(diff.clone());
        }
        diff
    }

    fn push_snapshot(&mut self, snapshot: SceneSnapshot) {
        self.redo_stack.clear();
        if self.undo_stack.len() >= self.max_depth {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snapshot);
    }

    /// Undoes the most recent transaction, returning its label.
    pub fn undo(&mut self, scene: &mut Scene) -> Option<String> {
        let prev = self.undo_stack.pop()?;
        let label = prev.label.clone();
        let current = SceneSnapshot::capture(scene, label.clone());
        prev.restore_into(scene);
        let diff = current.diff_against(scene);
        self.redo_stack.push(current);
        self.last_diff = Some(diff);
        Some(label)
    }

    /// Redoes the most recently undone transaction, returning its label.
    pub fn redo(&mut self, scene: &mut Scene) -> Option<String> {
        let next = self.redo_stack.pop()?;
        let label = next.label.clone();
        let current = SceneSnapshot::capture(scene, label.clone());
        next.restore_into(scene);
        let diff = current.diff_against(scene);
        self.undo_stack.push(current);
        self.last_diff = Some(diff);
        Some(label)
    }
}
