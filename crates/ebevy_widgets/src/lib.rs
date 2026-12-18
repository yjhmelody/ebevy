#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

extern crate alloc;

pub mod action;
pub mod binding;
pub mod builder;
pub mod focus;
pub mod input;
pub mod theme;
pub mod ui;
pub mod widget;

pub use action::{ActionError, ActionId, UiAction};
pub use binding::{BindingError, BindingId, BindingProperty, BindingUpdate};
pub use builder::UiBuilder;
pub use focus::FocusError;
pub use input::{
    InputError, InputReport, Key, KeyModifiers, NavigationDirection, PointerButton, PointerId,
    UiEvent,
};
pub use theme::Theme;
pub use ui::{PaintedFrame, RenderStats, Ui, UiError, UiLimits};
pub use widget::{
    Border, ButtonWidget, ContainerWidget, SliderError, SliderSpec, SliderWidget, TextWidget,
    Widget,
};
