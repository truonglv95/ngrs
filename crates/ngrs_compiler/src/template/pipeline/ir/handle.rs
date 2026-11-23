//! Port of `@angular/compiler/src/template/pipeline/ir/src/handle.ts` (plus `XrefId` and `ConstIndex`)
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/handle.ts`
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/operations.ts`

use std::fmt;
use std::sync::{Arc, RwLock};

/// Cross-reference ID linking related IR operations and views within a compilation job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct XrefId(pub u32);

impl XrefId {
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    pub const fn as_u32(self) -> u32 {
        self.0
    }

    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for XrefId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<u32> for XrefId {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<usize> for XrefId {
    fn from(value: usize) -> Self {
        Self(value as u32)
    }
}

/// Index into the shared `consts` array of a [`ComponentCompilationJob`](crate::template::pipeline::src::ComponentCompilationJob).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ConstIndex(pub u32);

impl ConstIndex {
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    pub const fn as_u32(self) -> u32 {
        self.0
    }

    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }

    pub const fn as_i64(self) -> i64 {
        self.0 as i64
    }
}

impl fmt::Display for ConstIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<u32> for ConstIndex {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<usize> for ConstIndex {
    fn from(value: usize) -> Self {
        Self(value as u32)
    }
}

/// Shared mutable handle to an allocated runtime data slot.
///
/// Cloning a [`SlotHandle`] shares the same underlying slot allocation cell so that slot indices
/// assigned during the `slot_allocation` phase automatically propagate to all referencing IR
/// operations and expressions.
#[derive(Clone)]
pub struct SlotHandle(Arc<RwLock<Option<usize>>>);

impl SlotHandle {
    /// Creates an unassigned [`SlotHandle`] (`slot == None`).
    pub fn new() -> Self {
        Self(Arc::new(RwLock::new(None)))
    }

    /// Creates a [`SlotHandle`] pre-populated with `slot`.
    pub fn with_slot(slot: usize) -> Self {
        Self(Arc::new(RwLock::new(Some(slot))))
    }

    /// Reads the currently assigned slot index, or `None` if not yet allocated.
    pub fn get(&self) -> Option<usize> {
        *self
            .0
            .read()
            .expect("SlotHandle lock should not be poisoned")
    }

    /// Alias matching TypeScript's `handle.slot`.
    pub fn slot(&self) -> Option<usize> {
        self.get()
    }

    /// Assigns (or clears) the slot index on this handle.
    pub fn set(&self, slot: Option<usize>) {
        *self
            .0
            .write()
            .expect("SlotHandle lock should not be poisoned") = slot;
    }

    /// Returns `true` if `self` and `other` point to the exact same [`SlotHandle`] allocation.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Default for SlotHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for SlotHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SlotHandle")
            .field("slot", &self.get())
            .finish()
    }
}

impl PartialEq for SlotHandle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.get().is_some() && self.get() == other.get())
    }
}

impl Eq for SlotHandle {}
