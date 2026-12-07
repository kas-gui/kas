// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Size reservation

#[allow(unused)] use crate::adapt::AdaptWidget;
use kas::prelude::*;
use kas::theme::MarginStyle;

#[impl_self]
mod WithMarginStyle {
    /// Specify margins via a style
    ///
    /// This replaces a widget's margins.
    ///
    /// Usually, this type will be constructed using
    /// [`AdaptWidget::with_margin_style`].
    #[autoimpl(Deref, DerefMut using self.inner)]
    #[autoimpl(Viewport using self.inner where W: trait)]
    #[derive_widget]
    pub struct WithMarginStyle<W: Widget> {
        #[widget]
        pub inner: W,
        style: MarginStyle,
    }

    impl Self {
        /// Construct
        #[inline]
        pub fn new(inner: W, style: MarginStyle) -> Self {
            WithMarginStyle { inner, style }
        }
    }

    impl Layout for Self {
        fn size_rules(&mut self, cx: &SizeCx, axis: AxisInfo) -> SizeRules {
            let child_rules = self.inner.size_rules(cx, axis);
            let margins = cx.margins(self.style).extract(axis);
            child_rules.with_margins(margins)
        }
    }
}
