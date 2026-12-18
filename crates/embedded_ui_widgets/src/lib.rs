#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

extern crate alloc;

pub mod action;
pub mod binding;
pub mod builder;
pub mod theme;
pub mod ui;
pub mod widget;

pub use action::{ACTION_QUEUE_CAPACITY, ActionError, ActionId, UiAction};
pub use binding::{BindingError, BindingId, BindingProperty, BindingUpdate};
pub use builder::UiBuilder;
pub use theme::Theme;
pub use ui::{PaintedFrame, RenderStats, Ui, UiError, UiLimits};
pub use widget::{Border, ButtonWidget, ContainerWidget, TextWidget, Widget};
