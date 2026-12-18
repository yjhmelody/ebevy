#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

extern crate alloc;

pub mod color;
pub mod command;
pub mod raster;
pub mod surface;
pub mod target;

pub use color::Color;
pub use command::{DrawCommand, DrawList};
pub use raster::{bitmap_text_size, rasterize};
pub use surface::{Persistence, Surface, SurfaceError, SurfaceInfo};
pub use target::{FrameBuffer, PixelFormat, PixelWindow};
