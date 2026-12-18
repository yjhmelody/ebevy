//! Non-Send surface storage for the Bevy adapter.
//!
//! `embedded_ui_render::Surface` has no `Send` bound: a real display driver
//! may own a thread-affine peripheral handle. The adapter therefore stores the
//! surface as a Bevy **non-send resource** ([`UiSurface`]), and the systems
//! that touch it take `NonSendMut<UiSurface>`. Bevy runs such systems on the
//! main thread; the trait stays free of a `Send` requirement and the core
//! crates stay independent of Bevy.

use embedded_ui_render::{FrameBuffer, Surface, SurfaceError, SurfaceInfo};
use embedded_ui_widgets::Ui;

/// The display sink owned by the Bevy world.
///
/// `UiSurface` is inserted as a non-send resource (it is `!Send` because
/// `Surface` is not `Send`). A `Send + Sync` surface is installed
/// automatically by [`crate::EmbeddedUiPlugin::new`]; any other surface is
/// installed with [`crate::AppUiExt::insert_ui_surface`], for example:
///
/// ```ignore
/// app.add_plugins(EmbeddedUiPlugin::deferred(info));
/// app.insert_ui_surface(SpiDisplay::open())?; // may be !Send
/// ```
pub struct UiSurface {
    surface: Box<dyn Surface>,
}

impl UiSurface {
    /// Wrap a concrete surface.
    pub fn new<S: Surface + 'static>(surface: S) -> Self {
        Self {
            surface: Box::new(surface),
        }
    }

    /// A surface that rejects every transaction with
    /// [`SurfaceError::Unavailable`]. Used until a real surface is installed
    /// (deferred / non-Send path); the failure is reported through
    /// [`crate::UiStatus`] and damage stays pending.
    pub(crate) fn missing(info: SurfaceInfo) -> Self {
        Self {
            surface: Box::new(MissingSurface { info }),
        }
    }

    pub(crate) fn from_boxed(surface: Box<dyn Surface>) -> Self {
        Self { surface }
    }

    /// Information reported by the installed surface.
    #[inline]
    pub fn info(&self) -> SurfaceInfo {
        self.surface.info()
    }

    /// Borrow the surface as a trait object.
    #[inline]
    pub fn as_surface(&self) -> &dyn Surface {
        &*self.surface
    }

    /// Mutably borrow the surface as a trait object.
    #[inline]
    pub fn as_surface_mut(&mut self) -> &mut dyn Surface {
        &mut *self.surface
    }
}

/// Placeholder sink installed by the deferred path until the host installs a
/// real surface. Every `begin`/`flush` fails with `SurfaceError::Unavailable`.
struct MissingSurface {
    info: SurfaceInfo,
}

impl Surface for MissingSurface {
    fn info(&self) -> SurfaceInfo {
        self.info
    }

    fn begin(&mut self) -> Result<(), SurfaceError> {
        Err(SurfaceError::Unavailable)
    }

    fn flush(
        &mut self,
        _region: embedded_ui_core::PhysicalRect,
        _pixels: embedded_ui_render::PixelWindow<'_>,
    ) -> Result<(), SurfaceError> {
        Err(SurfaceError::Unavailable)
    }
}

/// The surface info the plugin's `Ui` and `FrameBuffer` imply.
pub(crate) fn expected_info(ui: &Ui, frame_buffer: &FrameBuffer) -> SurfaceInfo {
    SurfaceInfo {
        physical_size: frame_buffer.size(),
        logical_size: ui.viewport(),
        scale: ui.scale(),
        format: frame_buffer.format(),
    }
}

/// Check that a surface matches the configured target before it is installed.
pub(crate) fn check_surface_matches(
    info: SurfaceInfo,
    ui: &Ui,
    frame_buffer: &FrameBuffer,
) -> Result<(), (SurfaceInfo, SurfaceInfo)> {
    let expected = expected_info(ui, frame_buffer);
    if info == expected {
        Ok(())
    } else {
        Err((expected, info))
    }
}
