//! Port of `@angular/compiler/src/template/pipeline/ir/src/operations.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/operations.ts`

use std::fmt;
use std::ops::{Index, IndexMut};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::enums::OpKind;
pub use super::handle::XrefId;

/// Trait implemented by all IR operations ([`CreateOp`](super::CreateOp) and [`UpdateOp`](super::UpdateOp)).
pub trait Op {
    fn kind(&self) -> OpKind;
}

/// Stable node handle inside an [`OpList`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpId {
    index: usize,
    debug_list_id: usize,
}

impl OpId {
    pub const fn index(self) -> usize {
        self.index
    }

    pub const fn debug_list_id(self) -> usize {
        self.debug_list_id
    }
}

#[derive(Debug, Clone)]
enum NodePayload<T> {
    Head,
    Tail,
    Item(Box<T>),
    Free(Option<usize>),
}

#[derive(Debug, Clone)]
struct OpNode<T> {
    prev: Option<usize>,
    next: Option<usize>,
    payload: NodePayload<T>,
}

static NEXT_LIST_ID: AtomicUsize = AtomicUsize::new(0);

/// Arena-backed doubly-linked list of IR operations with sentinel `head` and `tail` nodes.
///
/// Matches Angular's `OpList<OpT>` semantics (O(1) `push`, `prepend`, `insert_before`,
/// `insert_after`, `remove`, `replace`, `replace_with_many`, forward/reverse iteration, and
/// mutation during cursor traversal) in 100% safe Rust.
pub struct OpList<T> {
    debug_list_id: usize,
    nodes: Vec<OpNode<T>>,
    head: usize,
    tail: usize,
    len: usize,
    free_head: Option<usize>,
}

impl<T> OpList<T> {
    /// Creates an empty [`OpList`] without allocating heap storage until the first insertion.
    pub fn new() -> Self {
        let debug_list_id = NEXT_LIST_ID.fetch_add(1, Ordering::Relaxed);
        Self {
            debug_list_id,
            nodes: Vec::new(),
            head: 0,
            tail: 1,
            len: 0,
            free_head: None,
        }
    }

    #[inline]
    fn ensure_sentinels(&mut self) {
        if self.nodes.is_empty() {
            self.nodes.reserve(8);
            self.nodes.push(OpNode {
                prev: None,
                next: Some(1),
                payload: NodePayload::Head,
            });
            self.nodes.push(OpNode {
                prev: Some(0),
                next: None,
                payload: NodePayload::Tail,
            });
        }
    }

    /// Unique debug identifier for this [`OpList`] instance.
    pub const fn debug_list_id(&self) -> usize {
        self.debug_list_id
    }

    /// Sentinel `head` node ID (equivalent to `list.head` in TypeScript).
    pub const fn head(&self) -> OpId {
        OpId {
            index: self.head,
            debug_list_id: self.debug_list_id,
        }
    }

    /// Sentinel `tail` node ID (equivalent to `list.tail` in TypeScript).
    pub const fn tail(&self) -> OpId {
        OpId {
            index: self.tail,
            debug_list_id: self.debug_list_id,
        }
    }

    /// Number of active operations in the list (excluding `head` and `tail` sentinels).
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the list contains no operations.
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Upper bound (exclusive) on [`OpId::index`] values allocated by this list, suitable for
    /// sizing a dense `Vec` indexed by `op_id.index()`.
    #[inline]
    pub fn nodes_len(&self) -> usize {
        self.nodes.len()
    }

    /// Returns the [`OpId`] of the first operation in the list, or `None` if empty.
    pub fn first_id(&self) -> Option<OpId> {
        if self.len == 0 {
            return None;
        }
        let next = self.nodes[self.head].next?;
        if next == self.tail {
            None
        } else {
            Some(OpId {
                index: next,
                debug_list_id: self.debug_list_id,
            })
        }
    }

    /// Returns the [`OpId`] of the last operation in the list, or `None` if empty.
    pub fn last_id(&self) -> Option<OpId> {
        if self.len == 0 {
            return None;
        }
        let prev = self.nodes[self.tail].prev?;
        if prev == self.head {
            None
        } else {
            Some(OpId {
                index: prev,
                debug_list_id: self.debug_list_id,
            })
        }
    }

    /// Returns the next item [`OpId`] after `id`, or `None` if `id` is the last item (or `tail`).
    pub fn next_id(&self, id: OpId) -> Option<OpId> {
        self.assert_owned(id);
        if self.nodes.is_empty() {
            return None;
        }
        let next = self.nodes[id.index].next?;
        if next == self.tail {
            None
        } else {
            Some(OpId {
                index: next,
                debug_list_id: self.debug_list_id,
            })
        }
    }

    /// Returns the previous item [`OpId`] before `id`, or `None` if `id` is the first item (or `head`).
    pub fn prev_id(&self, id: OpId) -> Option<OpId> {
        self.assert_owned(id);
        if self.nodes.is_empty() {
            return None;
        }
        let prev = self.nodes[id.index].prev?;
        if prev == self.head {
            None
        } else {
            Some(OpId {
                index: prev,
                debug_list_id: self.debug_list_id,
            })
        }
    }

    /// Borrows the operation at `id`, or `None` if `id` is a sentinel or freed node.
    pub fn get(&self, id: OpId) -> Option<&T> {
        if id.debug_list_id != self.debug_list_id {
            return None;
        }
        match self.nodes.get(id.index)?.payload {
            NodePayload::Item(ref item) => Some(item),
            _ => None,
        }
    }

    /// Mutably borrows the operation at `id`, or `None` if `id` is a sentinel or freed node.
    pub fn get_mut(&mut self, id: OpId) -> Option<&mut T> {
        if id.debug_list_id != self.debug_list_id {
            return None;
        }
        match self.nodes.get_mut(id.index)?.payload {
            NodePayload::Item(ref mut item) => Some(item),
            _ => None,
        }
    }

    fn alloc_node(&mut self, op: T) -> usize {
        self.ensure_sentinels();
        let boxed = Box::new(op);
        if let Some(free_idx) = self.free_head {
            let NodePayload::Free(next_free) = self.nodes[free_idx].payload else {
                unreachable!("free list must only point to Free nodes")
            };
            self.free_head = next_free;
            self.nodes[free_idx] = OpNode {
                prev: None,
                next: None,
                payload: NodePayload::Item(boxed),
            };
            free_idx
        } else {
            let idx = self.nodes.len();
            self.nodes.push(OpNode {
                prev: None,
                next: None,
                payload: NodePayload::Item(boxed),
            });
            idx
        }
    }

    fn assert_owned(&self, id: OpId) {
        assert_eq!(
            id.debug_list_id, self.debug_list_id,
            "AssertionError: node belongs to the wrong list (expected {}, actual {})",
            self.debug_list_id, id.debug_list_id
        );
        if self.nodes.is_empty() {
            assert!(
                id.index == self.head || id.index == self.tail,
                "AssertionError: illegal operation on unowned/removed node"
            );
            return;
        }
        assert!(
            id.index < self.nodes.len()
                && !matches!(self.nodes[id.index].payload, NodePayload::Free(_)),
            "AssertionError: illegal operation on unowned/removed node"
        );
    }

    fn assert_not_end(&self, id: OpId) {
        assert!(
            id.index != self.head && id.index != self.tail,
            "AssertionError: illegal operation on list head or tail"
        );
    }

    /// Appends `op` to the tail of the list and returns its [`OpId`].
    pub fn push(&mut self, op: impl Into<T>) -> OpId
    where
        T: Op,
    {
        let op = op.into();
        assert_ne!(
            op.kind(),
            OpKind::ListEnd,
            "AssertionError: illegal operation on list head or tail"
        );
        self.ensure_sentinels();
        self.insert_before_raw(self.tail, op)
    }

    /// Appends multiple operations to the tail of the list in order.
    pub fn push_all<I, U>(&mut self, ops: I)
    where
        T: Op,
        I: IntoIterator<Item = U>,
        U: Into<T>,
    {
        for op in ops {
            self.push(op);
        }
    }

    /// Prepends multiple operations to the start of the list, preserving their relative order.
    pub fn prepend<I, U>(&mut self, ops: I)
    where
        T: Op,
        I: IntoIterator<Item = U>,
        U: Into<T>,
    {
        let mut iter = ops.into_iter().peekable();
        if iter.peek().is_none() {
            return;
        }
        self.ensure_sentinels();
        let first_existing = self.nodes[self.head]
            .next
            .expect("head must always have a next node");
        let target = OpId {
            index: first_existing,
            debug_list_id: self.debug_list_id,
        };
        self.insert_before_many(target, iter);
    }

    fn insert_before_raw(&mut self, target_idx: usize, op: T) -> OpId {
        self.ensure_sentinels();
        let prev_idx = self.nodes[target_idx]
            .prev
            .expect("AssertionError: illegal operation on list start");
        let new_idx = self.alloc_node(op);
        self.nodes[new_idx].prev = Some(prev_idx);
        self.nodes[new_idx].next = Some(target_idx);
        self.nodes[prev_idx].next = Some(new_idx);
        self.nodes[target_idx].prev = Some(new_idx);
        self.len += 1;
        OpId {
            index: new_idx,
            debug_list_id: self.debug_list_id,
        }
    }

    /// Inserts `op` immediately before `target` (which may be an item or `self.tail()`).
    pub fn insert_before(&mut self, target: OpId, op: impl Into<T>) -> OpId
    where
        T: Op,
    {
        let op = op.into();
        self.ensure_sentinels();
        self.assert_owned(target);
        assert!(
            self.nodes[target.index].prev.is_some(),
            "AssertionError: illegal operation on list start"
        );
        assert_ne!(
            op.kind(),
            OpKind::ListEnd,
            "AssertionError: illegal operation on list head or tail"
        );
        self.insert_before_raw(target.index, op)
    }

    /// Inserts all `ops` immediately before `target` in order.
    pub fn insert_before_many<I, U>(&mut self, target: OpId, ops: I)
    where
        T: Op,
        I: IntoIterator<Item = U>,
        U: Into<T>,
    {
        for op in ops {
            self.insert_before(target, op);
        }
    }

    /// Inserts `op` immediately after `target` (which may be an item or `self.head()`).
    pub fn insert_after(&mut self, target: OpId, op: impl Into<T>) -> OpId
    where
        T: Op,
    {
        let op = op.into();
        self.ensure_sentinels();
        self.assert_owned(target);
        let next_idx = self.nodes[target.index]
            .next
            .expect("AssertionError: illegal operation on list end");
        assert_ne!(
            op.kind(),
            OpKind::ListEnd,
            "AssertionError: illegal operation on list head or tail"
        );
        self.insert_before_raw(next_idx, op)
    }

    /// Inserts all `ops` immediately after `target`, preserving their relative order.
    pub fn insert_after_many<I, U>(&mut self, target: OpId, ops: I)
    where
        T: Op,
        I: IntoIterator<Item = U>,
        U: Into<T>,
    {
        let mut cursor = target;
        for op in ops {
            cursor = self.insert_after(cursor, op);
        }
    }

    /// Removes the operation at `id` from the list and returns it.
    pub fn remove(&mut self, id: OpId) -> T {
        self.assert_owned(id);
        self.assert_not_end(id);

        let prev_idx = self.nodes[id.index].prev.expect("item must have prev");
        let next_idx = self.nodes[id.index].next.expect("item must have next");
        self.nodes[prev_idx].next = Some(next_idx);
        self.nodes[next_idx].prev = Some(prev_idx);

        let old_payload = std::mem::replace(
            &mut self.nodes[id.index].payload,
            NodePayload::Free(self.free_head),
        );
        self.nodes[id.index].prev = None;
        self.nodes[id.index].next = None;
        self.free_head = Some(id.index);
        self.len -= 1;

        match old_payload {
            NodePayload::Item(item) => *item,
            _ => unreachable!("non-end owned node must contain Item"),
        }
    }

    /// Replaces the operation at `id` in-place with `new_op` and returns the old operation.
    pub fn replace(&mut self, id: OpId, new_op: impl Into<T>) -> T
    where
        T: Op,
    {
        let new_op = new_op.into();
        self.assert_owned(id);
        self.assert_not_end(id);
        assert_ne!(
            new_op.kind(),
            OpKind::ListEnd,
            "AssertionError: illegal operation on list head or tail"
        );
        match &mut self.nodes[id.index].payload {
            NodePayload::Item(existing) => std::mem::replace(existing.as_mut(), new_op),
            _ => unreachable!("non-end owned node must contain Item"),
        }
    }

    /// Replaces the operation at `id` with zero or more `new_ops` and returns the removed operation.
    pub fn replace_with_many<I, U>(&mut self, id: OpId, new_ops: I) -> T
    where
        T: Op,
        I: IntoIterator<Item = U>,
        U: Into<T>,
    {
        self.assert_owned(id);
        self.assert_not_end(id);
        let next_idx = self.nodes[id.index].next.expect("item must have next");
        let next_target = OpId {
            index: next_idx,
            debug_list_id: self.debug_list_id,
        };
        let removed = self.remove(id);
        self.insert_before_many(next_target, new_ops);
        removed
    }

    /// Visits every operation in forward order with mutable access.
    pub fn for_each_mut(&mut self, mut f: impl FnMut(&mut T)) {
        if self.len == 0 {
            return;
        }
        let mut current = self.nodes[self.head].next;
        while let Some(idx) = current {
            if idx == self.tail {
                break;
            }
            let next = self.nodes[idx].next;
            if let NodePayload::Item(ref mut item) = self.nodes[idx].payload {
                f(item);
            }
            current = next;
        }
    }

    /// Drains all operations out of the list in forward order by value without cloning, leaving
    /// the list empty.
    pub fn drain_items(&mut self) -> Vec<T> {
        if self.len == 0 {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(self.len);
        let mut current = self.nodes[self.head].next;
        while let Some(idx) = current {
            if idx == self.tail {
                break;
            }
            let next = self.nodes[idx].next;
            let old_payload = std::mem::replace(
                &mut self.nodes[idx].payload,
                NodePayload::Free(self.free_head),
            );
            self.nodes[idx].prev = None;
            self.nodes[idx].next = None;
            self.free_head = Some(idx);
            if let NodePayload::Item(boxed) = old_payload {
                out.push(*boxed);
            }
            current = next;
        }
        self.nodes[self.head].next = Some(self.tail);
        self.nodes[self.tail].prev = Some(self.head);
        self.len = 0;
        out
    }

    /// Collects all [`OpId`]s currently in the list in forward order, allowing safe structural
    /// mutations (`remove`, `replace`, `insert_before`, `insert_after`) while iterating.
    pub fn ids(&self) -> Vec<OpId> {
        if self.len == 0 {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(self.len);
        let mut current = self.nodes[self.head].next;
        while let Some(idx) = current {
            if idx == self.tail {
                break;
            }
            out.push(OpId {
                index: idx,
                debug_list_id: self.debug_list_id,
            });
            current = self.nodes[idx].next;
        }
        out
    }

    /// Forward/bidirectional iterator over `&T`.
    pub fn iter(&self) -> OpListIter<'_, T> {
        if self.len == 0 {
            return OpListIter {
                list: self,
                front: self.tail,
                back: self.head,
                remaining: 0,
            };
        }
        OpListIter {
            list: self,
            front: self.nodes[self.head].next.unwrap_or(self.tail),
            back: self.nodes[self.tail].prev.unwrap_or(self.head),
            remaining: self.len,
        }
    }

    /// Reverse iterator over `&T` (matching `list.reversed()` in TypeScript).
    pub fn reversed(&self) -> std::iter::Rev<OpListIter<'_, T>> {
        self.iter().rev()
    }

    /// Iterator yielding `(OpId, &T)` pairs in forward order.
    pub fn iter_with_ids(&self) -> OpListIdIter<'_, T> {
        let current = if self.len == 0 {
            self.tail
        } else {
            self.nodes[self.head].next.unwrap_or(self.tail)
        };
        OpListIdIter {
            list: self,
            current,
        }
    }
}

impl<T> Default for OpList<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> Clone for OpList<T> {
    fn clone(&self) -> Self {
        if self.len == 0 {
            return Self::new();
        }
        let debug_list_id = NEXT_LIST_ID.fetch_add(1, Ordering::Relaxed);
        let mut out = Self {
            debug_list_id,
            nodes: Vec::with_capacity(self.len + 2),
            head: 0,
            tail: 1,
            len: 0,
            free_head: None,
        };
        out.nodes.push(OpNode {
            prev: None,
            next: Some(1),
            payload: NodePayload::Head,
        });
        out.nodes.push(OpNode {
            prev: Some(0),
            next: None,
            payload: NodePayload::Tail,
        });
        for item in self {
            out.insert_before_raw(out.tail, item.clone());
        }
        out
    }
}

impl<T: fmt::Debug> fmt::Debug for OpList<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<T: PartialEq> PartialEq for OpList<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().zip(other.iter()).all(|(a, b)| a == b)
    }
}

impl<T: Eq> Eq for OpList<T> {}

impl<T> Index<OpId> for OpList<T> {
    type Output = T;

    fn index(&self, id: OpId) -> &Self::Output {
        self.get(id)
            .expect("OpId must reference a valid item in this OpList")
    }
}

impl<T> IndexMut<OpId> for OpList<T> {
    fn index_mut(&mut self, id: OpId) -> &mut Self::Output {
        self.get_mut(id)
            .expect("OpId must reference a valid item in this OpList")
    }
}

/// Double-ended iterator over `&T` in an [`OpList`].
pub struct OpListIter<'a, T> {
    list: &'a OpList<T>,
    front: usize,
    back: usize,
    remaining: usize,
}

impl<'a, T> Iterator for OpListIter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 || self.front == self.list.tail {
            return None;
        }
        let idx = self.front;
        self.front = self.list.nodes[idx].next.unwrap_or(self.list.tail);
        self.remaining -= 1;
        match &self.list.nodes[idx].payload {
            NodePayload::Item(item) => Some(item),
            _ => None,
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl<T> ExactSizeIterator for OpListIter<'_, T> {}

impl<T> DoubleEndedIterator for OpListIter<'_, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 || self.back == self.list.head {
            return None;
        }
        let idx = self.back;
        self.back = self.list.nodes[idx].prev.unwrap_or(self.list.head);
        self.remaining -= 1;
        match &self.list.nodes[idx].payload {
            NodePayload::Item(item) => Some(item),
            _ => None,
        }
    }
}

/// Iterator yielding `(OpId, &T)` in forward order.
pub struct OpListIdIter<'a, T> {
    list: &'a OpList<T>,
    current: usize,
}

impl<'a, T> Iterator for OpListIdIter<'a, T> {
    type Item = (OpId, &'a T);

    fn next(&mut self) -> Option<Self::Item> {
        if self.current == self.list.tail {
            return None;
        }
        let idx = self.current;
        self.current = self.list.nodes[idx].next.unwrap_or(self.list.tail);
        match &self.list.nodes[idx].payload {
            NodePayload::Item(item) => Some((
                OpId {
                    index: idx,
                    debug_list_id: self.list.debug_list_id,
                },
                item,
            )),
            _ => None,
        }
    }
}

/// Owning iterator over `T` produced by `OpList::into_iter()`.
pub struct OpListIntoIter<T> {
    nodes: Vec<OpNode<T>>,
    current: usize,
    tail: usize,
    remaining: usize,
}

impl<T> Iterator for OpListIntoIter<T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 || self.current == self.tail {
            return None;
        }
        let idx = self.current;
        self.current = self.nodes[idx].next.unwrap_or(self.tail);
        self.remaining -= 1;
        let payload = std::mem::replace(&mut self.nodes[idx].payload, NodePayload::Free(None));
        match payload {
            NodePayload::Item(item) => Some(*item),
            _ => None,
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl<T> ExactSizeIterator for OpListIntoIter<T> {}

impl<'a, T> IntoIterator for &'a OpList<T> {
    type Item = &'a T;
    type IntoIter = OpListIter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<T> IntoIterator for OpList<T> {
    type Item = T;
    type IntoIter = OpListIntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        let current = if self.len == 0 {
            self.tail
        } else {
            self.nodes[self.head].next.unwrap_or(self.tail)
        };
        OpListIntoIter {
            nodes: self.nodes,
            current,
            tail: self.tail,
            remaining: self.len,
        }
    }
}
