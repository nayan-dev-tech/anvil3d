//! Typed scene commands and native in-process MCP dispatcher interface.
//!
//! Having commands and the trait inside `anvil3d-core` lets the UI, CLI, tests,
//! and Milestone 4 `anvil3d-mcp` share one unified transactional execution path.

use crate::error::{CoreError, Result};
use crate::id::Handle;
use crate::math::Transform;
use crate::mesh::PrimitiveKind;
use crate::scene::{LightKind, Material, Object, Scene};
use crate::undo::{SceneDiff, UndoStack};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// High-level typed mutation commands.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Command {
    AddPrimitive {
        kind: PrimitiveKind,
        location: [f32; 3],
    },
    AddLight {
        kind: LightKind,
        location: [f32; 3],
    },
    DeleteObjects {
        targets: Vec<Handle<Object>>,
    },
    DuplicateObjects {
        targets: Vec<Handle<Object>>,
    },
    RenameObject {
        target: Handle<Object>,
        name: String,
    },
    SetTransform {
        target: Handle<Object>,
        transform: Transform,
    },
    SetVisibility {
        target: Handle<Object>,
        visible: bool,
    },
    SetMaterial {
        target: Handle<Material>,
        material: Material,
    },
    SetParent {
        child: Handle<Object>,
        parent: Option<Handle<Object>>,
    },
    SelectObjects {
        targets: Vec<Handle<Object>>,
        active: Option<Handle<Object>>,
    },
}

impl Command {
    pub fn label(&self) -> &'static str {
        match self {
            Self::AddPrimitive { .. } => "Add Primitive",
            Self::AddLight { .. } => "Add Light",
            Self::DeleteObjects { .. } => "Delete",
            Self::DuplicateObjects { .. } => "Duplicate",
            Self::RenameObject { .. } => "Rename",
            Self::SetTransform { .. } => "Transform",
            Self::SetVisibility { .. } => "Toggle Visibility",
            Self::SetMaterial { .. } => "Edit Material",
            Self::SetParent { .. } => "Set Parent",
            Self::SelectObjects { .. } => "Select",
        }
    }

    /// Executes this command directly against `scene` (caller manages transactions).
    pub fn apply(&self, scene: &mut Scene) -> Result<()> {
        match self {
            Self::AddPrimitive { kind, location } => {
                scene.add_primitive(*kind, Vec3::from_array(*location));
                Ok(())
            }
            Self::AddLight { kind, location } => {
                scene.add_light(*kind, Vec3::from_array(*location));
                Ok(())
            }
            Self::DeleteObjects { targets } => {
                scene.delete_objects(targets);
                Ok(())
            }
            Self::DuplicateObjects { targets } => {
                scene.duplicate_objects(targets);
                Ok(())
            }
            Self::RenameObject { target, name } => {
                let obj = scene
                    .objects
                    .get_mut(*target)
                    .ok_or_else(|| CoreError::ObjectNotFound(target.to_string()))?;
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return Err(CoreError::InvalidParam("name cannot be empty".to_string()));
                }
                obj.name = trimmed.to_string();
                Ok(())
            }
            Self::SetTransform { target, transform } => {
                let obj = scene
                    .objects
                    .get_mut(*target)
                    .ok_or_else(|| CoreError::ObjectNotFound(target.to_string()))?;
                let mut tf = *transform;
                tf.sanitize();
                obj.transform = tf;
                Ok(())
            }
            Self::SetVisibility { target, visible } => {
                let obj = scene
                    .objects
                    .get_mut(*target)
                    .ok_or_else(|| CoreError::ObjectNotFound(target.to_string()))?;
                obj.visible = *visible;
                Ok(())
            }
            Self::SetMaterial { target, material } => {
                let mat = scene
                    .materials
                    .get_mut(*target)
                    .ok_or_else(|| CoreError::MaterialNotFound(target.to_string()))?;
                *mat = material.clone();
                Ok(())
            }
            Self::SetParent { child, parent } => scene.set_parent(*child, *parent),
            Self::SelectObjects { targets, active } => {
                scene.selection.clear();
                for t in targets {
                    if scene.objects.contains(*t) {
                        scene.selection.insert(*t);
                    }
                }
                scene.active_object = active.filter(|h| scene.objects.contains(*h));
                Ok(())
            }
        }
    }

    /// Executes this command atomically as a single undo step with automatic rollback.
    pub fn execute(&self, scene: &mut Scene, undo: &mut UndoStack) -> Result<SceneDiff> {
        let (_, diff) = undo.transaction(scene, self.label(), |s| self.apply(s))?;
        Ok(diff)
    }
}

/// Trait hook implemented by Milestone 4 `anvil3d-mcp` over the shared scene session.
pub trait McpCommandTarget {
    fn execute_command(&mut self, cmd: Command) -> Result<SceneDiff>;
    fn undo(&mut self) -> Option<String>;
    fn redo(&mut self) -> Option<String>;
}
