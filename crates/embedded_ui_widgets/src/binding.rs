//! Small revisioned bindings for v0.
//!
//! A binding links a UI property (text or fill) to an application state
//! source. The application supplies a revision (for example an `u64` counter
//! or a Bevy change tick) plus the current value. The table keeps the last
//! revision it saw and the property owner; it does not copy the application
//! model and it is not a generic reactive graph.

use alloc::vec::Vec;
use core::fmt;

use embedded_ui_core::NodeId;

/// Opaque identity of a live binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BindingId {
    index: u32,
    generation: u32,
}

impl BindingId {
    #[inline]
    pub fn index(self) -> usize {
        self.index as usize
    }

    #[inline]
    pub fn generation(self) -> u32 {
        self.generation
    }
}

/// Which UI property a binding writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingProperty {
    Text,
    Fill,
}

impl BindingProperty {
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Fill => "fill",
        }
    }
}

/// What happened when a revisioned value was offered to a binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingUpdate {
    /// The supplied revision is the one already seen. No value was applied.
    SameRevision,
    /// The revision advanced (or was first seen) but the visible value was
    /// already equal; no invalidation was produced.
    Unchanged,
    /// The value changed and was written to the widget; an invalidation was
    /// raised according to the property type.
    Applied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingError {
    /// The configured binding-table capacity is exhausted.
    Capacity(usize),
    /// The id does not refer to a live binding (removed or never allocated).
    Unknown(BindingId),
    /// The binding exists but belongs to a different property.
    WrongProperty {
        binding: BindingId,
        expected: BindingProperty,
    },
}

impl fmt::Display for BindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Capacity(limit) => write!(f, "UI binding capacity exhausted (max {limit})"),
            Self::Unknown(id) => {
                write!(f, "UI binding {}:{} is not alive", id.index, id.generation)
            }
            Self::WrongProperty { binding, expected } => write!(
                f,
                "UI binding {}:{} is not a {} binding",
                binding.index,
                binding.generation,
                expected.name()
            ),
        }
    }
}

impl core::error::Error for BindingError {}

struct Binding {
    node: NodeId,
    property: BindingProperty,
    /// Last revision that was offered. Updated even when the value is equal,
    /// so a repeatedly-offered unchanged revision costs no work.
    last_revision: Option<u64>,
}

struct Slot {
    generation: u32,
    binding: Option<Binding>,
}

/// Bounded table of bindings. Bindings never outlive their table entry; the
/// caller receives a generation-checked [`BindingId`].
pub(crate) struct BindingTable {
    slots: Vec<Slot>,
    free: Vec<usize>,
    max: usize,
}

impl BindingTable {
    pub(crate) fn new(max: usize) -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            max,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.slots
            .iter()
            .filter(|slot| slot.binding.is_some())
            .count()
    }

    pub(crate) fn bind(
        &mut self,
        node: NodeId,
        property: BindingProperty,
    ) -> Result<BindingId, BindingError> {
        let binding = Binding {
            node,
            property,
            last_revision: None,
        };
        let (index, generation) = if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index];
            slot.binding = Some(binding);
            (index, slot.generation)
        } else {
            if self.slots.len() >= self.max {
                return Err(BindingError::Capacity(self.max));
            }
            let index = self.slots.len();
            self.slots.push(Slot {
                generation: 0,
                binding: Some(binding),
            });
            (index, 0)
        };
        Ok(BindingId {
            index: index as u32,
            generation,
        })
    }

    fn resolve_mut(&mut self, id: BindingId) -> Result<&mut Binding, BindingError> {
        self.slots
            .get_mut(id.index as usize)
            .filter(|slot| slot.generation == id.generation)
            .and_then(|slot| slot.binding.as_mut())
            .ok_or(BindingError::Unknown(id))
    }

    /// Look up a binding for a text update, checking its property type.
    pub(crate) fn begin_text(
        &mut self,
        id: BindingId,
        revision: u64,
    ) -> Result<BindingStep, BindingError> {
        self.begin(id, revision, BindingProperty::Text)
    }

    pub(crate) fn begin_fill(
        &mut self,
        id: BindingId,
        revision: u64,
    ) -> Result<BindingStep, BindingError> {
        self.begin(id, revision, BindingProperty::Fill)
    }

    fn begin(
        &mut self,
        id: BindingId,
        revision: u64,
        property: BindingProperty,
    ) -> Result<BindingStep, BindingError> {
        let binding = self.resolve_mut(id)?;
        if binding.property != property {
            return Err(BindingError::WrongProperty {
                binding: id,
                expected: property,
            });
        }
        if binding.last_revision == Some(revision) {
            return Ok(BindingStep::SameRevision);
        }
        binding.last_revision = Some(revision);
        Ok(BindingStep::CheckValue(binding.node))
    }

    pub(crate) fn remove(&mut self, id: BindingId) -> Result<(), BindingError> {
        let Some(slot) = self.slots.get_mut(id.index as usize) else {
            return Err(BindingError::Unknown(id));
        };
        if slot.generation != id.generation || slot.binding.take().is_none() {
            return Err(BindingError::Unknown(id));
        }
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(id.index as usize);
        Ok(())
    }

    /// Drop every binding that targets `node`. The runtime calls this when a
    /// node or subtree is removed so a removed node cannot leave a live
    /// binding behind (and its slot is released for reuse).
    pub(crate) fn remove_for_node(&mut self, node: NodeId) {
        for (index, slot) in self.slots.iter_mut().enumerate() {
            let targets_node = slot
                .binding
                .as_ref()
                .is_some_and(|binding| binding.node == node);
            if targets_node {
                slot.binding = None;
                slot.generation = slot.generation.wrapping_add(1);
                self.free.push(index);
            }
        }
    }
}

pub(crate) enum BindingStep {
    SameRevision,
    CheckValue(NodeId),
}
