// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Formatted text traits and types

use crate::draw::color::{Rgba, Rgba8Srgb};
use crate::theme::palette::Linear as Palette;
use std::num::NonZeroU32;

/// Rgba or theme-provided color value
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Color(NonZeroU32);

impl Default for Color {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Color {
    /// Use the theme-defined text color
    ///
    /// As a foreground color, this maps to [`Palette::text`] or
    /// [`Palette::text_invert`] depending on the background.
    ///
    /// As a background color, this maps to [`Palette::field`].
    pub const DEFAULT: Self =
        Color(NonZeroU32::new(u32::from_ne_bytes(Rgba8Srgb::rgba(1, 0, 0, 0).0)).unwrap());

    /// Use the theme-defined text selection color
    ///
    /// As a foreground color this is identical to [`Self::DEFAULT`].
    ///
    /// As a background color, this maps to [`Palette::text_selection`].
    pub const SELECTION: Self =
        Color(NonZeroU32::new(u32::from_ne_bytes(Rgba8Srgb::rgba(1, 1, 0, 0).0)).unwrap());

    /// Opaque white
    pub const WHITE: Self = Self::grey(255);
    /// Opaque black
    pub const BLACK: Self = Self::grey(0);

    /// Construct from opaque R-G-B
    ///
    /// Values should be between 0 and 255 with sRGB gamma scaling.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::from_rgba_srgb(Rgba8Srgb::rgb(r, g, b))
    }

    /// Construct from grey-scale
    pub const fn grey(s: u8) -> Self {
        Self::from_rgba_srgb(Rgba8Srgb::rgb(s, s, s))
    }

    /// Use an RGBA sRGB color
    ///
    /// This will resolve to the default theme color if `color.a() == 0`.
    #[inline]
    pub const fn from_rgba_srgb(color: Rgba8Srgb) -> Self {
        if color.a() == 0 {
            return Self::DEFAULT;
        }
        Color(NonZeroU32::new(u32::from_ne_bytes(color.0)).unwrap())
    }

    /// Use an RGBA color
    ///
    /// Note that this converts to [`Rgba8Srgb`] internally, thus some color
    /// information may be lost.
    ///
    /// This will resolve to the default theme color if `Rgba8Srgb::from(color).a() == 0`.
    #[inline]
    pub fn from_rgba(color: Rgba) -> Self {
        Self::from_rgba_srgb(color.into())
    }

    /// Get the RGBA sRGB color, if any
    #[inline]
    pub fn as_rgba_srgb(self) -> Option<Rgba8Srgb> {
        let col = Rgba8Srgb(u32::to_ne_bytes(self.0.get()));
        (col.a() != 0).then_some(col)
    }

    /// Get the RGBA color, if any
    #[inline]
    pub fn as_rgba(self) -> Option<Rgba> {
        self.as_rgba_srgb().map(|c| c.into())
    }

    /// Resolve as (foreground) text color
    #[inline]
    pub fn resolve_foreground(self, palette: &Palette, is_disabled: bool) -> Rgba {
        if let Some(col) = self.as_rgba() {
            col
        } else if is_disabled {
            palette.text_disabled
        } else {
            palette.text
        }
    }

    /// Resolve as background color
    #[inline]
    pub fn resolve_background(self, palette: &Palette) -> Rgba {
        if let Some(col) = self.as_rgba() {
            col
        } else if self == Self::SELECTION {
            palette.text_selection
        } else {
            palette.field
        }
    }
}

/// Convert from RGBA sRGB
///
/// This will resolve to the default theme color if `color.a() == 0`.
impl From<Rgba8Srgb> for Color {
    #[inline]
    fn from(color: Rgba8Srgb) -> Self {
        Self::from_rgba_srgb(color)
    }
}

/// Convert from RGBA
///
/// Note that this converts to [`Rgba8Srgb`] internally, thus some color
/// information may be lost.
///
/// This will resolve to the default theme color if `color.a() == 0`.
impl From<Rgba> for Color {
    #[inline]
    fn from(color: Rgba) -> Self {
        Self::from_rgba(color)
    }
}

/// Effect formatting marker: text and background color
///
/// By default, this uses the theme's text color without a background.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Colors {
    /// The default text color
    pub foreground: Color,
    /// The text background (highlight) color
    pub background: Option<Color>,
}

impl Colors {
    /// Resolve as (foreground) text color
    #[inline]
    pub fn resolve_foreground(self, palette: &Palette, is_disabled: bool) -> Rgba {
        if let Some(col) = self.foreground.as_rgba() {
            col
        } else if is_disabled {
            palette.text_disabled
        } else if let Some(bg) = self.background {
            palette.text_over(bg.resolve_background(palette))
        } else {
            palette.text
        }
    }
}

#[cfg(test)]
#[test]
fn sizes() {
    use std::mem::size_of;

    assert_eq!(size_of::<Colors>(), 8);
    assert_eq!(size_of::<DecorationType>(), 1);
    assert_eq!(size_of::<LineStyle>(), 0);
    assert_eq!(size_of::<Decoration>(), 8);
}
