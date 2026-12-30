// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Simple theme

use std::cell::RefCell;
use std::f32;
use std::time::Instant;

use crate::Id;
use crate::cast::traits::*;
use crate::config::Config;
use crate::dir::{Direction, Directional};
use crate::draw::{color::Rgba, *};
use crate::event::EventState;
use crate::text::{self, Forme};
use crate::theme::dimensions as dim;
use crate::theme::palette::{self, InputState, Linear as Palette};
use crate::theme::{self, FrameStyle, MarkStyle, SelectionStyle, TextClass, Theme, ThemeDraw};
use crate::{ConfigAction, geom::*};

/// A simple theme
///
/// This theme is functional, but not pretty. It is intended as a template for
/// other themes and to have the least possible requirements of the backend.
#[derive(Clone, Debug)]
pub struct SimpleTheme {
    pub palette: Palette,
    pub dims: dim::Unscaled,
}

impl Default for SimpleTheme {
    fn default() -> Self {
        Self::new(dim::Unscaled::default())
    }
}

impl SimpleTheme {
    /// Construct using the given ([`Unscaled`](dim::Unscaled)) dimensions
    ///
    /// Unless you require precise control over dimensions, it is recommended to
    /// use `SimpleTheme::default()` instead (which uses default-constructed
    /// [`Unscaled`](dim::Unscaled) dimensions).
    #[inline]
    pub fn new(dims: dim::Unscaled) -> Self {
        SimpleTheme {
            palette: palette::Srgb::LIGHT.into(), // value is unimportant
            dims,
        }
    }
}

pub struct DrawHandle<'a, DS: DrawSharedImpl> {
    pub(crate) draw: DrawIface<'a, DS>,
    pub(crate) ev: &'a mut EventState,
    pub(crate) w: &'a mut dim::Window,
    pub(crate) palette: &'a Palette,
}

impl<DS: DrawSharedImpl> Theme<DS> for SimpleTheme {
    type Draw<'a> = DrawHandle<'a, DS>;

    fn configure(&mut self, config: &RefCell<Config>, change: ConfigAction) {
        if change.contains(ConfigAction::PALETTE) {
            self.palette = config.borrow().theme.get_active_palette().into();
        }
    }

    fn dimensions(&self) -> &dim::Unscaled {
        &self.dims
    }

    fn draw<'a>(
        &'a self,
        draw: DrawIface<'a, DS>,
        ev: &'a mut EventState,
        w: &'a mut dim::Window,
    ) -> Self::Draw<'a> {
        w.anim.update();

        DrawHandle {
            draw,
            ev,
            w,
            palette: &self.palette,
        }
    }

    fn draw_upcast<'a>(
        draw: DrawIface<'a, DS>,
        ev: &'a mut EventState,
        w: &'a mut dim::Window,
        palette: &'a Palette,
    ) -> Self::Draw<'a> {
        DrawHandle {
            draw,
            ev,
            w,
            palette,
        }
    }

    fn clear_color(&self) -> Rgba {
        self.palette.background
    }
}

impl<'a, DS: DrawSharedImpl> DrawHandle<'a, DS> {
    pub fn input_field(&mut self, id: &Id, outer: Quad, bg: theme::Color) {
        let state = InputState::new_except_depress(self.ev, id);
        let col_bg = bg.as_field(self.palette, state);
        if col_bg != self.palette.background {
            let inner = outer.shrink(self.w.dims.button_frame as f32);
            self.draw.rect(inner, col_bg);
        }

        let inner = outer.shrink(self.w.dims.button_frame as f32);
        self.draw.frame(outer, inner, self.palette.frame);

        if !state.disabled() && !self.palette.is_dark && (state.nav_focus() || state.under_mouse())
        {
            let mut line = outer;
            line.a.1 = line.b.1 - self.w.dims.button_frame as f32;
            let col = if state.nav_focus() {
                self.palette.nav_focus
            } else {
                self.palette.text
            };
            self.draw.rect(line, col);
        }
    }

    fn draw_mark(&mut self, rect: Rect, style: MarkStyle, col: Rgba) {
        match style {
            MarkStyle::Chevron(dir) => {
                let size = match dir.is_horizontal() {
                    true => Size(self.w.dims.mark / 2, self.w.dims.mark),
                    false => Size(self.w.dims.mark, self.w.dims.mark / 2),
                };
                let offset = Offset::conv((rect.size - size) / 2);
                let q = Quad::conv(Rect::new(rect.pos + offset, size));

                let (p1, p2, p3);
                if dir.is_horizontal() {
                    let (mut x1, mut x2) = (q.a.0, q.b.0);
                    if dir.is_reversed() {
                        std::mem::swap(&mut x1, &mut x2);
                    }
                    p1 = Vec2(x1, q.a.1);
                    p2 = Vec2(x2, 0.5 * (q.a.1 + q.b.1));
                    p3 = Vec2(x1, q.b.1);
                } else {
                    let (mut y1, mut y2) = (q.a.1, q.b.1);
                    if dir.is_reversed() {
                        std::mem::swap(&mut y1, &mut y2);
                    }
                    p1 = Vec2(q.a.0, y1);
                    p2 = Vec2(0.5 * (q.a.0 + q.b.0), y2);
                    p3 = Vec2(q.b.0, y1);
                };

                let f = self.w.dims.diagonal_mark_line;
                self.draw.line(p1, p2, f, col);
                self.draw.line(p2, p3, f, col);
            }
            MarkStyle::X => {
                let size = Size::splat(self.w.dims.mark);
                let offset = Offset::conv((rect.size - size) / 2);
                let q = Quad::conv(Rect::new(rect.pos + offset, size));

                let f = self.w.dims.diagonal_mark_line;
                self.draw.line(q.a, q.b, f, col);
                let c = Vec2(q.a.0, q.b.1);
                let d = Vec2(q.b.0, q.a.1);
                self.draw.line(c, d, f, col);
            }
            MarkStyle::Plus => {
                let size = Size::splat(self.w.dims.mark);
                let offset = Offset::conv((rect.size - size) / 2);
                let q = Quad::conv(Rect::new(rect.pos + offset, size));

                let f = self.w.dims.mark_line;
                let mid = q.center();
                let north = Vec2(mid.0, q.a.1);
                let south = Vec2(mid.0, q.b.1);
                let west = Vec2(q.a.0, mid.1);
                let east = Vec2(q.b.0, mid.1);
                self.draw.line(north, south, f, col);
                self.draw.line(west, east, f, col);
            }
            MarkStyle::Minus => {
                let size = Size::splat(self.w.dims.mark);
                let offset = Offset::conv((rect.size - size) / 2);
                let q = Quad::conv(Rect::new(rect.pos + offset, size));

                let f = self.w.dims.mark_line;
                let mid = q.center();
                let west = Vec2(q.a.0, mid.1);
                let east = Vec2(q.b.0, mid.1);
                self.draw.line(west, east, f, col);
            }
        }
    }
}

impl<'a, DS: DrawSharedImpl> ThemeDraw for DrawHandle<'a, DS> {
    fn components(&mut self) -> (&dim::Window, &mut dyn Draw, &mut EventState) {
        (self.w, &mut self.draw, self.ev)
    }

    fn palette(&self) -> &Palette {
        self.palette
    }

    fn draw_rounded(&mut self) -> Option<&mut dyn DrawRounded> {
        // FIXME: this should return Some(&mut self.draw) where DS::Draw: DrawRoundedImpl
        None
    }

    fn new_pass<'b>(
        &mut self,
        inner_rect: Rect,
        offset: Offset,
        class: PassType,
        f: Box<dyn FnOnce(&mut dyn ThemeDraw) + 'b>,
    ) {
        let draw = self.draw.new_pass(inner_rect, offset, class);
        let mut handle = DrawHandle {
            draw,
            ev: self.ev,
            w: self.w,
            palette: self.palette,
        };
        f(&mut handle);
    }

    fn get_clip_rect(&mut self) -> Rect {
        self.draw.get_clip_rect()
    }

    fn event_state_overlay(&mut self) {
        if let Some((coord, used)) = self.ev.mouse_pin() {
            let center = coord.round().cast_approx();
            let c = self.palette.accent;
            if !used {
                let outer = Quad::from_center(center, self.w.dims.scale * 3.6);
                self.draw.rect(outer, c);
            } else {
                let outer = Quad::from_center(center, self.w.dims.scale * 6.0);
                let inner = outer.shrink(self.w.dims.scale * 1.2);
                self.draw.frame(outer, inner, c);
            }
        }
    }

    fn frame(&mut self, id: &Id, rect: Rect, style: FrameStyle, bg: theme::Color) -> theme::Color {
        let outer = Quad::conv(rect);
        match style {
            FrameStyle::None => {
                let col = bg.as_background(self.palette);
                self.draw.rect(outer, col);
            }
            FrameStyle::Frame | FrameStyle::Window => {
                let inner = outer.shrink(self.w.dims.frame as f32);
                self.draw.frame(outer, inner, self.palette.frame);
            }
            FrameStyle::Popup => {
                // We cheat here by using zero-sized popup-frame, but assuming that contents are
                // all a MenuEntry, and drawing into this space. This might look wrong if other
                // widgets are used in the popup.
                let size = self.w.dims.menu_frame as f32;
                let inner = outer.shrink(size);
                self.draw.frame(outer, inner, self.palette.frame);
                self.draw.rect(inner, self.palette.background);
            }
            FrameStyle::MenuEntry => {
                let state = InputState::new_all(self.ev, id);
                if let Some(col) = self.palette.menu_entry(state) {
                    self.draw.rect(outer, col);
                }
            }
            FrameStyle::NavFocus => {
                let state = InputState::new_all(self.ev, id);
                if let Some(col) = self.palette.nav_region(state) {
                    let inner = outer.shrink(self.w.dims.m_inner as f32);
                    self.draw.frame(outer, inner, col);
                }
            }
            FrameStyle::Button | FrameStyle::InvisibleButton => {
                let state = InputState::new_all(self.ev, id);
                if style == FrameStyle::InvisibleButton && !state.under_mouse() {
                    return bg;
                }

                let outer = Quad::conv(rect);
                let inner = outer.shrink(self.w.dims.button_frame as f32);

                let col_bg = bg.as_button(self.palette, state);
                self.draw.rect(inner, col_bg);

                let col_frame = self.palette.nav_region(state).unwrap_or(self.palette.frame);
                self.draw.frame(outer, inner, col_frame);
            }
            FrameStyle::Tab(dir) | FrameStyle::ActiveTab(dir) => {
                let state = InputState::new_all(self.ev, id);

                let outer = Quad::conv(rect);
                let mut inner = outer.shrink(self.w.dims.button_frame as f32);
                match dir {
                    Direction::Right => inner.a.0 = outer.a.0,
                    Direction::Down => inner.a.1 = outer.a.1,
                    Direction::Left => inner.b.0 = outer.b.0,
                    Direction::Up => inner.b.1 = outer.b.1,
                }

                let (bg, col_bg) = if matches!(style, FrameStyle::ActiveTab(_)) {
                    (theme::Color::ACCENT_SOFT, self.palette.accent_soft)
                } else {
                    (bg, bg.as_background(self.palette))
                };
                let col_bg = self.palette.adjust_for_state(col_bg, state);
                self.draw.rect(inner, col_bg);

                let col_frame = self.palette.nav_region(state).unwrap_or(self.palette.frame);
                self.draw.frame(outer, inner, col_frame);

                return bg;
            }
            FrameStyle::Input => self.input_field(id, outer, bg),
        }
        bg
    }

    fn separator(&mut self, rect: Rect) {
        let outer = Quad::conv(rect);
        self.draw.rect(outer, self.palette.frame);
    }

    fn selection(&mut self, rect: Rect, style: SelectionStyle) {
        let inner = Quad::conv(rect);
        match style {
            SelectionStyle::Highlight => {
                self.draw.rect(inner, self.palette.text_selection);
            }
            SelectionStyle::Frame => {
                let outer = inner.grow(self.w.dims.m_inner.into());
                // TODO: this should use its own colour and a stippled pattern
                let col = self.palette.accent;
                self.draw.frame(outer, inner, col);
            }
            SelectionStyle::Both => {
                let outer = inner.grow(self.w.dims.m_inner.into());
                self.draw.rect(outer, self.palette.accent);
                self.draw.rect(inner, self.palette.text_selection);
            }
        }
    }

    fn text(
        &mut self,
        id: &Id,
        pos: Coord,
        rect: Rect,
        text: &Forme,
        tokens: &[(u32, theme::TextColors)],
        bg: Option<theme::Color>,
    ) {
        let is_disabled = self.ev.is_disabled(id);

        let bb = Quad::conv(rect);
        self.draw
            .text(pos.cast(), bb, text, is_disabled, tokens, self.palette, bg);
    }

    fn decorate_text(
        &mut self,
        id: &Id,
        pos: Coord,
        rect: Rect,
        text: &Forme,
        decorations: &[(u32, text::Decoration)],
        bg: Option<theme::Color>,
    ) {
        let is_disabled = self.ev.is_disabled(id);

        let bb = Quad::conv(rect);
        self.draw.decorate_text(
            pos.cast(),
            bb,
            text,
            is_disabled,
            decorations,
            self.palette,
            bg,
        );
    }

    fn text_cursor(
        &mut self,
        id: &Id,
        pos: Coord,
        rect: Rect,
        text: &Forme,
        byte: usize,
        color: theme::Color,
    ) {
        if self.ev.window_has_focus() && !self.w.anim.text_cursor(&mut self.draw, id, byte) {
            return;
        }

        let width = self.w.dims.mark_line;
        let pos = Vec2::conv(pos);
        let bb = Quad::conv(rect);
        let l_half = (0.5 * width).floor();

        let mut col = color.as_rgba().unwrap_or(self.palette.nav_focus);

        for cursor in text.text_glyph_pos(byte).rev() {
            let mut p1 = pos + Vec2::from(cursor.pos);
            let mut p2 = p1;
            p1.1 -= cursor.ascent;
            p2.1 -= cursor.descent;
            p1.0 -= l_half;
            p2.0 += width - l_half;

            if let Some(quad) = Quad::from_coords(p1, p2).intersection(&bb) {
                self.draw.rect(quad, col);
            }

            if cursor.embedding_level() > 0 {
                // Add a hat to indicate directionality.
                let height = width;
                let quad = if cursor.is_ltr() {
                    Quad::from_coords(Vec2(p2.0, p1.1), Vec2(p2.0 + width, p1.1 + height))
                } else {
                    Quad::from_coords(Vec2(p1.0 - width, p1.1), Vec2(p1.0, p1.1 + height))
                };
                if let Some(quad) = quad.intersection(&bb) {
                    self.draw.rect(quad, col);
                }
            }
            // hack to make secondary marker grey:
            col = col.average();
        }
    }

    fn glyphs(
        &mut self,
        id: &Id,
        rect: Rect,
        class: TextClass,
        text: &'static str,
        col: theme::Color,
        bg: Option<theme::Color>,
    ) {
        if let Some(forme) = self.w.glyphs.borrow().get(&(class, text)) {
            let col = col.as_text(self.palette, bg, self.ev.is_disabled(id));
            self.draw.text_run(rect.cast(), forme, col);
        }
    }

    fn check_box(&mut self, id: &Id, rect: Rect, checked: bool, _: Option<Instant>) {
        let state = InputState::new_all(self.ev, id);
        let outer = Quad::conv(rect);
        let inner = outer.shrink(self.w.dims.button_frame as f32);

        let col_bg = self.palette.field(state);
        self.draw.rect(inner, col_bg);

        let col_frame = self.palette.nav_region(state).unwrap_or(self.palette.frame);
        self.draw.frame(outer, inner, col_frame);

        if checked {
            let inner = inner.shrink(self.w.dims.m_inner as f32);
            let col = self.palette.check_mark_state(state);
            self.draw.rect(inner, col);
        }
    }

    fn radio_box(&mut self, id: &Id, rect: Rect, checked: bool, last_change: Option<Instant>) {
        self.check_box(id, rect, checked, last_change);
    }

    fn mark(&mut self, id: &Id, rect: Rect, style: MarkStyle) {
        let col = if self.ev.is_disabled(id) {
            self.palette.text_disabled
        } else {
            let is_depressed = self.ev.is_depressed(id);
            if self.ev.is_under_mouse(id) || is_depressed {
                self.draw.rect(rect.cast(), self.palette.accent_soft);
            }
            if is_depressed {
                self.palette.accent
            } else {
                self.palette.text
            }
        };

        self.draw_mark(rect, style, col);
    }

    fn scroll_bar(&mut self, id: &Id, id2: &Id, rect: Rect, h_rect: Rect, _: Direction) {
        let track = Quad::conv(rect);
        self.draw.rect(track, self.palette.frame);

        let grip = Quad::conv(h_rect);
        let state = InputState::new2(self.ev, id, id2);
        let col = self.palette.accent_state(state);
        self.draw.rect(grip, col);
    }

    fn slider(&mut self, id: &Id, id2: &Id, rect: Rect, h_rect: Rect, _: Direction) {
        let track = Quad::conv(rect);
        self.draw.rect(track, self.palette.frame);

        let grip = Quad::conv(h_rect);
        let state = InputState::new2(self.ev, id, id2);
        let col = self.palette.accent_soft_state(state);
        self.draw.rect(grip, col);
    }

    fn progress_bar(&mut self, _: &Id, rect: Rect, dir: Direction, value: f32) {
        let mut outer = Quad::conv(rect);
        self.draw.rect(outer, self.palette.frame);

        if dir.is_horizontal() {
            outer.b.0 = outer.a.0 + value * (outer.b.0 - outer.a.0);
        } else {
            outer.b.1 = outer.a.1 + value * (outer.b.1 - outer.a.1);
        }
        self.draw.rect(outer, self.palette.accent_soft);
    }

    fn image(&mut self, id: ImageId, rect: Rect) {
        self.draw.image(id, rect.cast());
    }
}
