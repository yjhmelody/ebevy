//! Bevy input → [`UiEvent`] bridge, scheduled in [`crate::UiSet::Input`].
//!
//! The adapter consumes Bevy's input **messages** (`KeyboardInput`,
//! `MouseButtonInput`, `TouchInput`) from `bevy_input` and normalizes them into
//! runtime events:
//!
//! - `KeyboardInput` → `KeyDown`/`KeyUp` for Tab, Enter/NumpadEnter, Space,
//!   Escape and the four arrow keys (mapped from the physical `KeyCode`, so
//!   layout changes do not move controls). Modifier state is read from
//!   `ButtonInput<KeyCode>` when the app has `bevy_input::InputPlugin`.
//! - `TouchInput` → pointer events (`Started` → down, `Moved` → move, `Ended`
//!   → up, `Canceled` → cancel) with a touch-derived [`PointerId`].
//! - `MouseButtonInput` (left button only) → pointer down/up at the tracked
//!   logical cursor position.
//!
//! # Where does the cursor position come from?
//!
//! `bevy_input` has no absolute cursor-position message: in Bevy 0.20 that
//! lives in `bevy_window::CursorMoved` (which wins the cursor position from the
//! windowing backend). This adapter deliberately does **not** depend on
//! `bevy_window`/`bevy_winit`; a windowed host forwards the logical cursor
//! position with [`crate::AppUiExt::set_ui_pointer_position`] (which also
//! enqueues a primary-pointer move), or sends complete [`UiEvent`] values with
//! [`crate::AppUiExt::queue_ui_event`]. Raw `MouseMotion` deltas are not used:
//! they are unfiltered physical deltas, not a logical UI cursor position.
//!
//! Touch positions are treated as UI **logical** coordinates, like all
//! `UiEvent` positions; a host whose surface does not match the window's
//! logical space must convert before sending messages or use `queue_ui_event`.
//!
//! If a mouse button message arrives while no pointer position is tracked, the
//! adapter records [`crate::UiBridgeError::PointerPositionUnavailable`] in
//! [`crate::UiStatus`] and ignores the button; it never guesses a position.

use bevy_ecs::prelude::*;
use bevy_input::keyboard::{KeyCode, KeyboardInput};
use bevy_input::mouse::{MouseButton, MouseButtonInput};
use bevy_input::touch::{TouchInput, TouchPhase};
use bevy_input::{ButtonInput, ButtonState};
use embedded_ui_core::LogicalPoint;
use embedded_ui_widgets::{Key, KeyModifiers, PointerButton, PointerId, UiError, UiEvent};

use crate::plugin::{UiFrameState, UiRuntime};
use crate::status::{UiBridgeError, UiErrorKind, UiStatus};

/// The logical cursor position the adapter uses for mouse button events.
///
/// `bevy_input` carries mouse buttons without a position. A host updates this
/// resource (and the runtime hover state) with
/// [`crate::AppUiExt::set_ui_pointer_position`]; in a headless or custom
/// integration it may also be written directly with [`Self::set`]. `None`
/// means "no cursor position is known", in which case mouse button input is
/// ignored and reported as
/// [`crate::UiBridgeError::PointerPositionUnavailable`].
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct UiPointerState {
    position: Option<LogicalPoint>,
}

impl UiPointerState {
    /// The tracked logical position, if any.
    #[inline]
    pub fn position(&self) -> Option<LogicalPoint> {
        self.position
    }

    /// Set the tracked logical position.
    #[inline]
    pub fn set(&mut self, position: LogicalPoint) {
        self.position = Some(position);
    }

    /// Forget the tracked position (for example after the cursor left).
    #[inline]
    pub fn clear(&mut self) {
        self.position = None;
    }
}

/// Map the physical key codes the runtime understands; anything else is
/// ignored (no text input / IME in v0).
fn map_key(code: KeyCode) -> Option<Key> {
    Some(match code {
        KeyCode::Tab => Key::Tab,
        KeyCode::Enter | KeyCode::NumpadEnter => Key::Enter,
        KeyCode::Space => Key::Space,
        KeyCode::Escape => Key::Escape,
        KeyCode::ArrowLeft => Key::ArrowLeft,
        KeyCode::ArrowRight => Key::ArrowRight,
        KeyCode::ArrowUp => Key::ArrowUp,
        KeyCode::ArrowDown => Key::ArrowDown,
        _ => return None,
    })
}

fn key_modifiers(keys: Option<&ButtonInput<KeyCode>>) -> KeyModifiers {
    let Some(keys) = keys else {
        return KeyModifiers::NONE;
    };
    KeyModifiers {
        shift: keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight),
        ctrl: keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight),
        alt: keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight),
    }
}

fn record_enqueue_error(ui: &mut UiRuntime, status: &mut UiStatus, event: UiEvent) {
    if let Err(error) = ui.enqueue_event(event) {
        status.record(UiBridgeError::Runtime(UiErrorKind::of(&error)));
    }
}

/// `UiSet::Input`: drain Bevy's input messages into `UiEvent`s, then process
/// the runtime queue (hit test, capture, focus, action emission).
///
/// The system runs after `bevy_input::InputSystems` so `ButtonInput<KeyCode>`
/// (used for Shift/Ctrl/Alt) reflects this frame's keyboard messages. It runs
/// before `UiSet::Actions`, so a `Click`/`ValueChanged` emitted here is
/// delivered to observers in the same `App::update()`.
///
/// Errors are typed and recorded in [`UiStatus`]; none of them panic or abort
/// the app. A layout failure inside `process_events` leaves the queued events
/// untouched and no spatial event is dispatched; the `UiSet::Layout` stage
/// reports the layout failure and the next update retries.
// A Bevy system parameter list is naturally wide: the three input message
// readers, the modifier resource, the cursor state and the UI/status state.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bevy_input_to_ui(
    mut keyboard: MessageReader<KeyboardInput>,
    mut mouse_buttons: MessageReader<MouseButtonInput>,
    mut touches: MessageReader<TouchInput>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    pointer: Res<UiPointerState>,
    mut ui: ResMut<UiRuntime>,
    mut frame: ResMut<UiFrameState>,
    mut status: ResMut<UiStatus>,
) {
    let modifiers = key_modifiers(keys.as_deref());

    for input in keyboard.read() {
        let Some(key) = map_key(input.key_code) else {
            continue;
        };
        let event = match input.state {
            ButtonState::Pressed => UiEvent::KeyDown {
                key,
                modifiers,
                repeat: input.repeat,
            },
            ButtonState::Released => UiEvent::KeyUp { key, modifiers },
        };
        record_enqueue_error(&mut ui, &mut status, event);
    }

    for input in touches.read() {
        let pointer = PointerId::touch(input.id);
        let position = LogicalPoint::new(input.position.x, input.position.y);
        let event = match input.phase {
            TouchPhase::Started => UiEvent::PointerDown {
                pointer,
                button: PointerButton::Primary,
                position,
            },
            TouchPhase::Moved => UiEvent::PointerMove { pointer, position },
            TouchPhase::Ended => UiEvent::PointerUp {
                pointer,
                button: PointerButton::Primary,
                position,
            },
            TouchPhase::Canceled => UiEvent::PointerCancel { pointer },
        };
        record_enqueue_error(&mut ui, &mut status, event);
    }

    for input in mouse_buttons.read() {
        if input.button != MouseButton::Left {
            continue;
        }
        let Some(position) = pointer.position() else {
            status.record(UiBridgeError::PointerPositionUnavailable);
            continue;
        };
        let event = match input.state {
            ButtonState::Pressed => UiEvent::PointerDown {
                pointer: PointerId::MOUSE,
                button: PointerButton::Primary,
                position,
            },
            ButtonState::Released => UiEvent::PointerUp {
                pointer: PointerId::MOUSE,
                button: PointerButton::Primary,
                position,
            },
        };
        record_enqueue_error(&mut ui, &mut status, event);
    }

    let layout_runs_before = ui.layout_runs();
    let result = ui.process_events();
    // The layout may have run before a later event returned an error (for
    // example a full action queue). Count it from the runtime counter instead
    // of relying on the successful InputReport only.
    if ui.layout_runs() > layout_runs_before {
        frame.input_layout_ran = true;
    }
    match result {
        Ok(_report) => {}
        Err(UiError::Layout(_)) => {
            // `ensure_layout` failed before any event was consumed: no spatial
            // input was dispatched and the queue is intact. The Layout stage
            // reports the failure and Present skips the frame.
        }
        Err(error) => {
            // Action/input queue full: the triggering event was consumed with
            // consistent input state and the remaining events stay queued.
            status.record(UiBridgeError::Runtime(UiErrorKind::of(&error)));
        }
    }
}
