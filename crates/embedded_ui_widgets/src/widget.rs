//! Small retained widget payloads used by the v0 runtime.

use alloc::string::String;
use core::fmt;

use embedded_ui_render::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Border {
    pub color: Color,
    pub width: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ContainerWidget {
    pub fill: Option<Color>,
    pub border: Option<Border>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextWidget {
    pub text: String,
    pub color: Color,
    pub scale: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ButtonWidget {
    pub label: String,
    pub fill: Color,
    pub text_color: Color,
    pub border: Option<Border>,
    pub scale: u16,
    /// When true the button is skipped by tab order, hit testing and
    /// activation, and is painted with disabled colours. State lives in the
    /// widget so it is part of the retained runtime, not a second ECS.
    pub disabled: bool,
}

/// Configuration and current value of the v0 horizontal slider.
///
/// `value` always stays inside `min..=max`. Pointer input snaps it to the
/// nearest step measured from `min`; keyboard input adds or subtracts one
/// `step` and clamps at the bounds. `step` must be finite and positive and
/// `max` must be greater than `min`; invalid configurations are rejected with
/// [`SliderError`] instead of producing NaN geometry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderSpec {
    pub min: f32,
    pub max: f32,
    pub value: f32,
    pub step: f32,
}

impl SliderSpec {
    pub const fn new(min: f32, max: f32, value: f32, step: f32) -> Self {
        Self {
            min,
            max,
            value,
            step,
        }
    }

    /// Validate the configuration and snap the initial value into range.
    ///
    /// Returns the normalized initial value, or a typed error for a
    /// non-finite value, a non-positive step or an empty/inverted range.
    pub fn normalized(self) -> Result<f32, SliderError> {
        if !self.min.is_finite() || !self.max.is_finite() || !self.step.is_finite() {
            return Err(SliderError::InvalidRange {
                min: self.min,
                max: self.max,
                step: self.step,
            });
        }
        if self.step <= 0.0 || self.max <= self.min {
            return Err(SliderError::InvalidRange {
                min: self.min,
                max: self.max,
                step: self.step,
            });
        }
        if !self.value.is_finite() {
            return Err(SliderError::NonFiniteValue);
        }
        Ok(self.snap(self.value))
    }

    /// Clamp `raw` to the range and snap it to the nearest step from `min`.
    ///
    /// The maximum is always reachable: a keyboard step that would pass it is
    /// clamped to `max` even when `(max - min)` is not a multiple of `step`.
    pub fn snap(self, raw: f32) -> f32 {
        let raw = if raw.is_finite() { raw } else { self.min };
        let clamped = raw.clamp(self.min, self.max);
        let steps = round_nearest((clamped - self.min) / self.step);
        let snapped = self.min + steps * self.step;
        if (snapped - self.max).abs() < 1e-4 {
            self.max
        } else {
            snapped.clamp(self.min, self.max)
        }
    }

    /// Value after one keyboard step. `direction` is -1.0 (decrease) or 1.0
    /// (increase); the result is clamped to the configured bounds.
    pub fn stepped(self, current: f32, direction: f32) -> f32 {
        let candidate = current + self.step * direction;
        // A step that lands on the far side of a bound is clamped to the
        // bound instead of snapping back to the last grid point.
        if candidate >= self.max {
            self.max
        } else if candidate <= self.min {
            self.min
        } else {
            self.snap(candidate)
        }
    }
}

/// `f32::round` is not available in `no_std`; round half away from zero.
fn round_nearest(value: f32) -> f32 {
    let truncated = value as i64;
    let fraction = value - truncated as f32;
    if fraction >= 0.5 {
        (truncated + 1) as f32
    } else if fraction <= -0.5 {
        (truncated - 1) as f32
    } else {
        truncated as f32
    }
}

/// Typed failure of a slider configuration or value write.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SliderError {
    /// `step` is not positive, `max <= min`, or one of the range endpoints is
    /// not finite.
    InvalidRange { min: f32, max: f32, step: f32 },
    /// A value write supplied NaN or infinity.
    NonFiniteValue,
}

impl fmt::Display for SliderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRange { min, max, step } => {
                write!(f, "invalid slider range: min={min}, max={max}, step={step}")
            }
            Self::NonFiniteValue => f.write_str("slider value must be finite"),
        }
    }
}

impl core::error::Error for SliderError {}

#[derive(Clone, Debug, PartialEq)]
pub struct SliderWidget {
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub disabled: bool,
}

impl SliderWidget {
    pub fn spec(&self) -> SliderSpec {
        SliderSpec {
            min: self.min,
            max: self.max,
            value: self.value,
            step: self.step,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Widget {
    Container(ContainerWidget),
    Text(TextWidget),
    Button(ButtonWidget),
    Slider(SliderWidget),
}

impl Widget {
    pub fn container(fill: Option<Color>, border: Option<Border>) -> Self {
        Self::Container(ContainerWidget { fill, border })
    }

    pub fn text(text: impl Into<String>, color: Color, scale: u16) -> Self {
        Self::Text(TextWidget {
            text: text.into(),
            color,
            scale: scale.max(1),
        })
    }

    pub fn button(
        label: impl Into<String>,
        fill: Color,
        text_color: Color,
        border: Option<Border>,
    ) -> Self {
        Self::Button(ButtonWidget {
            label: label.into(),
            fill,
            text_color,
            border,
            scale: 2,
            disabled: false,
        })
    }

    /// Build a slider from an already validated [`SliderSpec`].
    pub fn slider(spec: SliderSpec, initial: f32) -> Self {
        Self::Slider(SliderWidget {
            value: initial,
            min: spec.min,
            max: spec.max,
            step: spec.step,
            disabled: false,
        })
    }

    /// Whether the control is disabled (always false for non-controls).
    #[inline]
    pub fn is_disabled(&self) -> bool {
        match self {
            Self::Button(button) => button.disabled,
            Self::Slider(slider) => slider.disabled,
            Self::Container(_) | Self::Text(_) => false,
        }
    }

    /// Whether the widget is a pointer/keyboard control (button or slider),
    /// regardless of its disabled flag.
    #[inline]
    pub fn is_interactive(&self) -> bool {
        matches!(self, Self::Button(_) | Self::Slider(_))
    }

    /// Whether the widget can receive focus: interactive and not disabled.
    /// Effective visibility is checked separately by the runtime.
    #[inline]
    pub fn is_focusable(&self) -> bool {
        self.is_interactive() && !self.is_disabled()
    }
}
