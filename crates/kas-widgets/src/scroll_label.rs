// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Scrollable and selectable label

use super::{ScrollBar, ScrollBarMsg};
use fonts::{FamilySelector, FontSize, FontStyle, FontWeight, FontWidth};
use kas::cast::{Ceil, Floor, Nearest};
use kas::event::components::{ScrollComponent, TextInput, TextInputAction};
use kas::event::{CursorIcon, FocusSource, Scroll};
use kas::prelude::*;
use kas::text::format::{self, FormattableText};
use kas::text::{CursorRange, Text, fonts};
use kas::theme::TextClass;

#[impl_self]
mod ScrollTextCore {
    /// A text label supporting selection
    ///
    /// The [`ScrollText`] widget should be preferred in most cases; this widget
    /// is a component of `ScrollText` and has some special behaviour.
    ///
    /// By default, this uses [`TextClass::Standard`]; see [`Self::set_class`]
    /// and [`Self::with_class`].
    ///
    /// Line-wrapping is enabled; default alignment is derived from the script
    /// (usually top-left).
    ///
    /// ### Special behaviour
    ///
    /// This is a [`Viewport`] widget.
    #[widget]
    #[layout(self.text)]
    pub struct ScrollTextCore<A, T: FormattableText + 'static> {
        core: widget_core!(),
        text: Text<T>,
        text_fn: Option<Box<dyn Fn(&ConfigCx, &A) -> T + Send>>,
        selection: CursorRange<usize>,
        has_sel_focus: bool,
        input_handler: TextInput,
    }

    impl Layout for Self {
        fn size_rules(&mut self, cx: &SizeCx, axis: AxisInfo) -> SizeRules {
            let mut rules = kas::MacroDefinedLayout::size_rules(self, cx, axis);
            if axis.is_vertical()
                && let Some(width) = axis.other()
            {
                let height = self
                    .text
                    .measure_height(width.cast(), std::num::NonZero::new(3));
                rules.reduce_min_to(height.cast_to(Ceil));
            }
            rules
        }
    }

    impl Viewport for Self {
        #[inline]
        fn content_size(&self) -> Size {
            if let Ok((tl, br)) = self.text.bounding_box() {
                (br - tl).cast_to(Ceil)
            } else {
                Size::ZERO
            }
        }

        fn draw_with_offset(&self, mut draw: DrawCx, rect: Rect, offset: Offset) {
            let Ok(forme) = self.text.forme_if_ready() else {
                return;
            };

            let pos = self.rect().pos - offset;
            let range: std::ops::Range<u32> = self.selection.to_range().cast();

            let mut tokens = [(0, format::Colors::default()); 3];
            let tokens = if range.is_empty() {
                &[]
            } else {
                tokens[1].0 = range.start;
                tokens[1].1.foreground = format::Color::SELECTION;
                tokens[1].1.background = Some(format::Color::SELECTION);
                tokens[2].0 = range.end;
                let r0 = if range.start > 0 { 0 } else { 1 };
                &tokens[r0..]
            };
            draw.text(pos, rect, forme, tokens);

            draw.decorate_text(pos, rect, forme, self.text.decorations());
        }
    }

    impl Tile for Self {
        fn role(&self, _: &mut dyn RoleCx) -> Role<'_> {
            Role::TextLabel {
                text: self.text.as_str(),
                cursor: self.selection.cursor,
                anchor: self.selection.anchor,
            }
        }
    }

    impl<T: FormattableText + 'static> ScrollTextCore<(), T> {
        /// Construct a `ScrollTextCore` with the given initial `text`
        ///
        /// The text is set from input data on update.
        #[inline]
        pub fn new(text: T) -> Self {
            ScrollTextCore {
                core: Default::default(),
                text: Text::new(text, true),
                text_fn: None,
                selection: CursorRange::default(),
                has_sel_focus: false,
                input_handler: Default::default(),
            }
        }

        /// Set or replace the text derivation function
        ///
        /// The text is set from input data on update.
        #[inline]
        pub fn with_fn<A>(
            self,
            text_fn: impl Fn(&ConfigCx, &A) -> T + Send + 'static,
        ) -> ScrollTextCore<A, T> {
            ScrollTextCore {
                core: self.core,
                text: self.text,
                text_fn: Some(Box::new(text_fn)),
                selection: self.selection,
                has_sel_focus: self.has_sel_focus,
                input_handler: self.input_handler,
            }
        }
    }

    impl Self {
        /// Construct an `ScrollTextCore` with the given text derivation function
        ///
        /// The text is set from input data on update.
        #[inline]
        pub fn new_fn(text_fn: impl Fn(&ConfigCx, &A) -> T + Send + 'static) -> Self
        where
            T: Default,
        {
            ScrollTextCore::<(), T>::new(T::default()).with_fn(text_fn)
        }

        /// Get text contents
        #[inline]
        pub fn as_str(&self) -> &str {
            self.text.as_str()
        }

        /// Replace text contents
        ///
        /// Returns `true` when the content size may have changed.
        pub fn set_text(&mut self, text: T) -> bool {
            if !self.text.set_text(text) {
                return false;
            }

            self.text.prepare();
            self.selection.fix_for_text(self.text.as_str());
            true
        }

        /// Get the (horizontal) text direction
        ///
        /// This returns `true` if the text is inferred to have right-to-left;
        /// in other cases (including when the text is empty) it returns `false`.
        #[inline]
        pub fn text_is_rtl(&self) -> bool {
            self.text.text_is_rtl()
        }

        /// Get text class
        #[inline]
        pub fn class(&self) -> TextClass {
            self.text.class()
        }

        /// Set text class
        ///
        /// By default, all font properties are derived from this `class`.
        /// The default class is [`TextClass::Standard`].
        #[inline]
        pub fn set_class(&mut self, class: TextClass) {
            self.text.set_class(class);
        }

        /// Set text class (inline)
        ///
        /// By default, all font properties are derived from this `class`.
        /// The default class is [`TextClass::Standard`].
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

        fn set_primary(&self, cx: &mut EventCx) {
            if self.has_sel_focus && !self.selection.is_empty() && cx.has_primary() {
                let range = self.selection.to_range();
                let data = self.text.text().as_data_transfer(range);
                cx.set_primary(data);
            }
        }

        /// Update view_offset from `cursor`
        ///
        /// This method is mostly identical to its counterpart in `Editor`.
        fn set_view_offset_from_cursor(&mut self, cx: &mut EventCx, cursor: usize) {
            if let Some(marker) = self
                .text
                .text_glyph_pos(cursor)
                .ok()
                .and_then(|mut m| m.next_back())
            {
                let y0 = (marker.pos.1 - marker.ascent).cast_to(Floor);
                let pos = Coord(marker.pos.0.cast_to(Nearest), y0);
                let size = Size(0, i32::conv_to(Ceil, marker.pos.1 - marker.descent) - y0);
                cx.set_scroll(Scroll::Rect(Rect { pos, size }));
            }
        }
    }

    impl Events for Self {
        type Data = A;

        #[inline]
        fn mouse_over_icon(&self) -> Option<CursorIcon> {
            Some(CursorIcon::Text)
        }

        fn configure(&mut self, cx: &mut ConfigCx) {
            self.text.configure(&cx.size_cx());
        }

        fn update(&mut self, cx: &mut ConfigCx, data: &A) {
            if let Some(method) = self.text_fn.as_ref() {
                if self.set_text(method(cx, data)) {
                    cx.resize();
                }
            }
        }

        fn handle_event(&mut self, cx: &mut EventCx, _: &Self::Data, event: Event) -> IsUsed {
            let line_range = |index| self.text.find_line(index).ok().flatten().map(|r| r.1);
            let range = match event {
                Event::Command(cmd, _) => match cmd {
                    Command::Escape | Command::Deselect if !self.selection.is_empty() => {
                        self.selection.clear_selection();
                        cx.redraw();
                        return Used;
                    }
                    Command::SelectAll => {
                        self.selection.anchor = 0;
                        self.selection.cursor = self.text.str_len();
                        self.set_primary(cx);
                        cx.redraw();
                        return Used;
                    }
                    Command::Cut | Command::Copy => {
                        let range = self.selection.to_range();
                        let data = self.text.text().as_data_transfer(range);
                        cx.set_clipboard(data);
                        return Used;
                    }
                    _ => return Unused,
                },
                Event::SelFocus(source) => {
                    self.has_sel_focus = true;
                    if source == FocusSource::Pointer {
                        self.set_primary(cx);
                    }
                    return Used;
                }
                Event::LostSelFocus => {
                    self.has_sel_focus = false;
                    self.selection.clear_selection();
                    cx.redraw();
                    return Used;
                }
                event => match self.input_handler.handle(cx, self.id(), event) {
                    TextInputAction::Used => return Used,
                    TextInputAction::Unused => return Unused,
                    TextInputAction::PressStart {
                        coord,
                        clear,
                        repeats,
                    } => {
                        if !self.has_sel_focus {
                            cx.request_sel_focus(self.id(), FocusSource::Pointer);
                        }

                        let rel_pos = (coord - self.rect().pos).cast();
                        let cursor = self.text.forme_unchecked().text_index_nearest(rel_pos);
                        let anchor = if clear { cursor } else { self.selection.anchor };

                        let range = CursorRange::from(anchor..cursor);
                        if repeats > 1 {
                            TextInput::expand_range(
                                self.text.as_str(),
                                range,
                                (repeats >= 3).then_some(&line_range),
                            )
                        } else {
                            range
                        }
                    }
                    TextInputAction::PressMove { coord, repeats } => {
                        let rel_pos = (coord - self.rect().pos).cast();
                        let index = self.text.forme_unchecked().text_index_nearest(rel_pos);

                        TextInput::adjust_range(
                            self.text.as_str(),
                            self.selection,
                            index,
                            repeats,
                            Some(&line_range),
                        )
                    }
                    TextInputAction::PressEnd { .. } => {
                        self.set_primary(cx);
                        return Used;
                    }
                },
            };

            if range != self.selection {
                self.selection = range;
                self.set_view_offset_from_cursor(cx, range.cursor);
                cx.redraw();
            }
            Used
        }
    }
}

#[impl_self]
mod ScrollText {
    /// A text label supporting scrolling and selection
    ///
    /// This is a read-only text object supporting scrolling and text selection.
    /// Scrolling support and a vertical scroll-bar is enabled automatically as
    /// required.
    ///
    /// Text contents may be fixed (see [`Self::new`]), dynamic from input data
    /// ([`Self::new_fn`]) or assigned ([`Self::set_text`]).
    ///
    /// By default, this uses [`TextClass::Standard`]; see [`Self::set_class`]
    /// and [`Self::with_class`].
    /// Line-wrapping is enabled; default alignment is derived from the script
    /// (usually top-left).
    ///
    /// ### Messages
    ///
    /// [`kas::messages::SetScrollOffset`] may be used to set the scroll offset.
    #[widget]
    pub struct ScrollText<A, T: FormattableText + 'static> {
        core: widget_core!(),
        scroll: ScrollComponent,
        // NOTE: text is a Viewport which doesn't use update methods, therefore we don't call them.
        #[widget]
        text: ScrollTextCore<A, T>,
        #[widget = &()]
        vert_bar: ScrollBar<kas::dir::Down>,
    }

    impl Layout for Self {
        fn size_rules(&mut self, cx: &SizeCx, axis: AxisInfo) -> SizeRules {
            let mut rules = self.text.size_rules(cx, axis);
            let _ = self.vert_bar.size_rules(cx, axis);
            if axis.is_vertical() {
                let dpem = cx.font_size(self.text.text.class()).dpem();
                rules.reduce_min_to((dpem * 4.0).cast_to(Ceil));
            }
            rules.with_stretch(Stretch::Low)
        }

        fn set_rect(&mut self, cx: &mut SizeCx, rect: Rect, hints: AlignHints) {
            self.core.set_rect(rect);
            self.text.set_rect(cx, rect, hints);

            // Set bar position, dependent on text direction. TODO: move on text-dir-change.
            let bar_width = cx.scroll_bar_width();
            let x0 = if !self.text.text_is_rtl() {
                rect.pos.0 + rect.size.0 - bar_width
            } else {
                rect.pos.0
            };
            let bar_rect = Rect::new(Coord(x0, rect.pos.1), Size(bar_width, rect.size.1));
            self.vert_bar.set_rect(cx, bar_rect, AlignHints::NONE);

            self.update_content_size(cx);
        }

        fn draw(&self, mut draw: DrawCx) {
            self.text
                .draw_with_offset(draw.re(), self.rect(), self.scroll.offset());

            // We use a new pass to draw the scroll bar over inner content, but
            // only when required to minimize cost:
            if self.vert_bar.currently_visible(draw.ev_state()) {
                draw.with_pass(|draw| self.vert_bar.draw(draw));
            }
        }
    }

    impl Tile for Self {
        fn role(&self, _: &mut dyn RoleCx) -> Role<'_> {
            Role::ScrollRegion {
                offset: self.scroll.offset(),
                max_offset: self.scroll.max_offset(),
            }
        }

        fn translation(&self, index: usize) -> Offset {
            if index == widget_index!(self.text) {
                self.scroll.offset()
            } else {
                Offset::ZERO
            }
        }
    }

    impl<T: FormattableText + 'static> ScrollText<(), T> {
        /// Construct an `ScrollText` with the given initial `text`
        ///
        /// The text is set from input data on update.
        #[inline]
        pub fn new(text: T) -> Self {
            ScrollText {
                core: Default::default(),
                scroll: Default::default(),
                text: ScrollTextCore::new(text),
                vert_bar: ScrollBar::new().with_invisible(true),
            }
        }

        /// Set or replace the text derivation function
        ///
        /// The text is set from input data on update.
        #[inline]
        pub fn with_fn<A>(
            self,
            text_fn: impl Fn(&ConfigCx, &A) -> T + Send + 'static,
        ) -> ScrollText<A, T> {
            ScrollText {
                core: self.core,
                scroll: self.scroll,
                text: self.text.with_fn(text_fn),
                vert_bar: self.vert_bar,
            }
        }
    }

    impl Self {
        /// Construct an `ScrollText` with the given text derivation function
        ///
        /// The text is set from input data on update.
        #[inline]
        pub fn new_fn(text_fn: impl Fn(&ConfigCx, &A) -> T + Send + 'static) -> Self
        where
            T: Default,
        {
            ScrollText::<(), T>::new(T::default()).with_fn(text_fn)
        }

        /// Get text contents
        pub fn as_str(&self) -> &str {
            self.text.as_str()
        }

        /// Replace text contents
        pub fn set_text(&mut self, cx: &mut dyn CanRedraw, text: T) {
            if self.text.set_text(text) {
                self.update_content_size(cx);
                cx.redraw();
            }
        }

        /// Get text class
        #[inline]
        pub fn class(&self) -> TextClass {
            self.text.class()
        }

        /// Set text class
        #[inline]
        pub fn set_class(&mut self, class: TextClass) {
            self.text.set_class(class);
        }

        /// Set text class (inline)
        ///
        /// Default: [`TextClass::Standard`]
        #[inline]
        pub fn with_class(mut self, class: TextClass) -> Self {
            self.text.set_class(class);
            self
        }

        fn update_content_size(&mut self, cx: &mut dyn CanRedraw) {
            if !self.core.status.is_sized() {
                return;
            }
            let size = self.rect().size;
            let _ = self.scroll.set_sizes(size, self.text.content_size());
            self.vert_bar
                .set_limits(cx, self.scroll.max_offset().1, size.1);
            self.vert_bar.set_value(cx, self.scroll.offset().1);
        }
    }

    impl Events for Self {
        type Data = A;

        fn probe(&self, coord: Coord) -> Id {
            self.vert_bar
                .try_probe(coord)
                .unwrap_or_else(|| self.text.id())
        }

        #[inline]
        fn mouse_over_icon(&self) -> Option<CursorIcon> {
            Some(CursorIcon::Text)
        }

        fn handle_event(&mut self, cx: &mut EventCx, _: &Self::Data, event: Event) -> IsUsed {
            let is_used = self
                .scroll
                .scroll_by_event(cx, event, self.id(), self.rect());
            self.vert_bar.set_value(cx, self.scroll.offset().1);
            is_used
        }

        fn handle_messages(&mut self, cx: &mut EventCx, _: &Self::Data) {
            let action = if cx.last_child() == Some(widget_index![self.vert_bar])
                && let Some(ScrollBarMsg(y)) = cx.try_pop()
            {
                let offset = Offset(self.scroll.offset().0, y);
                self.scroll.set_offset(offset)
            } else if let Some(kas::messages::SetScrollOffset(offset)) = cx.try_pop() {
                self.scroll.set_offset(offset)
            } else {
                return;
            };

            if let Some(moved) = action {
                cx.action(moved);
                self.vert_bar.set_value(cx, self.scroll.offset().1);
            }
        }

        fn handle_resize(&mut self, cx: &mut ConfigCx) -> bool {
            let size = self.text.rect().size;
            let axis = AxisInfo::new(false, Some(size.1));
            let mut resize = self.text.size_rules(&cx.size_cx(), axis).min_size() > size.0;
            let axis = AxisInfo::new(true, Some(size.0));
            resize |= self.text.size_rules(&cx.size_cx(), axis).min_size() > size.1;
            self.text
                .set_rect(&mut cx.size_cx(), self.text.rect(), Default::default());
            self.update_content_size(cx);
            !resize
        }

        fn handle_scroll(&mut self, cx: &mut EventCx, _: &Self::Data, scroll: Scroll) {
            self.scroll.scroll(cx, self.id(), self.rect(), scroll);
            self.vert_bar.set_value(cx, self.scroll.offset().1);
        }
    }
}

/// A text label supporting scrolling and selection
///
/// This is a variant of [`ScrollText`] for usage with fixed text contents only.
pub type ScrollLabel<T> = ScrollText<(), T>;
