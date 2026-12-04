// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Theme-applied Text element

use crate::Layout;
use crate::cast::{Cast, CastTo, Ceil};
use crate::geom::{Rect, Vec2};
use crate::layout::{AlignHints, AxisInfo, SizeRules, Stretch};
use crate::text::format::FontToken;
use crate::text::*;
use crate::theme::{DrawCx, SizeCx, TextClass};
use fonts::{FamilySelector, FontSelector, FontSize, FontStyle, FontWeight, FontWidth, Size};
use std::num::NonZeroUsize;

/// A [`Forme`] plus configuration and state tracking
///
/// Fonts are specified through the [`TextClass`] and/or via direct
/// specification using the `set_font*` methods.
///
/// Usage:
/// -   Construct with [`Self::new`]
/// -   Optionally, assign a [`TextClass`] and/or font properties (`set_font*`)
/// -   Call [`Self::configure`]
/// -   Call [`Self::prepare_runs`] or [`Self::prepare_runs_with_tokens`]
/// -   Call [`Layout`] methods like usual
///
/// If the text changes, call [`Self::require_reprepare`] then `prepare_runs*`,
/// then call [`Self::prepare_wrap`] or [`Self::set_rect`] or perform a resize
/// to take account of the new text's size requirements.
#[derive(Clone, Debug)]
pub struct ConfiguredForme {
    pub(super) font: FontSelector,
    pub(super) size: Size,
    class: TextClass,
    font_size: Option<FontSize>,
    persist_family: bool,
    persist_weight: bool,
    persist_width: bool,
    persist_style: bool,
    wrap: bool,
    /// Alignment (`horiz`, `vert`)
    ///
    /// By default, horizontal alignment is left or right depending on the
    /// text direction (see [`Self::direction`]), and vertical alignment
    /// is to the top.
    align: (Align, Align),
    direction: Direction,
    status: Status,

    rect: Rect,
    forme: Forme,
}

impl Layout for ConfiguredForme {
    fn rect(&self) -> Rect {
        self.rect
    }

    /// [`Self::prepare_runs`] should be called before this method otherwise the
    /// result will have zero size.
    fn size_rules(&mut self, cx: &SizeCx, axis: AxisInfo) -> SizeRules {
        let rules = if axis.is_horizontal() {
            if self.wrap() {
                debug_assert!(self.size.is_valid(), "call configure() before sizing!");
                let (min, ideal) = cx.wrapped_line_len(self.class(), self.size);
                let bound: i32 = self
                    .measure_width(ideal.cast())
                    .map(|b| b.cast_to(Ceil))
                    .unwrap_or_default();
                SizeRules::new(bound.min(min), bound.min(ideal), Stretch::Filler)
            } else {
                let bound: i32 = self
                    .measure_width(f32::INFINITY)
                    .map(|b| b.cast_to(Ceil))
                    .unwrap_or_default();
                SizeRules::new(bound, bound, Stretch::Filler)
            }
        } else {
            let wrap_width = self
                .wrap()
                .then(|| axis.other().map(|w| w.cast()))
                .flatten()
                .unwrap_or(f32::INFINITY);
            let bound: i32 = self
                .measure_height(wrap_width, None)
                .map(|b| b.cast_to(Ceil))
                .unwrap_or_default();
            SizeRules::new(bound, bound, Stretch::Filler)
        };

        rules.with_margins(cx.text_margins().extract(axis))
    }

    /// Uses default alignment where alignment is not provided
    fn set_rect(&mut self, _: &mut SizeCx, rect: Rect, hints: AlignHints) {
        self.set_align(hints.complete_default().into());
        if rect.size != self.rect.size {
            if rect.size.0 != self.rect.size.0 {
                self.set_max_status(Status::Shaped);
            } else {
                self.set_max_status(Status::Wrapped);
            }
        }
        self.rect = rect;
        let _ = self.prepare_wrap();
    }

    /// Text color and decorations are not present here; derivative types will
    /// likely need their own implementation of this method.
    fn draw(&self, mut draw: DrawCx) {
        if let Ok(forme) = self.forme_if_ready() {
            let rect = self.rect();
            draw.text(rect.pos, rect, forme, &[]);
        }
    }
}

impl ConfiguredForme {
    /// Construct a new instance
    ///
    /// Uses [`TextClass::Standard`] (see also [`Self::with_class`]).
    #[inline]
    pub fn new(wrap: bool) -> Self {
        ConfiguredForme {
            font: FontSelector::default(),
            size: Size::from_dpem(f32::NAN),
            class: TextClass::Standard,
            font_size: None,
            persist_family: false,
            persist_weight: false,
            persist_width: false,
            persist_style: false,
            wrap,
            align: Default::default(),
            direction: Direction::default(),
            status: Status::Empty,
            rect: Rect::default(),
            forme: Default::default(),
        }
    }

    /// Set text class (inline)
    #[inline]
    pub fn with_class(mut self, class: TextClass) -> Self {
        self.class = class;
        self
    }

    /// Configure font properties
    ///
    /// If font properties have been set via the `set_font*` methods, those
    /// properties are used; other properties are derived from the [`TextClass`]
    /// (see also [theme configuration]).
    ///
    /// It is required to call this method.
    ///
    /// [theme configuration]: crate::config::ThemeConfig
    pub fn configure(&mut self, cx: &SizeCx) {
        let mut font = cx.config().font().get_font_selector(self.class);
        if self.persist_family {
            font.family = self.font.family;
        }
        if self.persist_weight {
            font.weight = self.font.weight;
        }
        if self.persist_width {
            font.width = self.font.width;
        }
        if self.persist_style {
            font.style = self.font.style;
        }
        let size = if let Some(font_size) = self.font_size {
            let config = cx.config();
            let px = match font_size {
                FontSize::Absolute(px) => px,
                FontSize::Relative(rel) => config.font().font_size(self.class) * rel,
            };
            px.scale_by(config.scale_factor())
        } else {
            cx.font_size(self.class)
        };
        if font != self.font || size != self.size {
            self.font = font;
            self.size = size;
            self.require_reprepare();
        }
    }

    /// Force full repreparation of text
    ///
    /// This should be called if the text changes.
    #[inline]
    pub fn require_reprepare(&mut self) {
        self.status = Status::Empty;
    }

    /// Get text class
    #[inline]
    pub fn class(&self) -> TextClass {
        self.class
    }

    /// Set text class
    ///
    /// This controls line-wrapping, font and font size selection.
    #[inline]
    pub fn set_class(&mut self, class: TextClass) {
        self.class = class;
    }

    /// Get whether long lines are automatically wrapped
    #[inline]
    pub fn wrap(&self) -> bool {
        self.wrap
    }

    /// Set whether long lines are automatically wrapped
    #[inline]
    pub fn set_wrap(&mut self, wrap: bool) {
        self.wrap = wrap;
    }

    /// Set the font size
    ///
    /// The given `size` is used instead of that derived from the
    /// [`TextClass`]. If the size is relative, the class-specific size is
    /// scaled.
    ///
    /// Note that effect tokens may still affect font selection.
    ///
    /// It is necessary to call [`Self::configure`] after calling this.
    #[inline]
    pub fn set_font_size(&mut self, size: FontSize) {
        self.font_size = Some(size);
        self.require_reprepare();
    }

    /// Set the font size (pre-scaled)
    ///
    /// This may be called after [`Self::configure`] to set a precise
    /// font size (in physical pixels). Its effect is overwritten by
    /// [`Self::configure`].
    ///
    /// Note that effect tokens may still affect font selection.
    ///
    /// It is necessary to call [`Self::prepare_runs`] or
    /// [`Self::prepare_runs_with_tokens`] after calling this.
    #[inline]
    pub fn set_scaled_font_size(&mut self, size: Size) {
        if size != self.size {
            self.size = size;
            self.require_reprepare();
        }
    }

    /// Set all font properties (except size)
    ///
    /// The given `font` properties are used instead of those derived from the
    /// [`TextClass`].
    ///
    /// Note that effect tokens may still affect font selection.
    ///
    /// It is necessary to call [`Self::configure`] after calling this.
    pub fn set_font(&mut self, font: FontSelector) {
        self.font = font;
        self.persist_family = true;
        self.persist_width = true;
        self.persist_weight = true;
        self.persist_style = true;
        self.require_reprepare();
    }

    /// Set the font family
    ///
    /// The given `family` is used instead of that derived from the
    /// [`TextClass`].
    ///
    /// Note that effect tokens may still affect font selection.
    ///
    /// It is necessary to call [`Self::configure`] after calling this.
    pub fn set_font_family(&mut self, family: FamilySelector) {
        self.font.family = family;
        self.persist_family = true;
        self.require_reprepare();
    }

    /// Set the font weight
    ///
    /// The given `weight` is used instead of that derived from the
    /// [`TextClass`].
    ///
    /// Note that effect tokens may still affect font selection.
    ///
    /// It is necessary to call [`Self::configure`] after calling this.
    pub fn set_font_weight(&mut self, weight: FontWeight) {
        self.font.weight = weight;
        self.persist_weight = true;
        self.require_reprepare();
    }

    /// Set the font width
    ///
    /// The given `width` is used instead of that derived from the
    /// [`TextClass`].
    ///
    /// Note that effect tokens may still affect font selection.
    ///
    /// It is necessary to call [`Self::configure`] after calling this.
    pub fn set_font_width(&mut self, width: FontWidth) {
        self.font.width = width;
        self.persist_width = true;
        self.require_reprepare();
    }

    /// Set the font style
    ///
    /// The given `style` is used instead of that derived from the
    /// [`TextClass`].
    ///
    /// Note that effect tokens may still affect font selection.
    ///
    /// It is necessary to call [`Self::configure`] after calling this.
    pub fn set_font_style(&mut self, style: FontStyle) {
        self.font.style = style;
        self.persist_style = true;
        self.require_reprepare();
    }

    /// Get the base text direction
    #[inline]
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// Set the base text direction
    ///
    /// It is necessary to [`prepare`] the text after calling this.
    ///
    /// [`prepare`]: super::Text::prepare
    #[inline]
    pub fn set_direction(&mut self, direction: Direction) {
        if direction != self.direction {
            self.direction = direction;
            self.require_reprepare();
        }
    }

    /// Get text (horizontal, vertical) alignment
    #[inline]
    pub fn align(&self) -> (Align, Align) {
        self.align
    }

    /// Set text alignment
    ///
    /// When vertical alignment is [`Align::Default`], [`prepare`] will
    /// set the vertical size of this [`Layout`] to that of the text.
    ///
    /// It is necessary to [`prepare`] the text after calling this.
    ///
    /// [`prepare`]: super::Text::prepare
    #[inline]
    pub fn set_align(&mut self, align: (Align, Align)) {
        if align != self.align {
            if align.0 == self.align.0 {
                self.set_max_status(Status::Wrapped);
            } else {
                self.set_max_status(Status::Shaped);
            }
            self.align = align;
        }
    }

    /// Get the base directionality of the text
    ///
    /// This returns the direction inferred during run-breaking if available,
    /// falling back to [`Direction::text_is_rtl`].
    #[inline]
    pub fn text_is_rtl(&self, text: &str) -> bool {
        if self.status >= Status::Shaped {
            self.forme.text_is_rtl()
        } else {
            self.direction.text_is_rtl(text)
        }
    }

    /// Check whether it is required to (re)prepare runs
    #[inline]
    pub fn needs_run_preparation(&self) -> bool {
        self.status < Status::Shaped
    }

    /// Check whether the status is at least `status`
    #[inline]
    fn check_status(&self, status: Status) -> Result<(), NotReady> {
        if self.status >= status { Ok(()) } else { Err(NotReady) }
    }

    /// Check whether the text is fully prepared and ready for usage
    #[inline]
    pub fn is_prepared(&self) -> bool {
        self.status == Status::Ready
    }

    /// Adjust status to indicate a required action
    ///
    /// This is used to notify that some step of preparation may need to be
    /// repeated. The internally-tracked status is set to the minimum of
    /// `status` and its previous value.
    #[inline]
    fn set_max_status(&mut self, status: Status) {
        self.status = self.status.min(status);
    }

    /// Set status
    #[inline]
    fn set_status(&mut self, status: Status) {
        self.status = status;
    }

    /// Prepare text: perform run-breaking and shaping
    ///
    /// Since this work is expensive, internal status tracking is used to avoid
    /// unnecessarily repeating it. Call [`Self::require_reprepare`] before this
    /// method if the `text` has changed.
    pub fn prepare_runs(&mut self, text: &str) {
        if self.status >= Status::Shaped {
            return;
        }

        let direction = self.direction();
        let (font, size) = (self.font, self.size);
        self.forme_mut_unchecked()
            .set_text(text, direction)
            .with_font(.., font, size)
            .expect("no suitable font found");

        self.set_status(Status::Shaped);
    }

    /// Prepare text: perform run-breaking and shaping using the given tokens
    ///
    /// Since this work is expensive, internal status tracking is used to avoid
    /// unnecessarily repeating it. Call [`Self::require_reprepare`] before this
    /// method if the `text` has changed.
    ///
    /// The `font_tokens` iterator must not be empty and the first token yielded
    /// must have [`FontToken::start`] == 0. (Failure to do so will result in an
    /// error on debug builds and usage of default values on release builds.)
    ///
    /// # Example
    ///
    /// ```rust
    /// # use kas_core::text::{ConfiguredForme, format::FontToken, fonts};
    /// let mut forme = ConfiguredForme::new(true);
    /// forme.prepare_runs_with_tokens("Hello world", std::iter::once(FontToken {
    ///     start: 0,
    ///     size: fonts::Size::from_dpem(16.0),
    ///     font: Default::default(),
    /// }));
    /// forme.prepare_wrap();
    /// // forme is now ready
    /// ```
    pub fn prepare_runs_with_tokens(
        &mut self,
        text: &str,
        font_tokens: impl Iterator<Item = FontToken>,
    ) {
        if self.status >= Status::Shaped {
            return;
        }

        let direction = self.direction();
        self.forme_mut_unchecked()
            .set_text(text, direction)
            .with_tokens(font_tokens, false)
            .expect("no suitable font found");

        self.set_status(Status::Shaped);
    }

    /// Prepare text: perform line wrapping and alignment
    ///
    /// It is required to call [`Self::prepare_runs`] or
    /// [`Self::prepare_runs_with_tokens`] at least once before this method;
    /// if this has not been done then this method will return `Err(NotReady)`.
    ///
    /// This method performs line-wrapping and alignment as required (using
    /// internal status tracking). After it succeeds, [`Self::is_prepared`]
    /// will return `true`.
    ///
    /// This method is called automatically by [`Self::set_rect`].
    pub fn prepare_wrap(&mut self) -> Result<(), NotReady> {
        if self.status < Status::Shaped {
            return Err(NotReady);
        }
        let align = self.align();

        if self.status == Status::Shaped {
            let align_width = self.rect.size.0.cast();
            let wrap_width = if !self.wrap() { f32::INFINITY } else { align_width };
            self.forme_mut_unchecked()
                .prepare_lines(wrap_width, align_width, align.0);
        }

        if self.status <= Status::Wrapped {
            let h = self.rect.size.1.cast();
            self.forme_mut_unchecked().vertically_align(h, align.1);
        }

        self.set_status(Status::Ready);
        Ok(())
    }

    /// Read the [`Forme`], if fully prepared
    #[inline]
    pub fn forme_if_ready(&self) -> Result<&Forme, NotReady> {
        self.check_status(Status::Ready)?;
        Ok(self.forme_unchecked())
    }

    /// Read the [`Forme`], if at least wrapped
    #[inline]
    pub fn forme_if_wrapped(&self) -> Result<&Forme, NotReady> {
        self.check_status(Status::Wrapped)?;
        Ok(self.forme_unchecked())
    }

    /// Get read access to the [`Forme`] regardless of status
    #[inline]
    pub fn forme_unchecked(&self) -> &Forme {
        &self.forme
    }

    /// Get write access to the [`Forme`] regardless of status
    #[inline]
    pub fn forme_mut_unchecked(&mut self) -> &mut Forme {
        &mut self.forme
    }

    /// Offset prepared content to avoid left-overhangs
    ///
    /// This might be called after [`prepare`][super::Text::prepare] to ensure
    /// content does not overhang to the left (i.e. that the x-component of the
    /// first [`Vec2`] returned by [`Self::bounding_box`] is not negative).
    ///
    /// This is a special utility intended for content which may be scrolled
    /// using the size reported by [`Self::bounding_box`]. Note that while
    /// vertical alignment is untouched by this method, text is never aligned
    /// above the top (the first y-component is never negative).
    #[inline]
    pub fn ensure_no_left_overhang(&mut self) {
        self.forme.ensure_non_negative_alignment();
    }

    /// Get the size of the required bounding box
    ///
    /// This is the position of the upper-left and lower-right corners of a
    /// bounding box on content.
    /// Alignment and size do affect the result.
    #[inline]
    pub fn bounding_box(&self) -> Result<(Vec2, Vec2), NotReady> {
        let (tl, br) = self.forme_if_wrapped()?.bounding_box();
        Ok((tl.into(), br.into()))
    }

    /// Get the number of lines (after wrapping)
    ///
    /// See [`Forme::num_lines`].
    #[inline]
    pub fn num_lines(&self) -> Result<usize, NotReady> {
        Ok(self.forme_if_wrapped()?.num_lines())
    }

    /// Get line properties
    #[inline]
    pub fn get_line(&self, index: usize) -> Result<Option<&Line>, NotReady> {
        Ok(self.forme_if_wrapped()?.get_line(index))
    }

    /// Iterate over line properties
    ///
    /// [Requires status][Self#status-of-preparation]: lines have been wrapped.
    #[inline]
    pub fn lines(&self) -> Result<impl Iterator<Item = &Line>, NotReady> {
        Ok(self.forme_if_wrapped()?.lines())
    }

    /// Find the line containing text `index`
    ///
    /// Returns the line number and the text-range of the line.
    /// See [`Forme::find_line`].
    #[inline]
    pub fn find_line(
        &self,
        index: usize,
    ) -> Result<Option<(usize, std::ops::Range<usize>)>, NotReady> {
        Ok(self.forme_if_wrapped()?.find_line(index))
    }

    /// Get the directionality of the current line
    ///
    /// See [`Forme::line_is_rtl`].
    #[inline]
    pub fn line_is_rtl(&self, line: usize) -> Result<Option<bool>, NotReady> {
        Ok(self.forme_if_wrapped()?.line_is_rtl(line))
    }

    /// Find the text index for the glyph nearest the given `pos`
    ///
    /// See [`Forme::text_index_nearest`].
    #[inline]
    pub fn text_index_nearest(&self, pos: Vec2) -> Result<usize, NotReady> {
        Ok(self.forme_if_ready()?.text_index_nearest(pos.into()))
    }

    /// Find the text index nearest horizontal-coordinate `x` on `line`
    ///
    /// See [`Forme::line_index_nearest`].
    #[inline]
    pub fn line_index_nearest(&self, line: usize, x: f32) -> Result<Option<usize>, NotReady> {
        Ok(self.forme_if_wrapped()?.line_index_nearest(line, x))
    }

    /// Measure required width, up to some `max_width`
    ///
    /// This method allows calculation of the width requirement of a text object
    /// without full wrapping and glyph placement. Whenever the requirement
    /// exceeds `max_width`, the algorithm stops early, returning `max_width`.
    ///
    /// The return value is unaffected by alignment and wrap configuration.
    pub fn measure_width(&self, max_width: f32) -> Result<f32, NotReady> {
        if self.status >= Status::Shaped {
            Ok(self.forme.measure_width(max_width))
        } else {
            Err(NotReady)
        }
    }

    /// Measure required vertical height, wrapping as configured
    ///
    /// Stops after `max_lines`, if provided.
    pub fn measure_height(
        &self,
        wrap_width: f32,
        max_lines: Option<NonZeroUsize>,
    ) -> Result<f32, NotReady> {
        if self.status >= Status::Shaped {
            Ok(self.forme.measure_height(wrap_width, max_lines))
        } else {
            Err(NotReady)
        }
    }

    /// Find the starting position (top-left) of the glyph at the given index
    ///
    /// See [`Forme::text_glyph_pos`].
    pub fn text_glyph_pos(&self, index: usize) -> Result<MarkerPosIter, NotReady> {
        Ok(self.forme_if_ready()?.text_glyph_pos(index))
    }
}

#[cfg(test)]
#[test]
fn sizes() {
    use std::mem::size_of;
    // NOTE: The size of ConfiguredForme is measured as 256 bytes on 64-bit
    // Linux, 264 bits on macOS and Windows.
    assert_eq!(size_of::<ConfiguredForme>(), size_of::<Forme>() + 56);
}
