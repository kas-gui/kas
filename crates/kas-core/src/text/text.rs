// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Theme-applied Text element

use super::*;
use crate::cast::Cast;
use crate::event::ConfigCx;
use crate::geom::{Rect, Vec2};
use crate::layout::{AlignHints, AxisInfo, SizeRules};
use crate::theme::{Color, DrawCx, SizeCx, TextClass, TextColors};
use crate::{Layout, autoimpl};
use std::num::NonZeroUsize;

/// Text type-setting object
///
/// This struct contains:
/// -   A [`FormattableText`]
/// -   A [`ConfiguredForme`] (accessible using `*self`)
///
/// This struct tracks the
/// [state of preparation][Forme#status-of-preparation] and will perform
/// steps as required. Typical usage of this struct is as follows:
/// -   Construct with some text and [`TextClass`]
/// -   Configure by calling [`ConfiguredForme::configure`]
/// -   Size and draw using [`Layout`] methods
#[derive(Clone, Debug)]
#[autoimpl(Deref, DerefMut using self.inner)]
pub struct Text<T> {
    inner: ConfiguredForme,
    text: T,
}

/// Implement [`Layout`], using default alignment where alignment is not provided
impl<T: FormattableText> Layout for Text<T> {
    #[inline]
    fn rect(&self) -> Rect {
        self.inner.rect()
    }

    #[inline]
    fn size_rules(&mut self, cx: &SizeCx, axis: AxisInfo) -> SizeRules {
        self.prepare_runs();
        self.inner.size_rules(cx, axis)
    }

    #[inline]
    fn set_rect(&mut self, cx: &mut SizeCx, rect: Rect, hints: AlignHints) {
        self.inner.set_rect(cx, rect, hints);
    }

    #[inline]
    fn draw(&self, mut draw: DrawCx) {
        if let Ok(forme) = self.forme_if_ready() {
            let rect = self.rect();
            let tokens = self.color_tokens();
            draw.text(rect.pos, rect, forme, tokens);
            draw.decorate_text(rect.pos, rect, forme, self.decorations());
        }
    }
}

impl<T> Text<T> {
    /// Construct from a text model
    ///
    /// Uses [`TextClass::Standard`] (see also [`Self::with_class`]).
    ///
    /// This struct must be made ready for usage by calling [`Text::prepare`].
    #[inline]
    pub fn new(text: T, wrap: bool) -> Self {
        Text {
            inner: ConfiguredForme::new(wrap),
            text,
        }
    }

    /// Set text class (inline)
    #[inline]
    pub fn with_class(mut self, class: TextClass) -> Self {
        self.set_class(class);
        self
    }

    /// Access the formattable text object
    #[inline]
    pub fn text(&self) -> &T {
        &self.text
    }

    /// Access the formattable text object mutably
    ///
    /// If the text is changed, one **must** call
    /// <code>self.[require_reprepare][ConfiguredForme::require_reprepare]()</code>
    /// after this method then [`Text::prepare`].
    #[inline]
    pub fn text_mut(&mut self) -> &mut T {
        &mut self.text
    }

    /// Deconstruct, taking the embedded text
    #[inline]
    pub fn take_text(self) -> T {
        self.text
    }
}

impl<T: FormattableText> Text<T> {
    /// Set the text
    ///
    /// Returns `true` when new `text` contents do not match old contents. In
    /// this case the new `text` is assigned, but the caller must also call
    /// [`Text::prepare`] afterwards.
    pub fn set_text(&mut self, text: T) -> bool {
        if self.text == text {
            return false; // no change
        }

        self.text = text;
        self.require_reprepare();
        true
    }

    /// Length of text
    ///
    /// This is a shortcut to `self.as_str().len()`.
    ///
    /// It is valid to reference text within the range `0..text_len()`,
    /// even if not all text within this range will be displayed (due to runs).
    #[inline]
    pub fn str_len(&self) -> usize {
        self.as_str().len()
    }

    /// Access whole text as contiguous `str`
    ///
    /// It is valid to reference text within the range `0..text_len()`,
    /// even if not all text within this range will be displayed (due to runs).
    #[inline]
    pub fn as_str(&self) -> &str {
        self.text.as_str()
    }

    /// Get the base directionality of the text
    ///
    /// This does not require that the text is prepared.
    #[inline]
    pub fn text_is_rtl(&self) -> bool {
        self.inner.text_is_rtl(self.text.as_str())
    }

    /// Return the sequence of color effect tokens
    ///
    /// This forwards to [`FormattableText::color_tokens`].
    #[inline]
    pub fn color_tokens(&self) -> &[(u32, TextColors)] {
        self.text.color_tokens()
    }

    /// Return optional sequences of decoration tokens
    ///
    /// This forwards to [`FormattableText::decorations`].
    #[inline]
    pub fn decorations(&self) -> &[(u32, Decoration)] {
        self.text.decorations()
    }

    #[inline]
    fn prepare_runs(&mut self) {
        if self.needs_run_preparation() {
            self.inner.prepare_runs(&self.text);
        }
    }

    /// Measure required width, up to some `max_width`
    ///
    /// This method partially prepares the [`Forme`] as required.
    ///
    /// This method allows calculation of the width requirement of a text object
    /// without full wrapping and glyph placement. Whenever the requirement
    /// exceeds `max_width`, the algorithm stops early, returning `max_width`.
    ///
    /// The return value is unaffected by alignment and wrap configuration.
    pub fn measure_width(&mut self, max_width: f32) -> f32 {
        self.prepare_runs();
        self.forme_unchecked().measure_width(max_width)
    }

    /// Measure required vertical height, wrapping as configured
    ///
    /// Stops after `max_lines`, if provided.
    ///
    /// May partially prepare the text for display, but does not otherwise
    /// modify `self`.
    pub fn measure_height(&mut self, wrap_width: f32, max_lines: Option<NonZeroUsize>) -> f32 {
        self.prepare_runs();
        self.forme_unchecked().measure_height(wrap_width, max_lines)
    }

    /// Prepare text for display, as necessary
    ///
    /// [`Self::set_rect`] must be called before this method.
    ///
    /// Does all preparation steps necessary in order to display or query the
    /// layout of this text. Text is aligned within the set [`Rect`].
    ///
    /// Returns `true` on success when some action is performed, `false`
    /// when the text is already prepared.
    #[inline]
    pub fn prepare(&mut self) -> bool {
        if self.is_prepared() {
            return false;
        }

        fn inner<T: FormattableText>(this: &mut Text<T>) {
            this.prepare_runs();
            let result = this.inner.prepare_wrap();
            debug_assert_eq!(result, Ok(()));
        }
        inner(self);
        true
    }

    /// Re-prepare, requesting a redraw or resize as required
    ///
    /// The text is prepared and a redraw is requested. If the allocated size is
    /// too small, a resize is requested.
    ///
    /// This is typically called after updating a `Text` object in a widget.
    pub fn reprepare_action(&mut self, cx: &mut ConfigCx) {
        if self.prepare() {
            let (tl, br) = self.forme_unchecked().bounding_box();
            let bounds: Vec2 = self.rect().size.cast();
            if tl.0 < 0.0 || tl.1 < 0.0 || br.0 > bounds.0 || br.1 > bounds.1 {
                cx.resize();
            }
        }
        cx.redraw();
    }

    /// Draw text with specified color
    ///
    /// The given `color` is used, ignoring [`Self::color_tokens`]
    /// Decorations are inferred from [`Text::decorations`].
    pub fn draw_with_color(&self, mut draw: DrawCx, color: text::Color) {
        if let Ok(forme) = self.forme_if_ready() {
            let rect = self.rect();
            let tokens = [(0, TextColors {
                text: color,
                ..Default::default()
            })];
            draw.text(rect.pos, rect, forme, &tokens);
            draw.decorate_text(rect.pos, rect, forme, self.decorations());
        }
    }
}

impl<'a> Text<&'a str> {
    /// Use the specified text colors
    ///
    /// This is a convenience method. Construct a [`Decorated`] text
    /// directly for more control.
    pub fn with_colors(self, colors: TextColors) -> Text<Decorated<&'a str>> {
        Text {
            inner: self.inner,
            text: Decorated::from(self.text).with_colors(colors),
        }
    }

    /// Use the specified text foreground color
    ///
    /// This is a convenience method. Construct a [`Decorated`] text
    /// directly for more control.
    pub fn with_color(self, color: Color) -> Text<Decorated<&'a str>> {
        Text {
            inner: self.inner,
            text: Decorated::from(self.text).with_color(color),
        }
    }
}

impl Text<String> {
    /// Use the specified text colors
    ///
    /// This is a convenience method. Construct a [`Decorated`] text
    /// directly for more control.
    pub fn with_colors(self, colors: TextColors) -> Text<Decorated<String>> {
        Text {
            inner: self.inner,
            text: Decorated::from(self.text).with_colors(colors),
        }
    }

    /// Use the specified text foreground color
    ///
    /// This is a convenience method. Construct a [`Decorated`] text
    /// directly for more control.
    pub fn with_color(self, color: Color) -> Text<Decorated<String>> {
        Text {
            inner: self.inner,
            text: Decorated::from(self.text).with_color(color),
        }
    }

    /// Insert a `text` at the given position
    ///
    /// This may be used to edit the raw text instead of replacing it.
    /// One must call [`Text::prepare`] afterwards.
    ///
    /// Currently this is not significantly more efficient than
    /// [`Text::set_text`]. This may change in the future (TODO).
    #[inline]
    pub fn insert_str(&mut self, index: usize, text: &str) {
        self.text.insert_str(index, text);
        self.require_reprepare();
    }

    /// Replace a section of text
    ///
    /// This may be used to edit the raw text instead of replacing it.
    /// One must call [`Text::prepare`] afterwards.
    ///
    /// One may simulate an unbounded range by via `start..usize::MAX`.
    ///
    /// Currently this is not significantly more efficient than
    /// [`Text::set_text`]. This may change in the future (TODO).
    #[inline]
    pub fn replace_range(&mut self, range: std::ops::Range<usize>, replace_with: &str) {
        self.text.replace_range(range, replace_with);
        self.require_reprepare();
    }

    /// Replace the whole text
    ///
    /// It is recommended to only call this when `text != self.as_str()` since
    /// text preparation is relatively slow.
    #[inline]
    pub fn set_string(&mut self, text: String) {
        self.text = text;
        self.require_reprepare();
    }
}
