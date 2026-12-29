// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Widget extension traits

use super::*;
#[allow(unused)] use kas::Events;
use kas::Widget;
use kas::dir::Directional;
use kas::geom::Vec2;
use kas::layout::{self, AlignHints};
use kas::text::AccessString;
use kas::theme::{Color, MarginStyle};
use std::fmt::Debug;

/// Provides `.map_any()`
///
/// TODO: move to `AdaptWidget` with `where Self::Data == ()` constraint
/// once supported (Rust#20041).
pub trait AdaptWidgetAny: Widget<Data = ()> + Sized {
    /// Map any input data to `()`
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn map_any<A>(self) -> MapAny<A, Self> {
        MapAny::new(self)
    }
}
impl<W: Widget<Data = ()>> AdaptWidgetAny for W {}

/// Provides some convenience methods on widgets
pub trait AdaptWidget: Widget + Sized {
    /// Apply an alignment hint
    ///
    /// The inner widget chooses how to apply (or ignore) this hint.
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn align(self, hints: AlignHints) -> Align<Self> {
        Align::new(self, hints)
    }

    /// Adjust horizontal alignment
    ///
    /// This is essentially sugar over [`Self::align`], providing only a
    /// horizontal alignment hint.
    /// The inner widget chooses how to apply (or ignore) this hint.
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn h_align(self, align: layout::Align) -> Align<Self> {
        Align::new(self, AlignHints {
            horiz: Some(align),
            vert: None,
        })
    }

    /// Adjust vertical alignment
    ///
    /// This is essentially sugar over [`Self::align`], providing only a
    /// vertical alignment hint.
    /// The inner widget chooses how to apply (or ignore) this hint.
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn v_align(self, align: layout::Align) -> Align<Self> {
        Align::new(self, AlignHints {
            horiz: None,
            vert: Some(align),
        })
    }

    /// Apply an alignment hint, squash and align the result
    ///
    /// The inner widget chooses how to apply (or ignore) this hint.
    /// The widget is then prevented from stretching beyond its ideal size,
    /// aligning within the available rect.
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn pack(self, hints: AlignHints) -> Pack<Self> {
        Pack::new(self, hints)
    }

    /// Adjust stretch policy
    ///
    /// Replaces the stretch policy of the inner widget.
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn with_stretch(
        self,
        horiz: impl Into<Option<Stretch>>,
        vert: impl Into<Option<Stretch>>,
    ) -> WithStretch<Self> {
        WithStretch::new(self, horiz, vert)
    }

    /// Set the margin style (single)
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn with_margin_style(self, style: MarginStyle) -> WithMarginStyle<Self> {
        WithMarginStyle::new(self, style, style)
    }

    /// Set the margin styles (horizontal, vertical)
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn with_margin_style_hv(self, horiz: MarginStyle, vert: MarginStyle) -> WithMarginStyle<Self> {
        WithMarginStyle::new(self, horiz, vert)
    }

    /// Contain in a size allocation of at least `size` (virtual pixels)`
    ///
    /// Example: `Label::new("text").contain_in((100.0, 50.0))`.
    #[must_use]
    fn contain_in(self, size: impl Into<Vec2>) -> Container<Self> {
        Container::new(self, size.into())
    }

    /// Contain in a size allocation of at least `size` by `size` (virtual pixels)`
    #[must_use]
    fn contain_in_square(self, size: f32) -> Container<Self> {
        Container::new(self, Vec2::splat(size))
    }

    /// Draw a flat background behind self
    #[must_use]
    fn with_background(self, color: Color) -> Background<Self> {
        Background::new(self, color)
    }

    /// Draw a flat background with rounded corners behind self
    ///
    /// Correct draw order with respect to the rounded corners is not guaranteed
    /// for all contents; see notes on [`BackgroundRounded`].
    #[must_use]
    fn with_rounded_background(self, radius: f32, color: Color) -> BackgroundRounded<Self> {
        BackgroundRounded::new(self, radius, color)
    }

    /// Draw a circle behind self
    ///
    /// Correct draw order is not guaranteed for all contents; see notes on
    /// [`BackgroundCircle`].
    #[must_use]
    fn with_background_circle(self, color: Color) -> BackgroundCircle<Self> {
        BackgroundCircle::new(self, color)
    }

    /// Map data type via a function
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn map<A, F>(self, f: F) -> Map<A, Self, F>
    where
        F: for<'a> Fn(&'a A) -> &'a Self::Data,
    {
        Map::new(self, f)
    }

    /// Call the given closure on [`Events::configure`]
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn on_configure<F>(self, f: F) -> AdaptEvents<Self>
    where
        F: Fn(&mut AdaptConfigCx, &mut Self) + Send + 'static,
    {
        AdaptEvents::new(self).on_configure(f)
    }

    /// Call the given closure on [`Events::update`]
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn on_update<F>(self, f: F) -> AdaptEvents<Self>
    where
        F: Fn(&mut AdaptConfigCx, &mut Self, &Self::Data) + Send + 'static,
    {
        AdaptEvents::new(self).on_update(f)
    }

    /// Add a handler on message of type `M`
    ///
    /// Where access to input data is required, use [`Self::on_messages`] instead.
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn on_message<M, H>(self, handler: H) -> AdaptEvents<Self>
    where
        M: Debug + 'static,
        H: Fn(&mut AdaptEventCx, &mut Self, M) + Send + 'static,
    {
        AdaptEvents::new(self).on_message(handler)
    }

    /// Add a child handler to map messages of type `M` to `N`
    ///
    /// # Example
    ///
    /// ```
    /// use kas::messages::Select;
    /// use kas_widgets::{AdaptWidget, Row, Tab};
    /// use kas::dir::Direction;
    /// use kas::theme::FrameStyle;
    ///
    /// #[derive(Clone, Debug)]
    /// struct MsgSelectIndex(usize);
    ///
    /// let tabs = Row::new([Tab::new("A", FrameStyle::ActiveTab(Direction::Up))])
    ///     .map_message(|index, Select| MsgSelectIndex(index));
    /// ```
    fn map_message<M, N, H>(self, handler: H) -> AdaptEvents<Self>
    where
        M: Debug + 'static,
        N: Debug + 'static,
        H: Fn(usize, M) -> N + Send + 'static,
    {
        AdaptEvents::new(self).map_message(handler)
    }

    /// Add a generic message handler
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn on_messages<H>(self, handler: H) -> AdaptEvents<Self>
    where
        H: Fn(&mut AdaptEventCx, &mut Self, &Self::Data) + Send + 'static,
    {
        AdaptEvents::new(self).on_messages(handler)
    }

    /// Construct a wrapper which conditionally draws the `inner` widget
    #[must_use]
    fn draw_if<C: Fn(&mut ConfigCx, &Self::Data) -> bool>(self, draw_if: C) -> DrawIf<Self, C> {
        DrawIf::new(self, draw_if)
    }

    /// Construct a wrapper widget adding a label
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn with_label<D, T>(self, direction: D, label: T) -> WithLabel<Self, D>
    where
        D: Directional,
        T: Into<AccessString>,
    {
        WithLabel::new_dir(self, direction, label)
    }

    /// Construct a wrapper widget adding a hidden label
    ///
    /// This label is not normally visible but may be read by accessibility
    /// tools and tooltips.
    ///
    /// Returns a wrapper around the input widget.
    #[must_use]
    fn with_hidden_label<T: ToString>(self, label: T) -> WithHiddenLabel<Self> {
        WithHiddenLabel::new(self, label)
    }

    /// Construct an [`Adapt`] widget over input
    #[inline]
    #[must_use]
    fn with_state<A>(self, state: Self::Data) -> Adapt<A, Self> {
        Adapt::new(self, state)
    }
}
impl<W: Widget> AdaptWidget for W {}
