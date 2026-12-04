// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Label with access key

#[allow(unused)] use super::Label;
use fonts::{FamilySelector, FontSize, FontStyle, FontWeight, FontWidth};
use kas::prelude::*;
use kas::text::{Text, fonts};
use kas::theme::TextClass;

#[impl_self]
mod AccessLabel {
    /// A label supporting an access key
    ///
    /// An `AccessLabel` is a variant of [`Label`] supporting an access key,
    /// for example "&Edit" binds an action to <kbd>Alt+E</kbd> since by default
    /// <kbd>Alt</kbd> must be held to use access keys.
    /// The access key is parsed from the input `text` (see [`AccessString`])
    /// and underlined when <kbd>Alt</kbd> is held.
    ///
    /// Vertical alignment defaults to centred, horizontal
    /// alignment depends on the script direction if not specified.
    /// Line-wrapping is enabled by default.
    ///
    /// ### Action bindings
    ///
    /// This widget attempts to bind itself to its access key unless
    /// [a different target is set](Self::set_target). If the binding succeeds
    /// and the access key is used, the target will receive navigation focus
    /// (if supported; otherwise the first supporting ancestor is focussed) and
    /// `Event::Command(Command::Activate)` (likewise, an ancestor may handle
    /// the event). This `AccessLabel` does not support focus and will not
    /// handle the [`Command::Activate`] event.
    #[derive(Debug)]
    #[widget]
    #[layout(self.text)]
    pub struct AccessLabel {
        core: widget_core!(),
        target: Id,
        text: Text<AccessString>,
    }

    impl Self {
        /// Construct from `text`
        #[inline]
        pub fn new(text: impl Into<AccessString>) -> Self {
            AccessLabel {
                core: Default::default(),
                target: Default::default(),
                text: Text::new(text.into(), true).with_class(TextClass::Label),
            }
        }

        /// Set the access key target
        ///
        /// This method should normally be called from [`Events::post_configure`].
        #[inline]
        pub fn set_target(&mut self, target: Id) {
            self.target = target;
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

        /// Get text contents
        pub fn as_str(&self) -> &str {
            self.text.as_str()
        }

        /// Get read access to the text object
        #[inline]
        pub fn text(&self) -> &Text<AccessString> {
            &self.text
        }

        /// Set text in an existing `Label`
        pub fn set_text(&mut self, cx: &mut ConfigCx, text: AccessString) {
            self.text.set_text(text);
            self.text.reprepare_action(cx);
        }
    }

    impl Layout for Self {
        fn set_rect(&mut self, cx: &mut SizeCx, rect: Rect, hints: AlignHints) {
            self.text
                .set_rect(cx, rect, hints.combine(AlignHints::VERT_CENTER));
        }

        fn draw(&self, mut draw: DrawCx) {
            self.text.draw(draw.re());
            if let Some((key, decoration)) = self.text.text().key()
                && draw.access_key(&self.target, key)
            {
                // Stop on first successful binding and draw
                if let Ok(forme) = self.text.forme_if_ready() {
                    let rect = self.text.rect();
                    draw.decorate_text(rect.pos, rect, forme, decoration);
                }
            }
        }
    }

    impl Tile for Self {
        fn role(&self, _: &mut dyn RoleCx) -> Role<'_> {
            if let Some((key, _)) = self.text.text().key() {
                Role::AccessLabel(self.text.as_str(), key.clone())
            } else {
                Role::Label(self.text.as_str())
            }
        }
    }

    impl Events for Self {
        type Data = ();

        fn configure(&mut self, cx: &mut ConfigCx) {
            self.target = self.id();
            self.text.configure(&cx.size_cx());
        }
    }
}
