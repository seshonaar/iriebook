//! Shared CSS-style vocabulary for cover text formatting.
//!
//! The cover rich-text dialect and book-local cover field settings accept the
//! same `text-transform` values. Keeping the vocabulary in one pure type means
//! a value accepted in an inline span is accepted at field level too, and
//! future style properties (colour, font size) can join the same field style
//! without another grammar.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextTransform {
    #[default]
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

impl TextTransform {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "uppercase" => Some(Self::Uppercase),
            "lowercase" => Some(Self::Lowercase),
            "capitalize" => Some(Self::Capitalize),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Uppercase => "uppercase",
            Self::Lowercase => "lowercase",
            Self::Capitalize => "capitalize",
        }
    }

    pub fn is_active(self) -> bool {
        !matches!(self, Self::None)
    }
}

impl fmt::Display for TextTransform {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Field-level formatting in the same property vocabulary as inline spans.
///
/// Only `text-transform` is exposed today. Colour and point size can be added
/// as optional properties later without changing the storage shape or creating
/// a second parser.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CoverFieldStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_transform: Option<TextTransform>,
}

impl CoverFieldStyle {
    pub fn normalized(mut self) -> Self {
        self.text_transform = self
            .text_transform
            .filter(|transform| transform.is_active());
        self
    }

    pub fn is_empty(&self) -> bool {
        !self.has_active_transform()
    }

    pub fn has_active_transform(&self) -> bool {
        self.text_transform.is_some_and(TextTransform::is_active)
    }
}
