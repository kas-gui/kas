// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! FontIcon widget

use kas::prelude::*;
use std::fmt::Debug;

#[impl_self]
mod FontIcon {
    /// A "font icon" or static text label
    ///
    /// This is intended primarily for drawing a single font glyph as an icon.
    /// Longer texts are supported but without run-breaking:
    ///
    /// -   There is no support line-wrapping or explicit line breaks
    /// -   There is no support for bi-directional text
    /// -   There is no support for font fallbacks: the first `char` is used for
    ///     font lookup and all remaining glyphs must be present in this font
    #[derive(Debug)]
    #[widget]
    pub struct FontIcon {
        core: widget_core!(),
        glyphs: &'static str,
        class: TextClass,
        label: String,
    }
    impl Self {
        /// Construct a new font icon
        pub fn new(glyphs: &'static str) -> Self {
            FontIcon {
                core: Default::default(),
                glyphs,
                class: TextClass::FontIcon,
                label: String::new(),
            }
        }

        /// Set the text class
        ///
        /// This defaults to [`TextClass::FONT_ICON`].
        pub fn with_class(mut self, class: TextClass) -> Self {
            self.class = class;
            self
        }

        /// Add a label (displayed as a tooltip and via accessibility tools)
        pub fn with_label(mut self, label: impl ToString) -> Self {
            self.label = label.to_string();
            self
        }
    }
    impl Layout for Self {
        fn size_rules(&mut self, cx: &SizeCx, axis: AxisInfo) -> SizeRules {
            cx.glyphs(self.class, self.glyphs, axis)
        }

        fn draw(&self, mut draw: DrawCx) {
            draw.glyphs(self.rect(), self.class, self.glyphs, Default::default());
        }
    }

    impl Tile for Self {
        fn tooltip(&self) -> Option<&str> {
            (!self.label.is_empty()).then_some(&self.label)
        }

        fn role(&self, cx: &mut dyn RoleCx) -> Role<'_> {
            if !self.label.is_empty() {
                cx.set_label(&self.label);
            }
            Role::Indicator
        }
    }
}
