#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

//! The Bevy 0.20 adapter for the ebevy embedded UI runtime. The crate-level
//! documentation is the README, which is the best starting point.

pub mod action;
pub mod binding;
pub mod ext;
pub mod handle;
pub mod input;
pub mod plugin;
pub mod status;
pub mod surface;

pub use action::{UiActionEvent, UiActionMessage};
pub use binding::UiBindings;
pub use ext::AppUiExt;
pub use handle::{UiHandle, UiNodeRef};
pub use input::UiPointerState;
pub use plugin::{EmbeddedUiPlugin, UiFrameBuffer, UiRuntime, UiSet};
pub use status::{MAX_REPORTED_ERRORS, PresentOutcome, UiBridgeError, UiErrorKind, UiStatus};
pub use surface::UiSurface;

// Crate re-exports so downstream users can name shared types through one root
// without adding their own path dependencies.
pub use embedded_ui_core;
pub use embedded_ui_render;
pub use embedded_ui_widgets;

// Re-export the runtime and render types that appear in this crate's public
// API, so an application can use one import root for the adapter surface.
pub use embedded_ui_core::{
    AlignItems, Edges, FlexDirection, JustifyContent, LayoutStyle, LogicalPoint, LogicalSize,
    NodeId, PhysicalRect,
};
pub use embedded_ui_render::{
    Color, FrameBuffer, PixelFormat, PixelWindow, Surface, SurfaceError, SurfaceInfo,
};
pub use embedded_ui_widgets::{
    ActionError, ActionId, BindingError, BindingId, BindingProperty, BindingUpdate, FocusError,
    InputError, InputReport, Key, KeyModifiers, NavigationDirection, PaintedFrame, PointerButton,
    PointerId, RenderStats, SliderError, SliderSpec, Ui, UiAction, UiBuilder, UiError, UiEvent,
    UiLimits, Widget,
};
