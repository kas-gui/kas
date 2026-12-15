// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Block widget

use kas::layout::Scaling;
use kas::prelude::*;
use kas::theme::MarginStyle;

#[impl_self]
mod Block {
    /// A basic block
    ///
    /// This widget is not interactive or painted; it is "just" a rectangle of
    /// space.
    ///
    /// This may be used as a building block by painting the background.
    /// ```
    /// # use kas::{Widget, theme::Color};
    /// # use kas_widgets::{column, Block, AdaptWidget};
    /// # fn widget() -> impl Widget<Data = ()> {
    ///     Block::square(100.0).with_rounded_background(10.0, Color::WHITE)
    /// # }
    /// ```
    #[autoimpl(Debug)]
    #[widget]
    pub struct Block {
        core: widget_core!(),
        scaling: Scaling,
    }

    impl Layout for Block {
        fn size_rules(&mut self, cx: &SizeCx, axis: AxisInfo) -> SizeRules {
            self.scaling.size_rules(cx, axis)
        }

        fn set_rect(&mut self, cx: &mut SizeCx, rect: Rect, hints: AlignHints) {
            let align = hints.complete_default();
            let rect = self.scaling.align(rect, align, cx.scale_factor());
            self.core.set_rect(rect);
        }

        fn draw(&self, _: DrawCx) {}
    }

    impl Tile for Self {
        fn role(&self, _: &mut dyn RoleCx) -> Role<'_> {
            Role::None
        }
    }
}

impl From<Scaling> for Block {
    #[inline]
    fn from(scaling: Scaling) -> Self {
        Block {
            core: Default::default(),
            scaling,
        }
    }
}

impl Block {
    /// Construct a rectangular block
    ///
    /// `(width, height)` is the minimum size in virtual pixels.
    #[inline]
    pub fn new(width: f32, height: f32) -> Self {
        Block::from(Scaling {
            size: (width, height).into(),
            ..Scaling::default()
        })
    }

    /// Construct a square block
    #[inline]
    pub fn square(size: f32) -> Self {
        Block::new(size, size)
    }

    /// Set a margin style
    ///
    /// By default, this is [`MarginStyle::Large`].
    #[inline]
    pub fn with_margin_style(mut self, style: MarginStyle) -> Self {
        self.scaling.margins = style;
        self
    }

    /// Set stretchiness
    ///
    /// By default, this is [`Stretch::None`].
    #[inline]
    pub fn with_stretch(mut self, stretch: Stretch, fix_aspect: bool) -> Self {
        self.scaling.stretch = stretch;
        self.scaling.fix_aspect = fix_aspect;
        self
    }
}
