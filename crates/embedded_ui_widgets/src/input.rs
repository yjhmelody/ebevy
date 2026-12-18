//! Platform-neutral input events, the bounded input queue's result types and
//! keyboard navigation vocabulary for the v0 runtime.
//!
//! The runtime never polls a window, reads a clock or blocks. A host (the
//! Bevy adapter in `bevy_embedded_ui`, an MCU application, a test) normalizes
//! platform input into [`UiEvent`] values in **logical** pixels, enqueues them
//! with [`crate::Ui::enqueue_event`] and lets [`crate::Ui::process_events`]
//! dispatch them. Pointer events carry a [`LogicalPoint`]; the host is
//! responsible for converting physical window pixels to the UI's logical
//! coordinate space (the surface `scale` is only applied to geometry/damage,
//! never to event coordinates a second time).
//!
//! Touch is a pointer alias in v0: [`UiEvent::touch_start`] /
//! [`UiEvent::touch_move`] / [`UiEvent::touch_end`] / [`UiEvent::touch_cancel`]
//! build ordinary pointer events whose id is [`PointerId::touch`]. The mouse
//! pointer is [`PointerId::MOUSE`]. Only the primary button and one captured
//! pointer at a time are interpreted; a second pointer's down is ignored until
//! the first capture ends (no multi-touch gestures in v0).

use core::fmt;

use embedded_ui_core::{LogicalPoint, NodeId};

/// Identifies one pointing device / finger.
///
/// [`PointerId::MOUSE`] is the primary mouse pointer; touch contacts use
/// [`PointerId::touch`] so a finger can never alias the mouse capture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PointerId(pub u32);

impl PointerId {
    /// The primary mouse pointer.
    pub const MOUSE: Self = Self(0);

    /// Pointer id for touch contact `id` (`0` maps to `1`, so it never equals
    /// [`Self::MOUSE`]).
    #[inline]
    pub const fn touch(id: u64) -> Self {
        Self((id as u32).wrapping_add(1))
    }

    #[inline]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Which pointer button produced a down/up event.
///
/// Only [`PointerButton::Primary`] drives capture, focus, activation and
/// slider dragging in v0; other buttons are reported to the runtime but
/// ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointerButton {
    /// Left mouse button / primary touch contact.
    Primary,
    /// Any non-primary button. Ignored by v0 interaction.
    Secondary,
}

/// Normalized keyboard keys understood by v0 focus and slider navigation.
///
/// A platform that does not expose a key simply does not send it. Text entry,
/// IME and character composition are out of scope for v0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Moves focus to the next (or, with Shift, previous) focusable node.
    Tab,
    /// Activates a focused button.
    Enter,
    /// Activates a focused button.
    Space,
    /// Clears focus (the neutral state); does not cancel a pointer capture.
    Escape,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
}

/// Modifier state carried by key events.
///
/// Only Shift changes runtime behaviour in v0: it reverses Tab order. The
/// remaining flags are carried for hosts and future bindings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct KeyModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl KeyModifiers {
    pub const NONE: Self = Self {
        shift: false,
        ctrl: false,
        alt: false,
    };
    pub const SHIFT: Self = Self {
        shift: true,
        ctrl: false,
        alt: false,
    };

    #[inline]
    pub const fn is_shift(self) -> bool {
        self.shift
    }
}

/// One normalized input event. Coordinates are logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UiEvent {
    /// A pointer moved without a button state change. Consecutive moves for
    /// the same pointer may be coalesced by the queue.
    PointerMove {
        pointer: PointerId,
        position: LogicalPoint,
    },
    /// A pointer button went down at `position`.
    PointerDown {
        pointer: PointerId,
        button: PointerButton,
        position: LogicalPoint,
    },
    /// A pointer button went up at `position`.
    PointerUp {
        pointer: PointerId,
        button: PointerButton,
        position: LogicalPoint,
    },
    /// The input source cancelled the pointer sequence (for example a touch
    /// system cancel). Ends a capture without a click.
    PointerCancel { pointer: PointerId },
    /// The pointer left the window/surface. Ends a capture without a click
    /// and clears hover.
    PointerLeave { pointer: PointerId },
    /// A key went down. `repeat` is true for auto-repeat events.
    KeyDown {
        key: Key,
        modifiers: KeyModifiers,
        repeat: bool,
    },
    /// A key went up.
    KeyUp { key: Key, modifiers: KeyModifiers },
}

impl UiEvent {
    /// Primary-pointer move to `(x, y)` in logical pixels.
    pub const fn pointer_move(x: f32, y: f32) -> Self {
        Self::PointerMove {
            pointer: PointerId::MOUSE,
            position: LogicalPoint::new(x, y),
        }
    }

    /// Primary-pointer primary-button down at `(x, y)`.
    pub const fn pointer_down(x: f32, y: f32) -> Self {
        Self::PointerDown {
            pointer: PointerId::MOUSE,
            button: PointerButton::Primary,
            position: LogicalPoint::new(x, y),
        }
    }

    /// Primary-pointer primary-button up at `(x, y)`.
    pub const fn pointer_up(x: f32, y: f32) -> Self {
        Self::PointerUp {
            pointer: PointerId::MOUSE,
            button: PointerButton::Primary,
            position: LogicalPoint::new(x, y),
        }
    }

    /// Cancel the primary pointer sequence.
    pub const fn pointer_cancel() -> Self {
        Self::PointerCancel {
            pointer: PointerId::MOUSE,
        }
    }

    /// The primary pointer left the window/surface.
    pub const fn pointer_leave() -> Self {
        Self::PointerLeave {
            pointer: PointerId::MOUSE,
        }
    }

    /// Touch start (a pointer alias for [`Self::PointerDown`]).
    pub const fn touch_start(id: u64, x: f32, y: f32) -> Self {
        Self::PointerDown {
            pointer: PointerId::touch(id),
            button: PointerButton::Primary,
            position: LogicalPoint::new(x, y),
        }
    }

    /// Touch move (a pointer alias for [`Self::PointerMove`]).
    pub const fn touch_move(id: u64, x: f32, y: f32) -> Self {
        Self::PointerMove {
            pointer: PointerId::touch(id),
            position: LogicalPoint::new(x, y),
        }
    }

    /// Touch end (a pointer alias for [`Self::PointerUp`]).
    pub const fn touch_end(id: u64, x: f32, y: f32) -> Self {
        Self::PointerUp {
            pointer: PointerId::touch(id),
            button: PointerButton::Primary,
            position: LogicalPoint::new(x, y),
        }
    }

    /// Touch cancel (a pointer alias for [`Self::PointerCancel`]).
    pub const fn touch_cancel(id: u64) -> Self {
        Self::PointerCancel {
            pointer: PointerId::touch(id),
        }
    }

    /// Key down without modifiers and without auto-repeat.
    pub const fn key_down(key: Key) -> Self {
        Self::KeyDown {
            key,
            modifiers: KeyModifiers::NONE,
            repeat: false,
        }
    }

    /// Key down with explicit modifiers and repeat flag.
    pub const fn key_down_with(key: Key, modifiers: KeyModifiers, repeat: bool) -> Self {
        Self::KeyDown {
            key,
            modifiers,
            repeat,
        }
    }

    /// Key up without modifiers.
    pub const fn key_up(key: Key) -> Self {
        Self::KeyUp {
            key,
            modifiers: KeyModifiers::NONE,
        }
    }

    /// The pointer this event belongs to, if it is a pointer event.
    pub const fn pointer_id(self) -> Option<PointerId> {
        match self {
            Self::PointerMove { pointer, .. }
            | Self::PointerDown { pointer, .. }
            | Self::PointerUp { pointer, .. }
            | Self::PointerCancel { pointer }
            | Self::PointerLeave { pointer } => Some(pointer),
            Self::KeyDown { .. } | Self::KeyUp { .. } => None,
        }
    }

    /// The logical position of a move/down/up event.
    pub const fn position(self) -> Option<LogicalPoint> {
        match self {
            Self::PointerMove { position, .. }
            | Self::PointerDown { position, .. }
            | Self::PointerUp { position, .. } => Some(position),
            Self::PointerCancel { .. }
            | Self::PointerLeave { .. }
            | Self::KeyDown { .. }
            | Self::KeyUp { .. } => None,
        }
    }

    /// Whether this event is spatial (pointer movement/buttons). Keyboard
    /// events are not spatial and do not depend on pointer coordinates.
    pub const fn is_spatial(self) -> bool {
        !matches!(self, Self::KeyDown { .. } | Self::KeyUp { .. })
    }
}

/// Horizontal/vertical focus navigation direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NavigationDirection {
    Left,
    Right,
    Up,
    Down,
}

impl NavigationDirection {
    /// The arrow key that requests this direction.
    #[inline]
    pub const fn key(self) -> Key {
        match self {
            Self::Left => Key::ArrowLeft,
            Self::Right => Key::ArrowRight,
            Self::Up => Key::ArrowUp,
            Self::Down => Key::ArrowDown,
        }
    }
}

/// Typed failure of the bounded input event queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputError {
    /// The queue is full; the event was not enqueued. Consecutive pointer
    /// moves for the same pointer are coalesced and do not hit this limit.
    QueueFull {
        /// The configured capacity (`UiLimits::max_events`).
        capacity: usize,
    },
}

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::QueueFull { capacity } => {
                write!(f, "UI input event queue is full (capacity {capacity})")
            }
        }
    }
}

impl core::error::Error for InputError {}

/// What one [`crate::Ui::process_events`] call did.
///
/// `layout_ran` reports whether the `ensure_layout` step before hit testing
/// actually executed a layout pass. `focus`, `hover` and `capture` are the
/// input state after the last processed event (an event that failed emission
/// of a semantic action still leaves the input state consistent).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputReport {
    /// Number of queued events consumed by this call.
    pub events: usize,
    /// Whether the layout guard ran a layout pass before dispatching.
    pub layout_ran: bool,
    /// Semantic actions successfully enqueued while processing these events.
    pub actions_emitted: usize,
    /// Focused node after processing.
    pub focus: Option<NodeId>,
    /// Hovered (enabled interactive) node after processing.
    pub hover: Option<NodeId>,
    /// Node holding the pointer capture after processing.
    pub capture: Option<NodeId>,
}
