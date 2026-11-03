// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Types used by size rules

use super::SizeRules;
use crate::dir::Directional;
use crate::geom::{Offset, Size, Vec2};
use cast::{Cast, CastTo, Ceil, Conv, ConvTo, Nearest, Rounding};

// for doc use
#[allow(unused)] use crate::theme::SizeCx;

/// Logical (pre-scaling) pixel size
///
/// A measure of size in "logical pixels". May be used to define scalable
/// layouts.
#[derive(Copy, Clone, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LogicalSize(pub f32, pub f32);

impl LogicalSize {
    /// Convert to physical pixels
    ///
    /// Values are multiplied by the window's scale factor and cast to nearest.
    pub fn to_physical(self, scale_factor: f32) -> Size {
        let w = i32::conv_to(Nearest, self.0 * scale_factor);
        let h = i32::conv_to(Nearest, self.1 * scale_factor);
        Size(w, h)
    }

    /// Build [`SizeRules`] for a given `scale_factor`
    #[inline]
    pub fn build_rules(self, scale_factor: f32) -> LogicalBuilder {
        LogicalBuilder::new(self, scale_factor)
    }

    /// Take horizontal/vertical axis component
    pub fn extract(self, dir: impl Directional) -> f32 {
        match dir.is_vertical() {
            false => self.0,
            true => self.1,
        }
    }

    /// Take component and scale
    pub fn extract_scaled(self, dir: impl Directional, scale_factor: f32) -> i32 {
        (self.extract(dir) * scale_factor).cast_to(Nearest)
    }
}

impl From<(f32, f32)> for LogicalSize {
    #[inline]
    fn from((w, h): (f32, f32)) -> Self {
        LogicalSize(w, h)
    }
}

impl<R: Rounding> ConvTo<(i32, i32), R> for LogicalSize
where
    f32: ConvTo<i32, R>,
{
    type Error = <f32 as ConvTo<i32, R>>::Error;

    #[inline]
    fn try_conv_to(mode: R, (w, h): (i32, i32)) -> Result<Self, Self::Error> {
        Ok(LogicalSize(w.try_cast_to(mode)?, h.try_cast_to(mode)?))
    }
}

impl<R: Rounding> ConvTo<(u32, u32), R> for LogicalSize
where
    f32: ConvTo<u32, R>,
{
    type Error = <f32 as ConvTo<u32, R>>::Error;

    #[inline]
    fn try_conv_to(mode: R, (w, h): (u32, u32)) -> Result<Self, Self::Error> {
        Ok(LogicalSize(w.try_cast_to(mode)?, h.try_cast_to(mode)?))
    }
}

impl From<LogicalSize> for Vec2 {
    #[inline]
    fn from(LogicalSize(w, h): LogicalSize) -> Self {
        Vec2(w, h)
    }
}

/// Margin sizes
///
/// Used by the layout system for margins around child widgets. Margins may be
/// drawn in and handle events like any other widget area.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Margins {
    /// Size of horizontal margins
    pub horiz: (u16, u16),
    /// Size of vertical margins
    pub vert: (u16, u16),
}

impl Margins {
    /// Zero-sized margins
    pub const ZERO: Margins = Margins::splat(0);

    /// Margins with equal size on each edge.
    #[inline]
    pub const fn splat(size: u16) -> Self {
        Margins::hv_splat((size, size))
    }

    /// Margins via horizontal and vertical sizes
    #[inline]
    pub const fn hv(horiz: (u16, u16), vert: (u16, u16)) -> Self {
        Margins { horiz, vert }
    }

    /// Margins via horizontal and vertical sizes
    #[inline]
    pub const fn hv_splat((h, v): (u16, u16)) -> Self {
        Margins {
            horiz: (h, h),
            vert: (v, v),
        }
    }

    /// Yield an [`Offset`] derived from the top, left margins
    #[inline]
    pub fn as_offset(&self) -> Offset {
        Offset(self.horiz.0.into(), self.vert.0.into())
    }

    /// Sum of horizontal margins
    #[inline]
    pub fn sum_horiz(&self) -> i32 {
        i32::from(self.horiz.0) + i32::from(self.horiz.1)
    }

    /// Sum of vertical margins
    #[inline]
    pub fn sum_vert(&self) -> i32 {
        i32::from(self.vert.0) + i32::from(self.vert.1)
    }

    /// Pad a size with margins
    pub fn pad(self, size: Size) -> Size {
        Size::new(size.0 + self.sum_horiz(), size.1 + self.sum_vert())
    }

    /// Extract one component, based on a direction
    ///
    /// This merely extracts the horizontal or vertical component.
    /// It never negates it, even if the axis is reversed.
    #[inline]
    pub fn extract<D: Directional>(self, dir: D) -> (u16, u16) {
        match dir.is_vertical() {
            false => self.horiz,
            true => self.vert,
        }
    }
}

impl From<Size> for Margins {
    fn from(size: Size) -> Self {
        Margins::hv_splat(size.cast())
    }
}

/// Priority for stretching widgets beyond ideal size
///
/// When more space is available than required to meet widgets' "ideal size",
/// that extra space is allocated based on the `Stretch` priority: the widget(s)
/// with the highest priority level represented are allocated extra space (the
/// excess is evenly divided between these widgets).
///
/// Note that `Stretch` only affects how much space is *made available*, not
/// how that space is used. By default, widgets expand to fill all space made
/// available to them; any other behaviour requires alignment.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Ord, PartialOrd, Hash)]
pub enum Stretch {
    /// Prefer no stretching
    ///
    /// This is the default value and indicates that stretching is undesirable,
    /// but does not prevent it.
    #[default]
    None,
    /// Fill unwanted space
    ///
    /// The main use of this is to force layout with a `Filler` widget.
    Filler,
    /// Extra space is considered of low utility (but higher than `Filler`)
    Low,
    /// Extra space is considered of high utility
    High,
    /// Greedily consume as much space as possible
    Maximize,
}

/// [`SizeRules`] builder
pub struct LogicalBuilder {
    size: LogicalSize,
    scale_factor: f32,
    ideal_factor: f32,
    margin: f32,
    stretch: Stretch,
}

impl LogicalBuilder {
    /// Construct from mandatory arguments: `size` and `scale_factor`
    pub fn new(size: impl Into<LogicalSize>, scale_factor: f32) -> Self {
        Self {
            size: size.into(),
            scale_factor,
            ideal_factor: 1.0,
            margin: 0.0,
            stretch: Stretch::None,
        }
    }

    /// Set the ideal size `factor`
    ///
    /// The minimum size is set directly from the input size. The ideal size is
    /// set from the minimum multiplied by the ideal `factor`.
    /// By default this is `1.0`.
    #[inline]
    pub fn with_ideal_factor(mut self, factor: f32) -> Self {
        self.ideal_factor = factor;
        self
    }

    /// Set all margins (symmetric)
    ///
    /// All margins are set to the same value. By default these are 0.0.
    #[inline]
    pub fn with_margin(mut self, margin: f32) -> Self {
        self.margin = margin;
        self
    }

    /// Set the stretch priority
    ///
    /// By default this is [`Stretch::None`].
    #[inline]
    pub fn with_stretch(mut self, stretch: Stretch) -> Self {
        self.stretch = stretch;
        self
    }

    /// Build [`SizeRules`]
    pub fn build(self, axis: impl Directional) -> SizeRules {
        let min = self.size.extract(axis) * self.scale_factor;
        let ideal = min * self.ideal_factor;
        let margin = self.margin * self.scale_factor;
        SizeRules::new(min.cast_to(Ceil), ideal.cast_to(Ceil), self.stretch)
            .with_margin(margin.cast_to(Nearest))
    }
}

/// Frame size rules
///
/// This is a special variant of [`SizeRules`] for frames. It is assumed that
/// frames are not stretchy (i.e. that min-size equals ideal-size); additionally
/// frame rules have a content offset and a minimum internal margin size.
#[derive(Clone, Copy, Debug)]
pub struct FrameRules {
    size: i32,
    // (pre, post) pairs
    inner: (u16, u16),
    outer: (u16, u16),
}

impl FrameRules {
    pub const ZERO: Self = FrameRules::new_sym(0, 0, 0);

    /// Construct new `FrameRules`
    ///
    /// All parameters use pairs `(first, second)` where `first` is the top/left
    /// component. Parameters `inner` and `outer` are inner and outer margin
    /// sizes respectively while `size` is the frame size.
    ///
    /// Frames have an inner margin, whose size is the maximum of `inner` and
    /// content margins. Additionally, frames have an external margin of size
    /// `outer`.
    #[inline]
    pub const fn new(size: i32, inner: (u16, u16), outer: (u16, u16)) -> Self {
        FrameRules { size, inner, outer }
    }

    /// Construct (symmetric on axis)
    #[inline]
    pub const fn new_sym(size: i32, inner: u16, outer: u16) -> Self {
        Self::new(size, (inner, inner), (outer, outer))
    }

    /// Get the size of the frame itself (excluding margin)
    #[inline]
    pub const fn size(&self) -> i32 {
        self.size
    }

    /// Generate rules for content surrounded by this frame
    ///
    /// Returns the tuple `(rules, offset, size)`:
    ///
    /// -   the generated `rules`
    /// -   the content `offset` within the allocated rect
    /// -   the size consumed by the frame and inner margins (thus the content's
    ///     size will be that allocated for this object minus this `size` value)
    pub fn surround(self, content: SizeRules) -> (SizeRules, i32, i32) {
        let (m0, m1) = content.margins();
        let m0 = m0.max(self.inner.0);
        let m1 = m1.max(self.inner.1);

        let offset = self.size + i32::conv(m0);
        let size = offset + self.size + i32::conv(m1);

        let rules = SizeRules::new(
            content.min_size() + size,
            content.ideal_size() + size,
            content.stretch(),
        )
        .with_margins(self.outer);
        (rules, offset, size)
    }
}
