// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Theme style components

use crate::dir::Direction;
use std::fmt;

/// Margin size
///
/// Default value: [`MarginStyle::Large`].
#[crate::impl_default(MarginStyle::Large)]
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum MarginStyle {
    /// No margins
    None,
    /// Inner margin, used to draw highlight/selection boxes
    ///
    /// Guide size: 1px at 100%, 2px at 125%, 2px at 150%, 3px at 200%.
    ///
    /// This is the smallest of the fixed margin sizes, and only really
    /// useful to reserve space for drawing selection boxes.
    Inner,
    /// A small margin for inner layout
    ///
    /// Guide size: 2px at 100%, 3px at 125%, 4px at 150%, 5px at 200%.
    Tiny,
    /// Small external margin size
    ///
    /// Guide size: 4px at 100%, 5px at 125%, 7px at 150%, 9px at 200%.
    Small,
    /// Large margin, used between elements such as buttons
    ///
    /// Guide size: 7px at 100%, 9px at 125%, 11px at 150%, 15px at 200%.
    Large,
    /// Huge margin, used between things like file icons
    ///
    /// Guide size: 15px at 100%.
    Huge,
    /// Text margins
    ///
    /// Margins for use around standard text elements (may be asymmetric).
    Text,
    /// Specify in pixels (scaled)
    Px(f32),
    /// Specify in Em (font size)
    Em(f32),
}

/// Style of marks
#[derive(Copy, Clone, Debug, PartialEq, Eq, Ord, PartialOrd, Hash)]
pub enum MarkStyle {
    /// A chevron (i.e. arrow without stalk) pointing in the given direction
    Chevron(Direction),
    /// A cross rotated 45°
    X,
    /// Plus (+) symbol
    Plus,
    /// Minus (-) symbol
    Minus,
}

/// Box-type features
#[derive(Copy, Clone, Debug, PartialEq, Eq, Ord, PartialOrd, Hash)]
pub enum BoxStyle {
    CheckBox,
    RadioBox,
}

/// Bar-type features
#[derive(Copy, Clone, Debug, PartialEq, Eq, Ord, PartialOrd, Hash)]
pub enum BarStyle {
    Progress,
    Scroll,
    Separator,
    Slider,
}

/// Style of a frame
///
/// A "frame" is an element surrounding another element.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Ord, PartialOrd, Hash)]
pub enum FrameStyle {
    /// No frame, just draw the background and force margins to be internal
    #[default]
    None,
    /// A frame for grouping content
    Frame,
    /// A frame around pop-ups
    Popup,
    /// Border around a pop-up menu entry
    MenuEntry,
    /// Frame used to indicate navigation focus
    NavFocus,
    /// Border of a button
    Button,
    /// Border of a button which is visible only when under the mouse
    InvisibleButton,
    /// A "tab" handle used to select a stack page
    Tab(Direction),
    /// A "tab" handle (active)
    ActiveTab(Direction),
    /// A (text) input field: background using the `field` color with a border
    Input,
    /// Window decoration (excludes top buttons)
    Window,
}

/// Selection style hint
///
/// How to draw selections
#[derive(Copy, Clone, Debug, PartialEq, Eq, Ord, PartialOrd, Hash)]
pub enum SelectionStyle {
    /// Adjust background color
    Highlight,
    /// Draw a frame around the selection
    Frame,
    /// Both
    Both,
}

impl SelectionStyle {
    /// True if an external margin is required
    ///
    /// Margin size is [`SizeCx::inner_margins`](super::SizeCx::inner_margins)
    pub fn is_external(self) -> bool {
        matches!(self, SelectionStyle::Frame | SelectionStyle::Both)
    }
}

/// Font "class" selector
///
/// Fonts are chosen from available (system) fonts depending on the `TextClass`
/// and [configuration](crate::config::FontConfig).
/// `TextClass` may affect other font properties, including size and weight.
///
/// Some classes by default appear identical to [`TextClass::Standard`] but may
/// be configured otherwise by the user.
#[derive(Copy, Clone, PartialEq, Eq, Ord, PartialOrd, Hash)]
#[kas_macros::impl_default(TextClass::Standard)]
pub struct TextClass([u8; 8]);

impl fmt::Debug for TextClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TextClass::{}", self.as_str())
    }
}

// Since this is essentially an extensible enum, we use CamelCase names
#[allow(non_upper_case_globals)]
impl TextClass {
    /// Construct from an `str` tag (max eight bytes)
    pub const fn from_str(s: &str) -> Option<Self> {
        let mut buf = [0; 8];
        let len = s.len();
        macro_rules! for_byte {
            ($i:literal) => {
                if len > $i {
                    buf[$i] = s.as_bytes()[$i];
                }
            };
        }
        for_byte!(0);
        for_byte!(1);
        for_byte!(2);
        for_byte!(3);
        for_byte!(4);
        for_byte!(5);
        for_byte!(6);
        for_byte!(7);
        if len > 8 {
            return None;
        }
        Some(TextClass(buf))
    }

    /// Converting to text form
    pub fn as_str(&self) -> &str {
        let mut end = 8;
        for i in 0..8 {
            if self.0[i] == 0 {
                end = i;
                break;
            }
        }

        // Construction requires that input is valid UTF-8
        std::str::from_utf8(&self.0[..end]).unwrap()
    }

    /// The standard (default) UI font
    ///
    /// This is normally derived from the system UI font.
    pub const Standard: Self = TextClass::from_str("Standard").unwrap();

    /// Label UI font
    ///
    /// This text class should be used by short labels such as those found on
    /// buttons, menus and other UI controls.
    ///
    /// Its appearance is normally identical to [`TextClass::Standard`].
    pub const Label: Self = TextClass::from_str("Label").unwrap();

    /// Small UI font
    ///
    /// This class is usually similar to [`TextClass::Standard`] but smaller.
    pub const Small: Self = TextClass::from_str("Small").unwrap();

    /// Editable text
    ///
    /// This text class should be preferred for editable text.
    ///
    /// Its appearance is normally identical to [`TextClass::Standard`].
    pub const Editor: Self = TextClass::from_str("Editor").unwrap();

    /// Serif font
    ///
    /// This class may be used where a Serif font is specifically preferred,
    /// for example in an editor where it is important to be able to distinguish
    /// all letters.
    pub const Serif: Self = TextClass::from_str("Serif").unwrap();

    /// Sans-serif Font
    ///
    /// Its appearance is normally identical to [`TextClass::Standard`].
    pub const SansSerif: Self = TextClass::from_str("SanSerif").unwrap();

    /// Monospace font
    pub const Monospace: Self = TextClass::from_str("Monospac").unwrap();

    /// Font icon
    pub const FontIcon: Self = TextClass::from_str("FontIcon").unwrap();
}

#[cfg(feature = "serde")]
mod serde_impls {
    use super::*;
    use serde::{de, ser};
    use std::fmt;

    impl ser::Serialize for TextClass {
        fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
        where
            S: ser::Serializer,
        {
            serializer.serialize_str(self.as_str())
        }
    }

    struct TextClassVisitor;

    impl<'de> de::Visitor<'de> for TextClassVisitor {
        type Value = TextClass;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("an 8-byte UTF-8 tag string")
        }

        fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
        where
            E: de::Error,
        {
            if value.len() > 8 {
                return Err(E::custom(format!(
                    "expected at most 8 bytes, got {}",
                    value.len()
                )));
            }
            let mut bytes = [0u8; 8];
            bytes[..value.len()].copy_from_slice(value.as_bytes());
            Ok(TextClass(bytes))
        }
    }

    impl<'de> de::Deserialize<'de> for TextClass {
        fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
        where
            D: de::Deserializer<'de>,
        {
            deserializer.deserialize_str(TextClassVisitor)
        }
    }
}
