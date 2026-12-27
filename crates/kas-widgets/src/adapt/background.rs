// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Adapters to draw a background

use kas::prelude::*;

#[impl_self]
mod Background {
    /// Draws a flat background behind an `inner` widget.
    #[autoimpl(Deref, DerefMut using self.inner)]
    #[derive_widget]
    pub struct Background<W: Widget> {
        #[widget]
        pub inner: W,
        color: Color,
    }

    impl Self {
        /// Construct
        #[inline]
        #[must_use]
        pub fn new(inner: W, color: Color) -> Self {
            Background { inner, color }
        }

        /// Set the background color
        pub fn set_background_color(&mut self, cx: &mut dyn CanRedraw, color: Color) {
            self.color = color;
            cx.redraw();
        }
    }

    impl Layout for Self {
        fn draw(&self, mut cx: DrawCx) {
            let quad = self.rect().cast();
            let color = self.color.as_background(cx.palette());
            cx.draw().rect(quad, color);

            self.inner.draw(cx.re_with_background(self.color));
        }
    }
}

#[impl_self]
mod BackgroundRounded {
    /// Draws a flat background with rounded corners behind an `inner` widget.
    ///
    /// This does not add any margin to the contents for the internal corner
    /// radius; if you want that consider using a [`Frame`](crate::Frame) widget
    /// instead.
    ///
    /// If the `inner` widget draws content (other than text or images) which
    /// overlaps the rounded corners, draw artifacts may result; see
    /// [draw order](kas::draw#draw-order).
    ///
    /// Rounded corners require [`DrawCx::draw_rounded`] support.
    #[autoimpl(Deref, DerefMut using self.inner)]
    #[derive_widget]
    pub struct BackgroundRounded<W: Widget> {
        #[widget]
        pub inner: W,
        radius_px: f32,
        radius: f32,
        color: Color,
    }

    impl Self {
        /// Construct
        ///
        /// With the given corner `radius` and `color`.
        #[inline]
        #[must_use]
        pub fn new(inner: W, radius: f32, color: Color) -> Self {
            BackgroundRounded {
                inner,
                radius_px: radius,
                radius,
                color,
            }
        }

        /// Set the corner radius
        pub fn set_corner_radius(&mut self, cx: &mut dyn CanRedraw, radius: f32) {
            self.radius_px = radius;
            self.radius = radius * cx.scale_factor();
            cx.redraw();
        }

        /// Set the background color
        pub fn set_background_color(&mut self, cx: &mut dyn CanRedraw, color: Color) {
            self.color = color;
            cx.redraw();
        }
    }

    impl Layout for Self {
        fn draw(&self, mut cx: DrawCx) {
            let quad = self.rect().cast();
            let color = self.color.as_background(cx.palette());
            if let Some(draw) = cx.draw_rounded() {
                draw.rounded_rect(quad, self.radius, color);
            } else {
                cx.draw().rect(quad, color)
            }

            self.inner.draw(cx.re_with_background(self.color));
        }
    }

    impl Events for Self {
        fn configure(&mut self, cx: &mut ConfigCx) {
            self.radius = self.radius_px * cx.scale_factor();
        }
    }
}

#[impl_self]
mod BackgroundCircle {
    /// Draws a circle behind an `inner` widget.
    ///
    /// The circle is sized automatically, as large as possible while remaining
    /// circular, within the allocated `rect`.
    ///
    /// This does not add any margin to the size of the `inner` widget, nor are
    /// the `inner` widget's contents visually constrained to the drawn circle.
    ///
    /// If the `inner` widget draws content (other than text or images) which
    /// overlaps the rounded corners, draw artifacts may result; see
    /// [draw order](kas::draw#draw-order).
    ///
    /// Requires [`DrawCx::draw_rounded`] support.
    #[autoimpl(Deref, DerefMut using self.inner)]
    #[derive_widget]
    pub struct BackgroundCircle<W: Widget> {
        #[widget]
        pub inner: W,
        color: Color,
    }

    impl Self {
        /// Construct
        #[inline]
        #[must_use]
        pub fn new(inner: W, color: Color) -> Self {
            BackgroundCircle { inner, color }
        }

        /// Set the circle's draw color
        pub fn set_circle_color(&mut self, cx: &mut dyn CanRedraw, color: Color) {
            self.color = color;
            cx.redraw();
        }
    }

    impl Layout for Self {
        fn draw(&self, mut cx: DrawCx) {
            let color = self.color.as_background(cx.palette());
            if let Some(draw) = cx.draw_rounded() {
                let mut rect = self.rect();
                let size = Size::splat(rect.size.0.min(rect.size.1));
                rect.pos += (rect.size - size) / 2;
                rect.size = size;
                draw.circle(rect.cast(), 0.0, color);
            }

            self.inner.draw(cx.re_with_background(self.color));
        }
    }
}
