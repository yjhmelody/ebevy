//! Display sink contract.
//!
//! A Surface owns physical display buffers and their transfer lifetime. It
//! knows nothing about widgets or layout; the runtime only hands it a physical
//! rectangle plus a [`PixelWindow`]. Damage is acknowledged by the runtime
//! only after `end` succeeds.

use core::fmt;

use embedded_ui_core::{LogicalSize, PhysicalRect, PhysicalSize};

use crate::target::{PixelFormat, PixelWindow};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceInfo {
    pub physical_size: PhysicalSize,
    pub logical_size: LogicalSize,
    pub scale: f32,
    pub format: PixelFormat,
}

impl SurfaceInfo {
    pub fn new(logical_size: LogicalSize, scale: f32, format: PixelFormat) -> Self {
        let physical_size = PhysicalSize::new(
            saturating_u16(logical_size.width.max(0.0) * scale),
            saturating_u16(logical_size.height.max(0.0) * scale),
        );
        Self {
            physical_size,
            logical_size,
            scale,
            format,
        }
    }
}

fn saturating_u16(value: f32) -> u16 {
    if !value.is_finite() || value <= 0.0 {
        0
    } else if value + 0.5 >= f32::from(u16::MAX) {
        u16::MAX
    } else {
        (value + 0.5) as u16
    }
}

/// Does the surface keep drawn pixels between frames?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Persistence {
    /// The display target retains pixels; only damaged regions need repainting.
    #[default]
    Persistent,
    /// A swap-chain-like target: any damage means a full-frame repaint.
    Transient,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceError {
    Busy,
    Unavailable,
    Failed(&'static str),
}

impl fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => f.write_str("surface is busy"),
            Self::Unavailable => f.write_str("surface is unavailable"),
            Self::Failed(reason) => write!(f, "surface transfer failed: {reason}"),
        }
    }
}

impl core::error::Error for SurfaceError {}

/// A display sink.
///
/// The v0 contract is synchronous: `flush` may only borrow `pixels` for the
/// duration of the call. Asynchronous DMA will be added as a separate
/// `submit`/completion protocol so ownership of in-flight pixels is explicit;
/// it must not be faked with a borrowed window.
pub trait Surface {
    fn info(&self) -> SurfaceInfo;

    /// Begin a frame transaction. The runtime calls this once before the first
    /// `flush`. If it returns an error, no transaction was started: the
    /// runtime keeps the damage pending for retry and does not call
    /// [`Self::abort`].
    fn begin(&mut self) -> Result<(), SurfaceError> {
        Ok(())
    }

    /// Present one physical rectangle. `pixels` is only valid during the call.
    fn flush(&mut self, region: PhysicalRect, pixels: PixelWindow<'_>) -> Result<(), SurfaceError>;

    /// Commit a frame after the last flush. Successful return acknowledges the
    /// damage at the runtime level.
    fn end(&mut self) -> Result<(), SurfaceError> {
        Ok(())
    }

    /// Release an unfinished frame after a successful [`Self::begin`] when a
    /// later `flush` or `end` fails. Already-written pixels are not rolled
    /// back, which is why the runtime keeps the damage pending for a retry.
    /// Not called when `begin` itself fails, because no transaction started.
    fn abort(&mut self) {}

    fn persistence(&self) -> Persistence {
        Persistence::Persistent
    }

    /// Content was lost (sleep, external clear, resize). A query; it does not
    /// consume the request. The runtime forces a full repaint and only a later
    /// successful `end` clears the request.
    fn needs_redraw(&self) -> bool {
        false
    }
}
