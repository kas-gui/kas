// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Label widgets

use super::adapt::MapAny;
use crate::event::{CanRedraw, ConfigCx};
use crate::geom::Rect;
use crate::layout::AlignHints;
use crate::text::{Decorated, Decoration, DecorationType, FormattableText, LineStyle, Text, fonts};
use crate::theme::{Color, SizeCx, TextClass, TextColors};
use crate::{Events, Layout, Role, RoleCx, Tile};
use fonts::{FamilySelector, FontSize, FontStyle, FontWeight, FontWidth};
use kas_macros::impl_self;
use std::fmt::Debug;

#[impl_self]
mod Label {
    /// A text label
    ///
    /// `Label` text is set at construction time. It may also be set by
    /// [`Self::set_text`].
    ///
    /// By default, this uses [`TextClass::Label`]; see [`Self::set_class`] and
    /// [`Self::with_class`].
    ///
    /// Vertical alignment defaults to centred, horizontal
    /// alignment depends on the script direction if not specified.
    /// Line-wrapping is enabled by default.
    ///
    /// This type is generic over the text type.
    #[derive(Debug)]
    #[widget]
    #[layout(self.text)]
    pub struct Label<T: FormattableText + 'static = String> {
        core: widget_core!(),
        text: Text<T>,
    }

    impl Self {
        /// Construct from `text`
        #[inline]
        pub fn new(text: T) -> Self {
            Label {
                core: Default::default(),
                text: Text::new(text, true).with_class(TextClass::Label),
            }
        }

        /// Construct from `text`, mapping to support any data type
        #[inline]
        pub fn new_any<A>(text: T) -> MapAny<A, Self> {
            MapAny::new(Label::new(text))
        }

        /// Get text class
        #[inline]
        pub fn class(&self) -> TextClass {
            self.text.class()
        }

        /// Set text class
        ///
        /// By default, all font properties are derived from this `class`.
        /// The default class is [`TextClass::Label`].
        #[inline]
        pub fn set_class(&mut self, class: TextClass) {
            self.text.set_class(class);
        }

        /// Set text class (inline)
        ///
        /// By default, all font properties are derived from this `class`.
        /// The default class is [`TextClass::Label`].
        #[inline]
        pub fn with_class(mut self, class: TextClass) -> Self {
            self.text.set_class(class);
            self
        }

        /// Set the font size
        #[inline]
        pub fn set_font_size(&mut self, size: FontSize) {
            self.text.set_font_size(size);
        }

        /// Set the font size (inline)
        #[inline]
        pub fn with_font_size(mut self, size: FontSize) -> Self {
            self.text.set_font_size(size);
            self
        }

        /// Set the font family
        ///
        /// Generic font families may be specified directly, e.g.
        /// [`FamilySelector::MONOSPACE`]. Selectors for other font families may
        /// be constructed using the [`Resolver`](kas::text::fonts::Resolver),
        /// but it may be preferable to instead
        /// [add a custom `TextClass`](kas::config::FontConfig::add_class).
        #[inline]
        pub fn set_font_family(&mut self, family: FamilySelector) {
            self.text.set_font_family(family);
        }

        /// Set the font family (inline)
        ///
        /// Generic font families may be specified directly, e.g.
        /// [`FamilySelector::MONOSPACE`]. Selectors for other font families may
        /// be constructed using the [`Resolver`](kas::text::fonts::Resolver),
        /// but it may be preferable to instead
        /// [add a custom `TextClass`](kas::config::FontConfig::add_class).
        #[inline]
        pub fn with_font_family(mut self, family: FamilySelector) -> Self {
            self.text.set_font_family(family);
            self
        }

        /// Set the font weight
        #[inline]
        pub fn set_font_weight(&mut self, weight: FontWeight) {
            self.text.set_font_weight(weight);
        }

        /// Set the font weight (inline)
        #[inline]
        pub fn with_font_weight(mut self, weight: FontWeight) -> Self {
            self.text.set_font_weight(weight);
            self
        }

        /// Set the font width
        #[inline]
        pub fn set_font_width(&mut self, width: FontWidth) {
            self.text.set_font_width(width);
        }

        /// Set the font width (inline)
        #[inline]
        pub fn with_font_width(mut self, width: FontWidth) -> Self {
            self.text.set_font_width(width);
            self
        }

        /// Set the font style
        #[inline]
        pub fn set_font_style(&mut self, style: FontStyle) {
            self.text.set_font_style(style);
        }

        /// Set the font style (inline)
        #[inline]
        pub fn with_font_style(mut self, style: FontStyle) -> Self {
            self.text.set_font_style(style);
            self
        }

        /// Get whether line-wrapping is enabled
        #[inline]
        pub fn wrap(&self) -> bool {
            self.text.wrap()
        }

        /// Enable/disable line wrapping
        ///
        /// By default this is enabled.
        #[inline]
        pub fn set_wrap(&mut self, wrap: bool) {
            self.text.set_wrap(wrap);
        }

        /// Enable/disable line wrapping (inline)
        #[inline]
        pub fn with_wrap(mut self, wrap: bool) -> Self {
            self.text.set_wrap(wrap);
            self
        }

        /// Get read access to the text object
        #[inline]
        pub fn text(&self) -> &Text<T> {
            &self.text
        }

        /// Set text in an existing `Label`
        pub fn set_text(&mut self, cx: &mut ConfigCx, text: T) {
            if self.text.set_text(text) {
                self.text.reprepare_action(cx);
            }
        }

        /// Get text contents
        pub fn as_str(&self) -> &str {
            self.text.as_str()
        }
    }

    impl<'a> Label<&'a str> {
        /// Use the specified text colors
        ///
        /// This is a convenience method. Construct a [`Decorated`] text
        /// directly for more control.
        pub fn with_colors(self, colors: TextColors) -> Label<Decorated<&'a str>> {
            Label {
                core: self.core,
                text: self.text.with_colors(colors),
            }
        }

        /// Use the specified text foreground color
        ///
        /// This is a convenience method. Construct a [`Decorated`] text
        /// directly for more control.
        pub fn with_color(self, color: Color) -> Label<Decorated<&'a str>> {
            Label {
                core: self.core,
                text: self.text.with_color(color),
            }
        }
    }

    impl Label<String> {
        /// Use the specified text colors
        ///
        /// This is a convenience method. Construct a [`Decorated`] text
        /// directly for more control.
        pub fn with_colors(self, colors: TextColors) -> Label<Decorated<String>> {
            Label {
                core: self.core,
                text: self.text.with_colors(colors),
            }
        }

        /// Use the specified text foreground color
        ///
        /// This is a convenience method. Construct a [`Decorated`] text
        /// directly for more control.
        pub fn with_color(self, color: Color) -> Label<Decorated<String>> {
            Label {
                core: self.core,
                text: self.text.with_color(color),
            }
        }
    }

    impl Layout for Self {
        fn set_rect(&mut self, cx: &mut SizeCx, rect: Rect, hints: AlignHints) {
            self.text
                .set_rect(cx, rect, hints.combine(AlignHints::VERT_CENTER));
        }
    }

    impl Tile for Self {
        fn role(&self, _: &mut dyn RoleCx) -> Role<'_> {
            Role::Label(self.text.as_str())
        }
    }

    impl Events for Self {
        type Data = ();

        fn configure(&mut self, cx: &mut ConfigCx) {
            self.text.configure(&cx.size_cx());
        }
    }
}

impl<T: AsRef<str> + PartialEq> Label<Decorated<T>> {
    /// Set text colors
    pub fn set_colors(&mut self, mut cx: impl CanRedraw, colors: TextColors) {
        self.text.text_mut().set_colors(colors);
        cx.redraw();
    }

    /// Set the text foreground color
    pub fn set_color(&mut self, mut cx: impl CanRedraw, color: Color) {
        self.text.text_mut().set_color(color);
        cx.redraw();
    }

    /// Set the text background color
    pub fn set_background_color(&mut self, mut cx: impl CanRedraw, color: Color) {
        self.text.text_mut().set_background_color(color);
        cx.redraw();
    }

    /// Set the decoration
    pub fn set_decoration(&mut self, mut cx: impl CanRedraw, decoration: Decoration) {
        self.text.text_mut().set_decoration(decoration);
        cx.redraw();
    }

    /// Set the decoration type
    pub fn set_decoration_type(&mut self, mut cx: impl CanRedraw, dec: DecorationType) {
        self.text.text_mut().set_decoration_type(dec);
        cx.redraw();
    }

    /// Set the decoration line style
    pub fn set_decoration_style(&mut self, mut cx: impl CanRedraw, style: LineStyle) {
        self.text.text_mut().set_decoration_style(style);
        cx.redraw();
    }

    /// Set the decoration color
    pub fn set_decoration_color(&mut self, mut cx: impl CanRedraw, color: Color) {
        self.text.text_mut().set_decoration_color(color);
        cx.redraw();
    }

    /// Set text colors (inline)
    pub fn with_colors(mut self, colors: TextColors) -> Self {
        self.text.text_mut().set_colors(colors);
        self
    }

    /// Set the text foreground color (inline)
    pub fn with_color(mut self, color: Color) -> Self {
        self.text.text_mut().set_color(color);
        self
    }

    /// Set the text background color (inline)
    pub fn with_background_color(mut self, color: Color) -> Self {
        self.text.text_mut().set_background_color(color);
        self
    }

    /// Set decoration: underline (inline)
    pub fn with_underline(mut self) -> Self {
        self.text
            .text_mut()
            .set_decoration_type(DecorationType::Underline);
        self
    }

    /// Set decoration: strike-through (inline)
    pub fn with_strikethrough(mut self) -> Self {
        self.text
            .text_mut()
            .set_decoration_type(DecorationType::Strikethrough);
        self
    }
}

/* TODO(specialization): can we support this? min_specialization is not enough.
impl<U, T: From<U> + FormattableText + 'static> From<U> for Label<T> {
    default fn from(text: U) -> Self {
        let text = T::from(text);
        Label::new(text)
    }
}*/

impl<T: FormattableText + 'static> From<T> for Label<T> {
    fn from(text: T) -> Self {
        Label::new(text)
    }
}

impl<'a> From<&'a str> for Label<String> {
    fn from(text: &'a str) -> Self {
        Label::new(text.to_string())
    }
}

impl Label<String> {
    /// Set text in an existing `Label` from a [`ConfigCx`]
    pub(crate) fn set_str_from_cx(
        &mut self,
        cx: &mut ConfigCx,
        f: impl for<'a> Fn(&'a ConfigCx) -> &'a str,
    ) {
        let s = f(cx);
        if self.text.as_str() != s && self.text.set_text(s.to_string()) {
            self.text.reprepare_action(cx);
        }
    }
}
