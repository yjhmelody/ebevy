#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

extern crate alloc;

pub mod damage;
pub mod geometry;
#[cfg(feature = "taffy-layout")]
pub mod layout;
pub mod style;
pub mod tree;

pub use damage::DirtyRegions;
pub use geometry::{LogicalPoint, LogicalRect, LogicalSize, PhysicalRect, PhysicalSize};
pub use style::{AlignItems, Dimension, Edges, FlexDirection, JustifyContent, LayoutStyle};
pub use tree::{LayoutChange, NodeId, TreeError, UiTree};
