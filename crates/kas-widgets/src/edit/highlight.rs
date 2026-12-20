// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Highlighting machinery for text editors

mod cache;
#[cfg(feature = "syntect")] mod syntect;

pub(crate) use cache::Cache;
use kas::impl_scope;
#[cfg(feature = "syntect")]
pub use syntect::{
    SyntaxReference as SyntectSyntax, SyntaxSet as SyntectSyntaxSet, SyntectHighlighter,
};

use kas::event::ConfigCx;
use kas::text::fonts::{FontStyle, FontWeight};
use kas::text::{Decoration, DecorationType, LineStyle};
use kas::theme::{Color, TextColors};

/// Action: highlighting must be restarted
#[must_use]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ActionRestart;

impl_scope! {
    /// Color palette for the highlighter
    #[impl_default]
    #[derive(Debug)]
    pub struct Palette {
        /// The default text color
        pub foreground: Color,
        /// The default background color
        pub background: Color,
        /// The color of the text cursor (sometimes called caret)
        pub cursor: Color,
        /// The color of selected text
        ///
        /// Note that the default value is [`Color::SELECTION`].
        pub selection_foreground: Color = Color::SELECTION,
        /// The background color of selected text
        ///
        /// Note that the default value is [`Color::SELECTION`].
        pub selection_background: Color = Color::SELECTION,
    }
}

/// A highlighting token
///
/// This token is designed to support all capabilities required by syntax
/// highlighters.
///
/// Some extensions could be possible: font width, (relative) font size,
/// generic font family (Serif/Sans-Serif/Monospace).
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Token {
    /// Text (foreground) and background color
    ///
    /// The background color should be `None` unless highlighting is desired.
    /// Specify the default background color using [`Palette::background`].
    pub colors: TextColors,
    /// Text weight (bold/medium/light)
    pub weight: FontWeight,
    /// Text style (normal/italic/oblique)
    pub style: FontStyle,
    /// Text decorations (strikethrough, underline)
    pub decoration: Decoration,
}

impl Token {
    /// Set text colors (inline)
    ///
    /// This sets both foreground and background (highlight) colors for the text.
    pub fn with_colors(mut self, colors: TextColors) -> Token {
        self.colors = colors;
        self
    }

    /// Set the text foreground color (inline)
    pub fn with_color(mut self, color: Color) -> Token {
        self.colors.text = color;
        self
    }

    /// Set the text background color (inline)
    pub fn with_background_color(mut self, color: Color) -> Token {
        self.colors.highlight = Some(color);
        self
    }

    /// Set the font weight (inline)
    pub fn with_weight(mut self, weight: FontWeight) -> Token {
        self.weight = weight;
        self
    }

    /// Set the font style (inline)
    pub fn with_style(mut self, style: FontStyle) -> Token {
        self.style = style;
        self
    }

    /// Set all decoration properties (inline)
    pub fn with_decoration(mut self, decoration: Decoration) -> Token {
        self.decoration = decoration;
        self
    }

    /// Set the decoration's type: underline (inline)
    ///
    /// This sets the [`DecorationType`].
    pub fn with_underline(mut self) -> Token {
        self.decoration.dec = DecorationType::Underline;
        self
    }

    /// Set the decoration's type: strike-through (inline)
    ///
    /// This sets the [`DecorationType`].
    pub fn with_strikethrough(mut self) -> Token {
        self.decoration.dec = DecorationType::Strikethrough;
        self
    }

    /// Set the decoration's line style (inline)
    pub fn with_decoration_style(mut self, style: LineStyle) -> Token {
        self.decoration.style = style;
        self
    }

    /// Set decoration's color (inline)
    pub fn with_decoration_color(mut self, color: Color) -> Token {
        self.decoration.color = color;
        self
    }
}

/// Requirements on a highlighter
pub trait Highlighter {
    /// Error type
    ///
    /// TODO(associated_type_defaults): default to [`std::convert::Infallible`]
    type Error: std::error::Error;

    /// State used to save/resume highlighting
    type State: Clone + Eq;

    /// Configure the highlighter
    ///
    /// This is called when the widget is configured. It may be used to set the
    /// theme / color scheme.
    #[must_use]
    fn configure(&mut self, cx: &mut ConfigCx) -> Option<ActionRestart> {
        let _ = cx;
        None
    }

    /// Get the color scheme
    ///
    /// This method allows usage of the highlighter's colors by the editor.
    fn palette(&self) -> Palette {
        Palette::default()
    }

    /// Construct a new highlighting state
    fn new_state(&self) -> Self::State;

    /// Highlight a `line` of text using a `state`
    ///
    /// The `state` used tracks the parse state and highlighting scope across
    /// lines. At the start of a document a [new state](Self::new_state) must be
    /// used; in other cases the input `state` must be the output `state` from
    /// highlighting the previous line.
    ///
    /// The `line` passed must represent a single whole line of text (including
    /// terminating line-break characters) for correct parsing.
    ///
    /// The method should yield a sequence of tokens each with a text index
    /// (within `line`) using `push_token`. These must be yielded in order (i.e.
    /// `index` must be strictly increasing).
    ///
    /// # Error handling
    ///
    /// In debug builds errors returned by this method or errors in the order of
    /// tokens' `index` value will result in a panic, while in release builds
    /// these will merely result in a log error and interrupt highlighting.
    fn highlight_line(
        &self,
        state: &mut Self::State,
        line: &str,
        push_token: impl FnMut(usize, Token),
    ) -> Result<(), Self::Error>;
}

/// A [`Highlighter`] which doesn't do anything
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Plain;
impl Highlighter for Plain {
    type Error = std::convert::Infallible;
    type State = ();

    #[inline]
    fn new_state(&self) -> Self::State {}

    #[inline]
    fn highlight_line(
        &self,
        _: &mut Self::State,
        _: &str,
        _: impl FnMut(usize, Token),
    ) -> Result<(), Self::Error> {
        Ok::<(), std::convert::Infallible>(())
    }
}
