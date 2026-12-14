// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! A container

use kas::cast::Ceil;
use kas::geom::Vec2;
use kas::layout::FrameStorage;
use kas::prelude::*;
use kas::theme::FrameStyle;

#[impl_self]
mod Container {
    /// Contains an inner widget using internal margins and a minimum size
    ///
    /// Optionally draws a background behind self.
    #[widget]
    pub struct Container<W: Widget> {
        core: widget_core!(),
        px_size: Vec2,
        frame: FrameStorage,
        #[widget]
        pub inner: W,
    }

    impl Self {
        /// Construct
        #[inline]
        #[must_use]
        pub fn new(inner: W, px_size: Vec2) -> Self {
            Container {
                core: Default::default(),
                px_size,
                frame: FrameStorage::default(),
                inner,
            }
        }
    }

    impl Layout for Self {
        fn rect(&self) -> Rect {
            self.frame.rect
        }

        fn size_rules(&mut self, cx: &SizeCx, axis: AxisInfo) -> SizeRules {
            let frame_rules = self.frame.size_rules(
                cx,
                axis,
                |cx, axis| self.inner.size_rules(cx, axis),
                FrameStyle::None,
            );

            let size = i32::conv_to(Ceil, self.px_size.extract(axis) * cx.scale_factor());
            frame_rules.max_with_scalar(size)
        }

        fn set_rect(&mut self, cx: &mut SizeCx, rect: Rect, hints: AlignHints) {
            let rect = self.frame.set_rect(rect);
            self.inner.set_rect(cx, rect, hints);
        }

        fn draw(&self, mut cx: DrawCx) {
            self.inner.draw(cx);
        }
    }

    impl Events for Self {
        type Data = W::Data;

        fn probe(&self, coord: Coord) -> Id {
            self.inner.try_probe(coord).unwrap_or_else(|| self.id())
        }
    }
}
