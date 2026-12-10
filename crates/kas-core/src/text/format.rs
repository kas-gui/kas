// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Formatted text traits and types

use std::num::NonZeroU32;
use std::ops::Range;

use crate::data_transfer::{DataTransferSend, PlainUtf8Transfer};
use crate::draw::color::{Rgba, Rgba8Srgb};
use crate::theme::palette::Linear as Palette;
use kas_macros::autoimpl;
pub use kas_text::FontToken;
use kas_text::fonts::{FontSelector, Size};

#[cfg(feature = "markdown")] mod markdown;
#[cfg(feature = "markdown")] pub use markdown::Markdown;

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
    /// As a background color, this maps to [`Palette::input`].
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
            palette.input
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

/// Decoration types
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum DecorationType {
    /// No decoration
    #[default]
    None,
    /// Glyph is underlined
    Underline,
    /// Glyph is crossed through by a center-line
    Strikethrough,
}

/// Decoration styles
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum LineStyle {
    /// A single solid line
    #[default]
    Solid,
}

/// Effect formatting marker: strikethrough and underline decorations
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Decoration {
    /// Type of decoration
    pub dec: DecorationType,
    /// Line style
    pub style: LineStyle,
    /// Line color
    pub color: Color,
}

/// Text, optionally with formatting data
pub trait FormattableText: std::cmp::PartialEq {
    /// Access whole text as contiguous `str`
    fn as_str(&self) -> &str;

    /// Return an iterator of font tokens
    ///
    /// These tokens are used to select the font and font size.
    /// Each text object has a configured
    /// [font size][super::ConfiguredForme::set_font_size] and [`FontSelector`]; these
    /// values are passed as a reference (`size` and `font`).
    ///
    /// The iterator is expected to yield a stream of tokens such that
    /// [`FontToken::start`] values are strictly increasing, less than
    /// `self.as_str().len()` and at `char` boundaries (i.e. an index value
    /// returned by [`str::char_indices`]. In case the returned iterator is
    /// empty or the first [`FontToken::start`] value is greater than zero the
    /// reference `size` and `font` values are used.
    ///
    /// Any changes to the result of this method require full re-preparation of
    /// text since this affects run breaking and font resolution.
    fn font_tokens(&self, size: Size, font: FontSelector) -> impl Iterator<Item = FontToken>;

    /// Return the sequence of color effect tokens
    ///
    /// These tokens may be used for rendering effects: glyph color and
    /// background color.
    ///
    /// Use `&[]` to use the default `Colors` everywhere, or use a sequence such
    /// that `tokens[i].0` values are strictly increasing. A glyph for index `j`
    /// in the source text will use the colors `tokens[i].1` where `i` is the
    /// largest value such that `tokens[i].0 <= j`, or the default `Colors` if
    /// no such `i` exists.
    ///
    /// Changes to the result of this method do not require any re-preparation
    /// of text.
    ///
    /// The default implementation returns `&[]`.
    #[inline]
    fn color_tokens(&self) -> &[(u32, Colors)] {
        &[]
    }

    /// Return optional sequences of decoration tokens
    ///
    /// These tokens may be used for rendering effects: strike-through and
    /// underline decorations.
    ///
    /// Use `&[]` for no decorations, or use a sequence such that `tokens[i].0`
    /// values are strictly increasing. A glyph for index `j` in the source text
    /// will use the decoration `tokens[i].1` where `i` is the largest value
    /// such that `tokens[i].0 <= j`, or no decoration if no such `i` exists.
    ///
    /// Changes to the result of this method do not require any re-preparation
    /// of text.
    ///
    /// The default implementation returns `&[]`.
    #[inline]
    fn decorations(&self) -> &[(u32, Decoration)] {
        &[]
    }

    /// Construct a [`DataTransferSend`] impl from self
    ///
    /// This method is used to implement clipboard copy and drag-and-drop from
    /// a selected sub-`range` of this (formattable) text. The default
    /// implementation supports only plain text; other implementations might
    /// support (for example) HTML or RTF.
    fn as_data_transfer(&self, range: Range<usize>) -> Box<dyn DataTransferSend> {
        Box::new(PlainUtf8Transfer::from(self.as_str()[range].to_string()))
    }
}

impl FormattableText for str {
    #[inline]
    fn as_str(&self) -> &str {
        self
    }

    #[inline]
    fn font_tokens(&self, size: Size, font: FontSelector) -> impl Iterator<Item = FontToken> {
        let start = 0;
        std::iter::once(FontToken { start, size, font })
    }
}

impl FormattableText for String {
    #[inline]
    fn as_str(&self) -> &str {
        self
    }

    #[inline]
    fn font_tokens(&self, size: Size, font: FontSelector) -> impl Iterator<Item = FontToken> {
        let start = 0;
        std::iter::once(FontToken { start, size, font })
    }
}

impl<F: FormattableText + ?Sized> FormattableText for &F {
    fn as_str(&self) -> &str {
        F::as_str(self)
    }

    fn font_tokens(&self, size: Size, font: FontSelector) -> impl Iterator<Item = FontToken> {
        F::font_tokens(self, size, font)
    }

    fn color_tokens(&self) -> &[(u32, Colors)] {
        F::color_tokens(self)
    }

    fn decorations(&self) -> &[(u32, Decoration)] {
        F::decorations(self)
    }

    fn as_data_transfer(&self, range: Range<usize>) -> Box<dyn DataTransferSend> {
        F::as_data_transfer(self, range)
    }
}

/// A [`String`] with decorations
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[autoimpl(Deref, DerefMut using self.text)]
pub struct DecoratedString {
    text: String,
    colors: [(u32, Colors); 1],
    decoration: [(u32, Decoration); 1],
}

impl<S: ToString> From<S> for DecoratedString {
    fn from(s: S) -> Self {
        DecoratedString {
            text: s.to_string(),
            ..Default::default()
        }
    }
}

impl DecoratedString {
    /// Set text colors
    pub fn set_colors(&mut self, colors: Colors) {
        self.colors[0].1 = colors;
    }

    /// Set the text foreground color
    pub fn set_color(&mut self, color: Color) {
        self.colors[0].1.foreground = color;
    }

    /// Set the text background color
    pub fn set_background_color(&mut self, color: Color) {
        self.colors[0].1.background = Some(color);
    }

    /// Set the decoration
    pub fn set_decoration(&mut self, decoration: Decoration) {
        self.decoration[0].1 = decoration;
    }

    /// Set the decoration type
    pub fn set_decoration_type(&mut self, dec: DecorationType) {
        self.decoration[0].1.dec = dec;
    }

    /// Set the decoration line style
    pub fn set_decoration_style(&mut self, style: LineStyle) {
        self.decoration[0].1.style = style;
    }

    /// Set the decoration color
    pub fn set_decoration_color(&mut self, color: Color) {
        self.decoration[0].1.color = color;
    }

    /// Set text colors (inline)
    pub fn with_colors(mut self, colors: Colors) -> Self {
        self.colors[0].1 = colors;
        self
    }

    /// Set the text foreground color (inline)
    pub fn with_color(mut self, color: Color) -> Self {
        self.colors[0].1.foreground = color;
        self
    }

    /// Set the text background color (inline)
    pub fn with_background_color(mut self, color: Color) -> Self {
        self.colors[0].1.background = Some(color);
        self
    }

    /// Set decoration: underline (inline)
    pub fn with_underline(mut self) -> Self {
        self.decoration[0].1.dec = DecorationType::Underline;
        self
    }

    /// Set decoration: strike-through (inline)
    pub fn with_strikethrough(mut self) -> Self {
        self.decoration[0].1.dec = DecorationType::Strikethrough;
        self
    }
}

impl FormattableText for DecoratedString {
    #[inline]
    fn as_str(&self) -> &str {
        &self.text
    }

    #[inline]
    fn font_tokens(&self, size: Size, font: FontSelector) -> impl Iterator<Item = FontToken> {
        let start = 0;
        std::iter::once(FontToken { start, size, font })
    }

    fn color_tokens(&self) -> &[(u32, Colors)] {
        &self.colors
    }

    fn decorations(&self) -> &[(u32, Decoration)] {
        &self.decoration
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
