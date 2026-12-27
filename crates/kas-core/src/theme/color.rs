// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Formatted text traits and types

use crate::draw::color::{ParseError, Rgba, Rgba8Srgb};
use crate::theme::palette::{Enumeration, InputState, IsDisabled, Linear as Palette};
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

enum Cat {
    Defaults = 1,
    Palette = 2,
    Transparent = 3,
}

impl Color {
    const fn code(cat: Cat, val: u8) -> Self {
        let n = u32::from_ne_bytes(Rgba8Srgb::rgba(cat as u8, val, 0, 0).0);
        Color(NonZeroU32::new(n).unwrap())
    }

    /// Use the default theme-palette color
    ///
    /// The resulting color depends on the application; see for example
    /// [`Self::as_text`], [`Self::as_field`].
    pub const DEFAULT: Self = Self::code(Cat::Defaults, 0);

    /// Use the theme-defined text selection color
    ///
    /// As a text background color this maps to [`Palette::text_selection`].
    /// In other uses it is equalivalent to [`Self::DEFAULT`].
    pub const SELECTION: Self = Self::code(Cat::Defaults, 1);

    /// Use the theme-defined field error color
    ///
    /// As a field background color this maps to [`Palette::field_error`].
    /// In other uses it is equalivalent to [`Self::DEFAULT`].
    pub const ERROR: Self = Self::code(Cat::Defaults, 2);

    /// Opaque white
    pub const WHITE: Self = Self::grey(255);
    /// Opaque black
    pub const BLACK: Self = Self::grey(0);

    /// Use a specific color from the theme's [`Palette`]
    pub const fn palette(e: Enumeration) -> Self {
        Self::code(Cat::Palette, e as u8)
    }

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

    /// Try converting to an [`Rgba`], resolving named colors via a [`Palette`]
    ///
    /// This resolves `Color` values constructed from an [`Rgba`] or
    /// [`Rgba8Srgb`] color as well as those using a palette [`Enumeration`].
    pub fn try_from_palette(self, palette: &Palette) -> Option<Rgba> {
        let col = Rgba8Srgb(u32::to_ne_bytes(self.0.get()));
        if col.a() != 0 {
            Some(col.into())
        } else if col.r() == Cat::Palette as u8
            && let Some(e) = Enumeration::try_from(col.g())
        {
            Some(palette[e])
        } else if col.r() == Cat::Transparent as u8 {
            Some(Rgba::TRANSPARENT)
        } else {
            None
        }
    }

    /// Resolve as (foreground) text color
    ///
    /// This maps [`Self::DEFAULT`] to [`Palette::text`] or
    /// [`Palette::text_invert`] depending on the background, or
    /// [`Palette::text_disabled`] if `state` is disabled.
    pub fn as_text(self, palette: &Palette, state: impl IsDisabled) -> Rgba {
        self.try_from_palette(palette).unwrap_or_else(|| {
            if state.is_disabled() {
                palette.text_disabled
            } else {
                palette.text
            }
        })
    }

    /// Resolve as field background color
    ///
    /// This maps [`Self::DEFAULT`] to [`Palette::field`].
    pub fn as_field(self, palette: &Palette, state: impl IsDisabled) -> Rgba {
        if self == Color::ERROR {
            palette.field_error
        } else {
            self.try_from_palette(palette).unwrap_or_else(|| {
                if state.is_disabled() {
                    palette.field_disabled
                } else {
                    palette.field
                }
            })
        }
    }

    /// Resolve as background color
    ///
    /// This maps [`Self::DEFAULT`] to [`Palette::background`].
    pub fn as_background(self, palette: &Palette) -> Rgba {
        self.try_from_palette(palette).unwrap_or(palette.background)
    }

    /// Resolve as a button background color
    ///
    /// This maps [`Self::DEFAULT`] to [`Palette::background`].
    pub fn as_button(self, palette: &Palette, state: InputState) -> Rgba {
        let col = self.try_from_palette(palette).unwrap_or_else(|| {
            if state.nav_focus() {
                palette.accent_soft
            } else {
                palette.background
            }
        });
        palette.adjust_for_state(col, state)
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

#[derive(Copy, Clone, Debug, thiserror::Error)]
pub enum ColorParseError {
    /// No `#` prefix
    ///
    /// NOTE: this exists to allow the possibility of supporting new exprs like
    /// "Default" or "Error".
    #[error("not recognised: no `#` prefix")]
    Unknown,
    /// Resolved a transparent color
    #[error("transparent values are not supported")]
    Transparent,
    /// Invalid hex
    #[error("invalid hex sequence")]
    InvalidRgb(#[from] ParseError),
}

impl std::str::FromStr for Color {
    type Err = ColorParseError;

    #[inline]
    fn from_str(s: &str) -> Result<Color, Self::Err> {
        if s.starts_with("#") {
            let srgb = Rgba8Srgb::from_str(s)?;
            return if srgb.a() == 0 {
                Err(ColorParseError::Transparent)
            } else {
                Ok(Color::from_rgba_srgb(srgb))
            };
        }

        Ok(match s {
            "default" => Color::default(),
            "selection" => Color::SELECTION,
            "white" => Color::WHITE,
            "black" => Color::BLACK,
            _ => match Enumeration::from_str(s) {
                Ok(e) => Color::palette(e),
                Err(()) => return Err(ColorParseError::Unknown),
            },
        })
    }
}

/// Effect formatting marker: text and background color
///
/// By default, this uses the theme's text color without a background.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TextColors {
    /// The text color
    pub text: Color,
    /// The background (highlight) color
    pub highlight: Option<Color>,
}

impl TextColors {
    /// Resolve as (foreground) text color
    pub fn as_text(self, palette: &Palette, state: impl IsDisabled) -> Rgba {
        if let Some(col) = self.text.as_rgba() {
            col
        } else if state.is_disabled() {
            palette.text_disabled
        } else if let Some(col) = self.as_background(palette) {
            palette.text_over(col)
        } else {
            palette.text
        }
    }

    /// Resolve text background color, if any
    ///
    /// This maps [`Color::SELECTION`] to [`Palette::text_selection`].
    pub fn as_background(self, palette: &Palette) -> Option<Rgba> {
        self.highlight.and_then(|col| {
            if col == Color::SELECTION {
                Some(palette.text_selection)
            } else {
                col.try_from_palette(palette)
            }
        })
    }
}

#[cfg(test)]
#[test]
fn sizes() {
    use std::mem::size_of;

    assert_eq!(size_of::<TextColors>(), 8);
}
