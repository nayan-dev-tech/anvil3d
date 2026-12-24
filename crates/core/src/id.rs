//! Generational typed handles and copy-on-write friendly arenas.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::sync::Arc;

/// A stable, typed generational handle referencing an entry in an [`Arena<T>`].
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
pub struct Handle<T> {
    raw: RawHandle,
    #[serde(skip)]
    _marker: PhantomData<fn() -> T>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RawHandle {
    pub index: u32,
    pub generation: u32,
}

impl<T> Handle<T> {
    /// Constructs a handle from raw index and generation components.
    pub const fn from_raw(index: u32, generation: u32) -> Self {
        Self {
            raw: RawHandle { index, generation },
            _marker: PhantomData,
        }
    }

    pub const fn raw(self) -> RawHandle {
        self.raw
    }

    pub const fn index(self) -> u32 {
        self.raw.index
    }

    pub const fn generation(self) -> u32 {
        self.raw.generation
    }
}

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Handle<T> {}

impl<T> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<T> Eq for Handle<T> {}

impl<T> PartialOrd for Handle<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Handle<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.raw.cmp(&other.raw)
    }
}

impl<T> Hash for Handle<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

impl<T> fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Handle({}:g{})", self.raw.index, self.raw.generation)
    }
}

impl<T> fmt::Display for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.raw.index, self.raw.generation)
    }
}

/// Entry wrapper tracking version for dirty detection & structural diffs.
#[derive(Debug, Serialize, Deserialize)]
pub struct VersionedEntry<T> {
    pub version: u64,
    pub value: Arc<T>,
}

impl<T> Clone for VersionedEntry<T> {
    fn clone(&self) -> Self {
        Self {
            version: self.version,
            value: Arc::clone(&self.value),
        }
    }
}

/// Copy-on-write friendly generational arena.
///
/// Cloning an `Arena<T>` only increments `Arc` reference counts for live entries —
/// heavy buffers (meshes, textures, skin weights) are never deep-copied on undo snapshots.
/// Serializes entries as a sequence so JSON and binary formats both work cleanly.
#[derive(Debug)]
pub struct Arena<T> {
    entries: BTreeMap<RawHandle, VersionedEntry<T>>,
    next_index: u32,
    next_generation: u32,
    next_version: u64,
}

impl<T: Serialize> Serialize for Arena<T> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct ArenaRepr<'a, T: Serialize> {
            entries: Vec<(RawHandle, &'a VersionedEntry<T>)>,
            next_index: u32,
            next_generation: u32,
            next_version: u64,
        }
        let entries: Vec<_> = self.entries.iter().map(|(k, v)| (*k, v)).collect();
        ArenaRepr {
            entries,
            next_index: self.next_index,
            next_generation: self.next_generation,
            next_version: self.next_version,
        }
        .serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Arena<T> {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct ArenaRepr<T> {
            entries: Vec<(RawHandle, VersionedEntry<T>)>,
            next_index: u32,
            next_generation: u32,
            next_version: u64,
        }
        let repr = ArenaRepr::<T>::deserialize(deserializer)?;
        Ok(Self {
            entries: repr.entries.into_iter().collect(),
            next_index: repr.next_index,
            next_generation: repr.next_generation,
            next_version: repr.next_version,
        })
    }
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            next_index: 0,
            next_generation: 1,
            next_version: 1,
        }
    }
}

impl<T> Clone for Arena<T> {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            next_index: self.next_index,
            next_generation: self.next_generation,
            next_version: self.next_version,
        }
    }
}

impl<T> Arena<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, handle: Handle<T>) -> bool {
        self.entries.contains_key(&handle.raw)
    }

    /// Inserts a new value and returns its unique handle.
    pub fn insert(&mut self, value: T) -> Handle<T> {
        self.insert_arc(Arc::new(value))
    }

    /// Inserts a pre-wrapped `Arc<T>` value and returns its unique handle.
    pub fn insert_arc(&mut self, value: Arc<T>) -> Handle<T> {
        let index = self.next_index;
        let generation = self.next_generation;
        self.next_index = self.next_index.wrapping_add(1);
        if self.next_index == 0 {
            self.next_generation = self.next_generation.wrapping_add(1).max(1);
        }
        let version = self.bump_version();
        let raw = RawHandle { index, generation };
        self.entries.insert(raw, VersionedEntry { version, value });
        Handle::from_raw(index, generation)
    }

    pub fn get(&self, handle: Handle<T>) -> Option<&T> {
        self.entries.get(&handle.raw).map(|e| e.value.as_ref())
    }

    pub fn get_arc(&self, handle: Handle<T>) -> Option<Arc<T>> {
        self.entries.get(&handle.raw).map(|e| Arc::clone(&e.value))
    }

    pub fn version(&self, handle: Handle<T>) -> Option<u64> {
        self.entries.get(&handle.raw).map(|e| e.version)
    }

    /// Copy-on-write mutable access: clones `T` only if another snapshot shares the `Arc`.
    pub fn get_mut(&mut self, handle: Handle<T>) -> Option<&mut T>
    where
        T: Clone,
    {
        let version = self.next_version;
        let entry = self.entries.get_mut(&handle.raw)?;
        self.next_version = self.next_version.wrapping_add(1).max(1);
        entry.version = version;
        Some(Arc::make_mut(&mut entry.value))
    }

    /// Replaces the stored value for an existing handle, bumping its version.
    pub fn replace(&mut self, handle: Handle<T>, value: Arc<T>) -> bool {
        let version = self.next_version;
        if let Some(entry) = self.entries.get_mut(&handle.raw) {
            self.next_version = self.next_version.wrapping_add(1).max(1);
            entry.version = version;
            entry.value = value;
            true
        } else {
            false
        }
    }

    pub fn remove(&mut self, handle: Handle<T>) -> Option<Arc<T>> {
        self.entries.remove(&handle.raw).map(|e| e.value)
    }

    pub fn iter(&self) -> impl Iterator<Item = (Handle<T>, &T)> {
        self.entries
            .iter()
            .map(|(k, v)| (Handle::from_raw(k.index, k.generation), v.value.as_ref()))
    }

    pub fn iter_versioned(&self) -> impl Iterator<Item = (Handle<T>, u64, &Arc<T>)> {
        self.entries
            .iter()
            .map(|(k, v)| (Handle::from_raw(k.index, k.generation), v.version, &v.value))
    }

    pub fn handles(&self) -> impl Iterator<Item = Handle<T>> + '_ {
        self.entries
            .keys()
            .map(|k| Handle::from_raw(k.index, k.generation))
    }

    fn bump_version(&mut self) -> u64 {
        let v = self.next_version;
        self.next_version = self.next_version.wrapping_add(1).max(1);
        v
    }
}
