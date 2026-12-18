//! Observable status and typed error report for the Bevy adapter.
//!
//! The adapter never panics on a user-level failure (stale node, removed
//! source, full capacity, surface error). It records a typed value in the
//! [`UiStatus`] resource so systems and tests can observe what happened.

use core::fmt;

use bevy_ecs::prelude::Resource;
use embedded_ui_core::layout::LayoutError;
use embedded_ui_core::{NodeId, TreeError};
use embedded_ui_render::{SurfaceError, SurfaceInfo};
use embedded_ui_widgets::{
    ActionError, BindingError, BindingId, BindingProperty, FocusError, InputError, RenderStats,
    SliderError, UiAction, UiError,
};

/// Cloneable, typed summary of a [`UiError`].
///
/// [`UiError`] itself is not `Clone` because it can hold a Taffy engine error;
/// this summary keeps the variant and the node/binding details so status
/// values can be cloned, compared and inspected after the fact.
#[derive(Clone, Debug, PartialEq)]
pub enum UiErrorKind {
    /// Retained-tree error (capacity, unknown/stale node, cycle, root).
    Tree(TreeError),
    /// Layout failed because the tree has no root.
    LayoutNoRoot,
    /// Layout failed inside the Taffy engine (message preserved as text).
    LayoutEngine(String),
    /// Surface begin/flush/end failure.
    Surface(SurfaceError),
    /// Revision binding table error (unknown id, wrong property, capacity).
    Binding(BindingError),
    /// Semantic action queue error (currently only a full queue).
    Action(ActionError),
    /// Input event queue error (a full event queue).
    Input(InputError),
    /// Programmatic focus request on a non-focusable node.
    Focus(FocusError),
    /// Invalid slider range or non-finite slider value.
    Slider(SliderError),
    /// A root already exists.
    RootAlreadySet,
    /// A builder call needed a parent but the tree has no root.
    RootNotSet,
    /// A setter targeted the wrong widget kind.
    WrongWidget {
        node: NodeId,
        expected: &'static str,
    },
}

impl UiErrorKind {
    /// Summarize a [`UiError`] without consuming it.
    pub fn of(error: &UiError) -> Self {
        match error {
            UiError::Tree(error) => Self::Tree(*error),
            UiError::Layout(error) => match error {
                LayoutError::NoRoot => Self::LayoutNoRoot,
                LayoutError::Engine(error) => Self::LayoutEngine(error.to_string()),
            },
            UiError::Surface(error) => Self::Surface(*error),
            UiError::Binding(error) => Self::Binding(*error),
            UiError::Action(error) => Self::Action(*error),
            UiError::Input(error) => Self::Input(*error),
            UiError::Focus(error) => Self::Focus(*error),
            UiError::Slider(error) => Self::Slider(*error),
            UiError::RootAlreadySet => Self::RootAlreadySet,
            UiError::RootNotSet => Self::RootNotSet,
            UiError::WrongWidget { node, expected } => Self::WrongWidget {
                node: *node,
                expected,
            },
        }
    }
}

impl fmt::Display for UiErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tree(error) => write!(f, "{error}"),
            Self::LayoutNoRoot => f.write_str("cannot lay out a tree without a root node"),
            Self::LayoutEngine(message) => write!(f, "layout engine error: {message}"),
            Self::Surface(error) => write!(f, "{error}"),
            Self::Binding(error) => write!(f, "{error}"),
            Self::Action(error) => write!(f, "{error}"),
            Self::Input(error) => write!(f, "{error}"),
            Self::Focus(error) => write!(f, "{error}"),
            Self::Slider(error) => write!(f, "{error}"),
            Self::RootAlreadySet => f.write_str("a root already exists"),
            Self::RootNotSet => f.write_str("a root node is required before adding child nodes"),
            Self::WrongWidget { node, expected } => {
                write!(f, "UI node {} is not a {expected}", node.index())
            }
        }
    }
}

impl From<&UiError> for UiErrorKind {
    fn from(error: &UiError) -> Self {
        Self::of(error)
    }
}

/// A typed failure reported by the Bevy adapter.
///
/// Stored in [`UiStatus::errors`] (bounded) and in [`PresentOutcome::Failed`].
/// None of these abort the app: the runtime keeps its damage pending and the
/// next `App::update()` retries.
#[derive(Clone, Debug, PartialEq)]
pub enum UiBridgeError {
    /// The plugin resources (`Ui`, `FrameBuffer`, bindings) are not installed.
    /// Add [`crate::EmbeddedUiPlugin`] before using the extension methods.
    MissingPlugin,
    /// `insert_ui_surface` was given a surface whose [`SurfaceInfo`] does not
    /// match the plugin's viewport/scale/format. The surface was not installed.
    SurfaceInfoMismatch {
        expected: SurfaceInfo,
        actual: SurfaceInfo,
    },
    /// The UI runtime rejected an operation.
    Runtime(UiErrorKind),
    /// A binding was registered while its source was absent (resource not
    /// inserted, entity missing, or component not on the entity). No binding
    /// was created.
    SourceUnavailable {
        property: BindingProperty,
        source: &'static str,
    },
    /// A binding source disappeared: its component was removed or its entity
    /// was despawned, or its resource was removed. The binding was retired
    /// (both the adapter entry and the runtime binding slot); the widget keeps
    /// its last value and is not damaged.
    SourceRemoved {
        node: NodeId,
        binding: BindingId,
        property: BindingProperty,
        source: &'static str,
    },
    /// A binding entry outlived its runtime binding or target node (for
    /// example because [`embedded_ui_widgets::Ui::remove_subtree`] released
    /// it). The entry was dropped; nothing was read or written through the
    /// stale id.
    StaleBinding {
        node: NodeId,
        binding: BindingId,
        property: BindingProperty,
    },
    /// An action was drained after its target node had been removed. The
    /// action was dropped; no stale node was accessed.
    StaleAction { action: UiAction },
    /// A mouse button event arrived before any logical cursor position was
    /// known. The adapter does not guess a position; the click was ignored.
    /// Feed a position with [`crate::AppUiExt::set_ui_pointer_position`] (or
    /// send `UiEvent` values directly) before pressing mouse buttons.
    PointerPositionUnavailable,
}

impl fmt::Display for UiBridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingPlugin => f.write_str(
                "embedded UI resources are missing; add EmbeddedUiPlugin before using the adapter",
            ),
            Self::SurfaceInfoMismatch { expected, actual } => write!(
                f,
                "surface info mismatch: expected {expected:?}, got {actual:?}"
            ),
            Self::Runtime(error) => write!(f, "{error}"),
            Self::SourceUnavailable { property, source } => write!(
                f,
                "source `{source}` for a {} binding is not present; no binding was created",
                property.name()
            ),
            Self::SourceRemoved {
                node,
                binding,
                property,
                source,
            } => write!(
                f,
                "source `{source}` for {} binding {}:{} on UI node {} was removed",
                property.name(),
                binding.index(),
                binding.generation(),
                node.index()
            ),
            Self::StaleBinding {
                node,
                binding,
                property,
            } => write!(
                f,
                "{} binding {}:{} on UI node {} no longer targets a live runtime binding",
                property.name(),
                binding.index(),
                binding.generation(),
                node.index()
            ),
            Self::StaleAction { action } => {
                write!(
                    f,
                    "action {action:?} targets a UI node that is no longer alive"
                )
            }
            Self::PointerPositionUnavailable => f.write_str(
                "mouse button input arrived without a tracked pointer position; call set_ui_pointer_position first",
            ),
        }
    }
}

impl std::error::Error for UiBridgeError {}

/// Outcome of the most recent Present stage.
#[derive(Clone, Debug, PartialEq)]
pub enum PresentOutcome {
    /// Present ran and committed (or had nothing to do). `stats.damage` is the
    /// plan that was transferred; an empty plan means an idle frame with no
    /// Surface calls.
    Committed(RenderStats),
    /// Layout failed in the Layout stage. Nothing was begun, painted, flushed
    /// or acknowledged; damage stays pending for a retry.
    LayoutFailed,
    /// Paint or present failed (for example a Surface error). The error is
    /// recorded, and the damage stays pending for retry.
    Failed(UiBridgeError),
}

/// Maximum number of adapter errors retained in [`UiStatus`].
pub const MAX_REPORTED_ERRORS: usize = 8;

/// Per-frame and error status produced by the embedded UI pipeline.
///
/// This resource is the Bevy-observable error channel: a surface failure is
/// visible as `status.last == Some(PresentOutcome::Failed(..))` and is also
/// retained in [`UiStatus::errors`] until overwritten or cleared. The log is
/// bounded: at most [`MAX_REPORTED_ERRORS`] entries are kept (oldest dropped,
/// [`UiStatus::dropped_errors`] counts the drops), so a failing surface cannot
/// grow memory per frame.
#[derive(Resource, Debug, Default)]
pub struct UiStatus {
    /// Number of Present stages that have run. One `App::update()` runs one.
    pub frames: u64,
    /// Outcome of the most recent Present stage.
    pub last: Option<PresentOutcome>,
    /// The most recent layout failure, cleared by a later successful Layout
    /// stage. Present reports [`PresentOutcome::LayoutFailed`] while this is
    /// set for the frame.
    pub layout_error: Option<UiErrorKind>,
    errors: Vec<UiBridgeError>,
    dropped_errors: u64,
}

impl UiStatus {
    /// Retained adapter errors, oldest first (at most
    /// [`MAX_REPORTED_ERRORS`]).
    #[inline]
    pub fn errors(&self) -> &[UiBridgeError] {
        &self.errors
    }

    /// The most recently recorded adapter error, if any.
    #[inline]
    pub fn last_error(&self) -> Option<&UiBridgeError> {
        self.errors.last()
    }

    /// Number of errors that were dropped because the error log was full.
    #[inline]
    pub fn dropped_errors(&self) -> u64 {
        self.dropped_errors
    }

    /// Clear the retained error log and the dropped counter. `frames`,
    /// `last` and `layout_error` are left alone.
    pub fn clear_errors(&mut self) {
        self.errors.clear();
        self.dropped_errors = 0;
    }

    pub(crate) fn record(&mut self, error: UiBridgeError) {
        if self.errors.len() >= MAX_REPORTED_ERRORS {
            self.errors.remove(0);
            self.dropped_errors = self.dropped_errors.saturating_add(1);
        }
        self.errors.push(error);
    }
}
