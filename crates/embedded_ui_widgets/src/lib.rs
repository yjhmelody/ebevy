#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

extern crate alloc;

pub mod binding;
pub mod theme;
pub mod ui;
pub mod widget;

pub use binding::{BindingError, BindingId, BindingProperty, BindingUpdate};
pub use theme::Theme;
pub use ui::{RenderStats, Ui, UiError, UiLimits};
pub use widget::{Border, ButtonWidget, ContainerWidget, TextWidget, Widget};
