//! The Bevy plugin, its resources and the per-frame UI pipeline.
//!
//! # Schedule
//!
//! The adapter adds one named [`UiSet`] per stage. Only two schedules are
//! touched:
//!
//! ```text
//! PreUpdate:  UiSet::Input -> UiSet::Actions
//! Update:     (user systems; UiSet::User is an optional label inside Update)
//! PostUpdate: UiSet::Bind -> UiSet::Layout -> UiSet::Paint -> UiSet::Present -> UiSet::Ack
//! ```
//!
//! * `UiSet::Input` (PreUpdate) runs the default `bevy_input` adapter: it
//!   drains `KeyboardInput` / `MouseButtonInput` / `TouchInput` messages into
//!   the runtime event queue, then calls `Ui::process_events()` (ensure layout
//!   → hit test → capture/focus → semantic actions). It runs after
//!   `bevy_input::InputSystems` and before [`UiSet::Actions`].
//! * `UiSet::Actions` (PreUpdate) prunes stale [`crate::UiNodeRef`] links and
//!   drains the runtime action queue into Bevy observers/messages. The same
//!   cleanup runs again in `UiSet::Ack`, so a node removed by a user system
//!   later in the frame has its stale links pruned by the end of that frame.
//! * `UiSet::User` (Update) is an optional set for user systems that change
//!   application resources. Plain `Update` systems need no set: Bevy runs all
//!   of `Update` before `PostUpdate`, so user changes are always visible to
//!   the binding stage of the same frame.
//! * `UiSet::Bind` evaluates only bindings whose Bevy source changed.
//! * `UiSet::Layout` calls `Ui::sync()` — the only layout entry point.
//! * `UiSet::Paint` calls `Ui::begin_paint()` — begins the Surface transaction
//!   and paints damage into the `FrameBuffer`.
//! * `UiSet::Present` calls `Ui::present_painted()` — flushes, ends and (only
//!   on success) acknowledges damage.
//! * `UiSet::Ack` runs after Present. Damage acknowledgement itself happens
//!   inside `present_painted` on a successful `Surface::end`; `Ack` is the
//!   ordered stage for user systems that want to observe the committed frame
//!   (0005 will use it for one-shot input state).
//!
//! The PostUpdate sets are chained explicitly; the order does not rely on
//! Bevy's implicit scheduling or on users writing `.before/.after`.

use std::ops::{Deref, DerefMut};
use std::sync::Mutex;

use bevy_app::{App, Plugin, PostUpdate, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_input::keyboard::KeyboardInput;
use bevy_input::mouse::MouseButtonInput;
use bevy_input::touch::TouchInput;
use embedded_ui_render::{FrameBuffer, Surface, SurfaceInfo};
use embedded_ui_widgets::{PaintedFrame, Ui, UiLimits};

use crate::action::dispatch_actions;
use crate::binding::UiBindings;
use crate::handle::prune_stale_node_refs;
use crate::input::{UiPointerState, bevy_input_to_ui};
use crate::status::{PresentOutcome, UiBridgeError, UiErrorKind, UiStatus};
use crate::surface::{UiSurface, expected_info};

/// Bevy resource owning the retained UI runtime (`embedded_ui_widgets::Ui`).
///
/// `Ui` lives in the shared crate, which must not depend on Bevy, so the
/// adapter wraps it in this newtype to implement Bevy's `Resource` trait.
/// `Deref`/`DerefMut` give direct access to the runtime methods:
/// `ResMut<UiRuntime>` can call `set_text`, `sync`, `remove_subtree`, ...
#[derive(Resource)]
pub struct UiRuntime(pub Ui);

impl UiRuntime {
    /// Wrap a runtime.
    pub fn new(ui: Ui) -> Self {
        Self(ui)
    }
}

impl Deref for UiRuntime {
    type Target = Ui;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for UiRuntime {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Ui> for UiRuntime {
    fn from(ui: Ui) -> Self {
        Self(ui)
    }
}

/// Bevy resource owning the software pixel target (`FrameBuffer`).
///
/// Like [`UiRuntime`] this is a newtype because the shared render crate does
/// not depend on Bevy and cannot implement `Resource` itself.
#[derive(Resource)]
pub struct UiFrameBuffer(pub FrameBuffer);

impl UiFrameBuffer {
    /// Wrap a frame buffer.
    pub fn new(frame_buffer: FrameBuffer) -> Self {
        Self(frame_buffer)
    }
}

impl Deref for UiFrameBuffer {
    type Target = FrameBuffer;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for UiFrameBuffer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<FrameBuffer> for UiFrameBuffer {
    fn from(frame_buffer: FrameBuffer) -> Self {
        Self(frame_buffer)
    }
}

/// Named stages of the embedded UI pipeline.
///
/// See the module docs for the schedule each variant lives in and the exact
/// order. User systems may join any set to be ordered with the pipeline; the
/// only stages with default systems are `Input`, `Actions`, `Bind`, `Layout`,
/// `Paint` and `Present` (plus stale-link cleanup in `Ack`).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiSet {
    /// `PreUpdate`: the `bevy_input` adapter (keyboard/mouse/touch messages →
    /// runtime event queue → hit test/capture/focus → semantic actions). Runs
    /// after `bevy_input::InputSystems` and before [`Self::Actions`].
    Input,
    /// `PreUpdate`: stale `UiNodeRef` cleanup, then action dispatch
    /// (runtime queue → `UiActionEvent` observers and `UiActionMessage`s).
    Actions,
    /// `Update`: optional label for user systems that modify resources or
    /// the UI. Every ordinary `Update` system also runs before the PostUpdate
    /// stages.
    User,
    /// `PostUpdate`: evaluate changed-source bindings.
    Bind,
    /// `PostUpdate`: `Ui::sync()` — the single layout entry point.
    Layout,
    /// `PostUpdate`: `Ui::begin_paint()` — begin the Surface transaction and
    /// paint damage into the `FrameBuffer`.
    Paint,
    /// `PostUpdate`: `Ui::present_painted()` — flush, end, acknowledge.
    Present,
    /// `PostUpdate`: runs after the frame was presented (or failed).
    Ack,
}

/// The embedded UI plugin.
///
/// `EmbeddedUiPlugin::new(surface)` installs:
///
/// - `Ui` (viewport/scale/limits from the surface's [`SurfaceInfo`]),
/// - `FrameBuffer` (physical size and pixel format from the same info),
/// - `UiSurface` as a **non-send** resource (the `Surface` trait has no `Send`
///   bound),
/// - `UiBindings`, `UiStatus` and the internal frame state,
/// - the [`UiActionMessage`](crate::UiActionMessage) message type,
/// - the named [`UiSet`] schedule and the default pipeline systems.
///
/// # Surfaces that are not `Send`
///
/// The core `Surface` trait is deliberately free of `Send`. The plugin never
/// adds that bound: every surface is stored in a non-send Bevy resource
/// (`UiSurface`), and the systems that touch it use `NonSendMut<UiSurface>`
/// (Bevy runs them on the main thread).
///
/// - `EmbeddedUiPlugin::new(surface)` is the convenience constructor for
///   surfaces that happen to be `Send` (for example a software framebuffer
///   surface). The value is moved into the plugin and installed in `build`.
/// - For a `!Send` surface (a raw peripheral handle, an `Rc<RefCell<_>>`
///   recorder, ...) construct the plugin with
///   [`EmbeddedUiPlugin::deferred`] and install the surface with
///   [`crate::AppUiExt::insert_ui_surface`]:
///
/// ```ignore
/// app.add_plugins(EmbeddedUiPlugin::deferred(info));
/// app.insert_ui_surface(SpiDisplay::open())?; // may be !Send
/// ```
///
/// The deferred path installs a placeholder that returns
/// `SurfaceError::Unavailable` from `begin` until a surface is installed; the
/// failure is reported through [`UiStatus`], damage stays pending, and no
/// panic occurs.
pub struct EmbeddedUiPlugin {
    info: SurfaceInfo,
    limits: UiLimits,
    surface: Mutex<Option<Box<dyn Surface + Send>>>,
}

impl EmbeddedUiPlugin {
    /// Plugin for a `Send` surface. The surface's [`SurfaceInfo`] determines
    /// the `Ui` viewport/scale and the `FrameBuffer` physical size/format.
    pub fn new<S: Surface + Send + 'static>(surface: S) -> Self {
        let info = surface.info();
        Self {
            info,
            limits: UiLimits::default(),
            surface: Mutex::new(Some(Box::new(surface))),
        }
    }

    /// Plugin for a surface installed separately (the non-Send path).
    ///
    /// `info` must describe the viewport/scale/format of the surface that
    /// will be installed with [`crate::AppUiExt::insert_ui_surface`]; that
    /// method rejects a mismatched [`SurfaceInfo`]. Until a surface is
    /// installed, every damaged frame fails with `SurfaceError::Unavailable`
    /// and keeps its damage.
    pub fn deferred(info: SurfaceInfo) -> Self {
        Self {
            info,
            limits: UiLimits::default(),
            surface: Mutex::new(None),
        }
    }

    /// Override the runtime limits (node/binding capacity).
    #[must_use]
    pub fn with_limits(mut self, limits: UiLimits) -> Self {
        self.limits = limits;
        self
    }

    /// The [`SurfaceInfo`] (viewport/scale/format) the plugin was built with.
    pub fn surface_info(&self) -> SurfaceInfo {
        self.info
    }

    /// The runtime limits the plugin will use for its `Ui`.
    pub fn ui_limits(&self) -> UiLimits {
        self.limits
    }
}

impl std::fmt::Debug for EmbeddedUiPlugin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmbeddedUiPlugin")
            .field("info", &self.info)
            .field("limits", &self.limits)
            .field(
                "has_surface",
                &self.surface.lock().map(|s| s.is_some()).unwrap_or(false),
            )
            .finish()
    }
}

impl Plugin for EmbeddedUiPlugin {
    fn build(&self, app: &mut App) {
        let info = self.info;
        let ui = Ui::with_scale_and_limits(info.logical_size, info.scale, self.limits);
        let physical = ui.physical_size();
        let frame_buffer = FrameBuffer::new(physical.width, physical.height, info.format);
        let expected = expected_info(&ui, &frame_buffer);

        app.insert_resource(UiRuntime(ui))
            .insert_resource(UiFrameBuffer(frame_buffer))
            .insert_resource(UiStatus::default())
            .insert_resource(UiBindings::default())
            .insert_resource(UiPointerState::default())
            .insert_resource(UiFrameState::default())
            .add_message::<crate::action::UiActionMessage>()
            // Idempotent: `bevy_input::InputPlugin` may have registered these
            // already. Registering them here lets a headless app feed input
            // messages without adding the whole `InputPlugin`; add
            // `InputPlugin` in a real app so `ButtonInput<KeyCode>` (modifier
            // state) is populated.
            .add_message::<KeyboardInput>()
            .add_message::<MouseButtonInput>()
            .add_message::<TouchInput>();

        // Take the surface out of whichever storage the constructor used.
        // A second `build` of the same plugin value (for another App) falls
        // back to the placeholder / already-installed surface.
        let pending = self.surface.lock().ok().and_then(|mut guard| guard.take());
        match pending {
            Some(surface) => {
                app.insert_non_send(UiSurface::from_boxed(surface));
            }
            None => {
                if app.world().get_non_send::<UiSurface>().is_none() {
                    app.insert_non_send(UiSurface::missing(expected));
                }
            }
        }

        app.configure_sets(PreUpdate, (UiSet::Input, UiSet::Actions).chain())
            .configure_sets(
                PostUpdate,
                (
                    UiSet::Bind,
                    UiSet::Layout,
                    UiSet::Paint,
                    UiSet::Present,
                    UiSet::Ack,
                )
                    .chain(),
            )
            .add_systems(
                PreUpdate,
                (prune_stale_node_refs, dispatch_actions)
                    .chain()
                    .in_set(UiSet::Actions),
            )
            // Order after bevy_input's own systems so modifier state
            // (`ButtonInput<KeyCode>`) is current when key events are mapped.
            .add_systems(
                PreUpdate,
                bevy_input_to_ui
                    .in_set(UiSet::Input)
                    .after(bevy_input::InputSystems),
            )
            .add_systems(PostUpdate, ensure_layout.in_set(UiSet::Layout))
            .add_systems(PostUpdate, paint_frame.in_set(UiSet::Paint))
            .add_systems(PostUpdate, present_frame.in_set(UiSet::Present))
            // Remove `UiNodeRef`s whose node was removed by a user Update/
            // PostUpdate system after the Actions-stage cleanup already ran.
            .add_systems(PostUpdate, prune_stale_node_refs.in_set(UiSet::Ack));
    }
}

/// True once the plugin's resources are installed.
pub(crate) fn require_plugin(app: &App) -> Result<(), UiBridgeError> {
    if app.world().contains_resource::<UiRuntime>()
        && app.world().contains_resource::<UiFrameBuffer>()
        && app.world().contains_resource::<UiBindings>()
    {
        Ok(())
    } else {
        Err(UiBridgeError::MissingPlugin)
    }
}

/// Per-frame hand-off between Layout, Paint and Present. Not part of the
/// public API; observable results live in [`UiStatus`].
#[derive(Resource, Default)]
pub(crate) struct UiFrameState {
    /// Set by Layout; false means `Ui::sync()` failed this frame.
    layout_ok: bool,
    /// Whether the Layout stage's `Ui::sync()` actually ran a layout pass.
    /// Paint's `begin_paint` sees no layout-dirty state (Layout already
    /// consumed it), so Present ORs this into `RenderStats::layout_ran`.
    layout_ran: bool,
    /// Whether the Input stage's `ensure_layout` ran a layout pass this frame
    /// (hit testing may need layout before Bind/Layout run). Also ORed into
    /// `RenderStats::layout_ran` by Present.
    pub(crate) input_layout_ran: bool,
    /// Painted-but-not-yet-presented frame, taken by Present.
    painted: Option<PaintedFrame>,
    /// Failure from `Ui::begin_paint` (for example a Surface `begin` error),
    /// recorded by Paint and turned into `PresentOutcome::Failed` by Present.
    paint_error: Option<UiBridgeError>,
}

/// `UiSet::Layout`: the single layout entry point. Consumes invalidations
/// into damage; on failure leaves dirty state and previous bounds intact so
/// Present skips the frame and the next update retries.
fn ensure_layout(
    mut ui: ResMut<UiRuntime>,
    mut frame: ResMut<UiFrameState>,
    mut status: ResMut<UiStatus>,
) {
    frame.painted = None;
    frame.paint_error = None;
    frame.layout_ran = false;
    let runs_before = ui.layout_runs();
    match ui.sync() {
        Ok(()) => {
            frame.layout_ok = true;
            frame.layout_ran = ui.layout_runs() > runs_before;
            status.layout_error = None;
        }
        Err(error) => {
            frame.layout_ok = false;
            status.layout_error = Some(UiErrorKind::of(&error));
        }
    }
}

/// `UiSet::Paint`: begin the Surface transaction and paint damage into the
/// frame buffer. `Ui::begin_paint` keeps the 0003 semantics: a failed
/// `Surface::begin` happens before any paint and leaves damage pending; a
/// successful `begin` starts a transaction that Present must finish.
fn paint_frame(
    mut ui: ResMut<UiRuntime>,
    mut frame_buffer: ResMut<UiFrameBuffer>,
    mut surface: NonSendMut<UiSurface>,
    mut frame: ResMut<UiFrameState>,
    mut status: ResMut<UiStatus>,
) {
    if !frame.layout_ok {
        return;
    }
    match ui.begin_paint(&mut frame_buffer.0, surface.as_surface_mut()) {
        Ok(painted) => frame.painted = Some(painted),
        Err(error) => {
            let report = UiBridgeError::Runtime(UiErrorKind::of(&error));
            status.record(report.clone());
            frame.paint_error = Some(report);
        }
    }
}

/// `UiSet::Present`: flush, end and acknowledge through the 0003 presenter.
///
/// The outcome is stored in [`UiStatus::last`]: `Committed(stats)` on success
/// (possibly idle with an empty damage plan), `LayoutFailed` when Layout
/// failed, or `Failed(error)` for a Surface/other runtime error. Surface
/// errors are also retained in [`UiStatus::errors`] (bounded).
fn present_frame(
    mut ui: ResMut<UiRuntime>,
    mut frame_buffer: ResMut<UiFrameBuffer>,
    mut surface: NonSendMut<UiSurface>,
    mut frame: ResMut<UiFrameState>,
    mut status: ResMut<UiStatus>,
) {
    status.frames = status.frames.saturating_add(1);
    // `Input` may already have run a layout pass before the Layout stage saw
    // it; take the flag before any early return so it never leaks to a later
    // frame.
    let input_layout_ran = core::mem::take(&mut frame.input_layout_ran);

    if !frame.layout_ok {
        frame.painted = None;
        frame.paint_error = None;
        status.last = Some(PresentOutcome::LayoutFailed);
        return;
    }
    if let Some(error) = frame.paint_error.take() {
        frame.painted = None;
        status.last = Some(PresentOutcome::Failed(error));
        return;
    }

    let outcome = match frame.painted.take() {
        Some(painted) => ui.present_painted(&frame_buffer.0, surface.as_surface_mut(), painted),
        None => {
            // Paint did not run before Present (the default schedule always
            // runs it first). Fall back to the single-call writer in the 0003
            // runtime so a reordered user schedule still presents correctly.
            ui.render(&mut frame_buffer.0, surface.as_surface_mut())
        }
    };

    let last = match outcome {
        Ok(mut stats) => {
            // Layout (and a hypothetical content-loss full repaint inside
            // `begin_paint`) may already have run before this stage.
            stats.layout_ran |= frame.layout_ran || input_layout_ran;
            PresentOutcome::Committed(stats)
        }
        Err(error) => {
            let report = UiBridgeError::Runtime(UiErrorKind::of(&error));
            status.record(report.clone());
            PresentOutcome::Failed(report)
        }
    };
    status.last = Some(last);
}
