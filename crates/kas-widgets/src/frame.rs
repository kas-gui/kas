// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! A simple frame

use kas::cast::Ceil;
use kas::geom::Vec2;
use kas::prelude::*;
use kas::theme::{Background, FrameStyle};

/// Make a [`Frame`] widget
///
/// # Syntax
///
/// ## Stand-alone usage
///
/// When called as a stand-alone macro, `frame!(inner)` is just syntactic sugar
/// for `Frame::new(inner)`, and yes, this makes the macro pointless.
///
/// ## Usage within widget layout syntax
///
/// When called within [widget layout syntax], `frame!` may be evaluated as a
/// recursive macro and the result does not have a specified type, except that
/// methods [`map_any`], [`align`], [`pack`], [`with_stretch`] and [`with_style`] are
/// supported via emulation.
///
/// # Example
///
/// ```
/// let my_widget = kas_widgets::frame!(kas_widgets::Label::new("content"));
/// ```
///
/// [widget layout syntax]: macro@kas::layout
/// [`map_any`]: crate::AdaptWidgetAny::map_any
/// [`align`]: crate::AdaptWidget::align
/// [`pack`]: crate::AdaptWidget::pack
/// [`with_stretch`]: crate::AdaptWidget::with_stretch
/// [`with_style`]: Frame::with_style
#[macro_export]
macro_rules! frame {
    ( $e:expr ) => {
        $crate::Frame::new($e)
    };
}

#[impl_self]
mod Frame {
    /// A frame around content
    ///
    /// This widget provides a simple abstraction: drawing a frame around its
    /// contents.
    //
    // NOTE: this would use derive mode if that supported custom layout syntax,
    // but it does not. This would allow us to implement Deref to self.inner.
    #[derive(Default)]
    #[widget]
    #[layout(frame!(self.inner).with_style(self.style).with_background(self.bg))]
    pub struct Frame<W: Widget> {
        core: widget_core!(),
        style: FrameStyle,
        bg: Background,
        /// The inner widget
        #[widget]
        pub inner: W,
    }

    impl Events for Self {
        type Data = W::Data;
    }

    impl Self {
        /// Construct a frame
        #[inline]
        pub fn new(inner: W) -> Self {
            Frame {
                core: Default::default(),
                style: FrameStyle::Frame,
                bg: Background::default(),
                inner,
            }
        }

        /// Set the frame style
        #[inline]
        pub fn set_style(&mut self, cx: &mut ConfigCx, style: FrameStyle) {
            self.style = style;
            cx.resize();
        }

        /// Set the frame background color
        ///
        /// Dependant on the [style](Self::with_style), this may not be used.
        #[inline]
        pub fn set_background(&mut self, cx: &mut ConfigCx, bg: Background) {
            self.bg = bg;
            cx.redraw();
        }

        /// Set the frame style (inline)
        ///
        /// The default style is [`FrameStyle::Frame`].
        ///
        /// Note: using [`FrameStyle::NavFocus`] does not automatically make
        /// this widget interactive.
        #[inline]
        #[must_use]
        pub fn with_style(mut self, style: FrameStyle) -> Self {
            self.style = style;
            self
        }

        /// Set the frame background color (inline)
        ///
        /// Dependant on the [style](Self::with_style), this may not be used.
        ///
        /// The default background is [`Background::Default`].
        #[inline]
        #[must_use]
        pub fn with_background(mut self, bg: Background) -> Self {
            self.bg = bg;
            self
        }

        /// Set a minimum size allocation (virtual pixels)
        ///
        /// Converts `Self` into a `Container`, keeping the frame.
        #[inline]
        #[must_use]
        pub fn with_size(self, px_size: Vec2) -> Container<W> {
            Container {
                inner: self,
                px_size,
            }
        }
    }
}

#[impl_self]
mod Container {
    /// Contains an inner widget using internal margins and a minimum size
    ///
    /// Optionally draws a background behind self.
    #[derive(Default)]
    #[autoimpl(Deref, DerefMut using self.inner)]
    #[derive_widget]
    pub struct Container<W: Widget> {
        #[widget]
        pub inner: Frame<W>,
        px_size: Vec2,
    }

    impl Self {
        /// Construct
        #[inline]
        #[must_use]
        pub fn new(inner: W, px_size: Vec2) -> Self {
            Container {
                inner: Frame::new(inner).with_style(FrameStyle::None),
                px_size,
            }
        }

        /// Set the frame background color (inline)
        ///
        /// The default background is [`Background::Default`].
        #[inline]
        #[must_use]
        pub fn with_background(mut self, bg: Background) -> Self {
            self.inner.bg = bg;
            self
        }
    }

    impl Layout for Self {
        fn size_rules(&mut self, cx: &SizeCx, axis: AxisInfo) -> SizeRules {
            let size = i32::conv_to(Ceil, self.px_size.extract(axis) * cx.scale_factor());
            self.inner.size_rules(cx, axis).max_with_scalar(size)
        }
    }
}
