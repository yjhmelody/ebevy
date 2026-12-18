//! Small retained widget payloads used by the v0 runtime.

use alloc::string::String;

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
}

#[derive(Clone, Debug, PartialEq)]
pub enum Widget {
    Container(ContainerWidget),
    Text(TextWidget),
    Button(ButtonWidget),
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
        })
    }
}
