// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Formatted text traits and types

use crate::data_transfer::{DataTransferSend, PlainUtf8Transfer};
use crate::theme::{Color, TextColors};
use kas_macros::autoimpl;
pub use kas_text::FontToken;
use kas_text::fonts::{FontSelector, Size};
use std::ops::Range;

#[cfg(feature = "markdown")] mod markdown;
#[cfg(feature = "markdown")] pub use markdown::Markdown;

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
    /// Use `&[]` to use the default [`TextColors`] everywhere, or use a sequence such
    /// that `tokens[i].0` values are strictly increasing. A glyph for index `j`
    /// in the source text will use the colors `tokens[i].1` where `i` is the
    /// largest value such that `tokens[i].0 <= j`, or the default [`TextColors`] if
    /// no such `i` exists.
    ///
    /// Changes to the result of this method do not require any re-preparation
    /// of text.
    ///
    /// The default implementation returns `&[]`.
    #[inline]
    fn color_tokens(&self) -> &[(u32, TextColors)] {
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

    fn color_tokens(&self) -> &[(u32, TextColors)] {
        F::color_tokens(self)
    }

    fn decorations(&self) -> &[(u32, Decoration)] {
        F::decorations(self)
    }

    fn as_data_transfer(&self, range: Range<usize>) -> Box<dyn DataTransferSend> {
        F::as_data_transfer(self, range)
    }
}

/// A text with decorations
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[autoimpl(Deref, DerefMut using self.text)]
pub struct Decorated<T> {
    text: T,
    colors: [(u32, TextColors); 1],
    decoration: [(u32, Decoration); 1],
}

impl<T> From<T> for Decorated<T> {
    fn from(text: T) -> Self {
        Decorated {
            text,
            colors: Default::default(),
            decoration: Default::default(),
        }
    }
}

impl<T> Decorated<T> {
    /// Set text colors
    pub fn set_colors(&mut self, colors: TextColors) {
        self.colors[0].1 = colors;
    }

    /// Set the text foreground color
    pub fn set_color(&mut self, color: Color) {
        self.colors[0].1.text = color;
    }

    /// Set the text background color
    pub fn set_background_color(&mut self, color: Color) {
        self.colors[0].1.highlight = Some(color);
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
    pub fn with_colors(mut self, colors: TextColors) -> Self {
        self.colors[0].1 = colors;
        self
    }

    /// Set the text foreground color (inline)
    pub fn with_color(mut self, color: Color) -> Self {
        self.colors[0].1.text = color;
        self
    }

    /// Set the text background color (inline)
    pub fn with_background_color(mut self, color: Color) -> Self {
        self.colors[0].1.highlight = Some(color);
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

impl<T: AsRef<str> + PartialEq> FormattableText for Decorated<T> {
    #[inline]
    fn as_str(&self) -> &str {
        self.text.as_ref()
    }

    #[inline]
    fn font_tokens(&self, size: Size, font: FontSelector) -> impl Iterator<Item = FontToken> {
        let start = 0;
        std::iter::once(FontToken { start, size, font })
    }

    fn color_tokens(&self) -> &[(u32, TextColors)] {
        &self.colors
    }

    fn decorations(&self) -> &[(u32, Decoration)] {
        &self.decoration
    }
}

/// A [`Decorated`] [`String`]
pub type DecoratedString = Decorated<String>;

/// A [`Decorated`] [`str`]
pub type DecoratedStr<'a> = Decorated<&'a str>;

/// Text types `T` supporting promotion to `Decorated<T>`
pub trait IntoDecorated: AsRef<str> + PartialEq + Sized {
    /// Add decoration
    fn into_decorated(self) -> Decorated<Self> {
        Decorated::from(self)
    }
}

impl IntoDecorated for String {}
impl<'a> IntoDecorated for &'a str {}

#[cfg(test)]
#[test]
fn sizes() {
    use std::mem::size_of;

    assert_eq!(size_of::<DecorationType>(), 1);
    assert_eq!(size_of::<LineStyle>(), 0);
    assert_eq!(size_of::<Decoration>(), 8);
}
