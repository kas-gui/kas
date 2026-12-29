// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Shaded theme

use std::cell::RefCell;
use std::f32;
use std::time::Instant;

use crate::{DrawShaded, DrawShadedImpl};
use kas::Id;
use kas::cast::{Ceil, Floor, traits::*};
use kas::config::Config;
use kas::dir::{Direction, Directional};
use kas::draw::{color::Rgba, *};
use kas::event::EventState;
use kas::text::Forme;
use kas::theme::dimensions as dim;
use kas::theme::palette::{InputState, Linear as Palette};
use kas::theme::{Color, FlatTheme, FrameStyle, MarkStyle, SimpleTheme, Theme, ThemeDraw};
use kas::{ConfigAction, geom::*};

/// A theme using simple shading to give apparent depth to elements
#[derive(Clone, Debug)]
pub struct ShadedTheme {
    base: SimpleTheme,
}

impl Default for ShadedTheme {
    fn default() -> Self {
        Self::new(Self::dimensions())
    }
}

impl ShadedTheme {
    /// The default dimensions used by this theme
    pub fn dimensions() -> dim::Unscaled {
        dim::Unscaled {
            m_large: 5.0,
            m_text: (3.4, 0.8),
            frame: 5.0,
            button_frame: 2.0,
            button_inner: 3.0,
            check_box: 24.0,
            mark: 9.0,
            grip_len: 8.0,
            shadow_size: Vec2::splat(6.0),
            shadow_rel_offset: Vec2::ZERO,
            ..Default::default()
        }
    }

    /// Construct using the given ([`Unscaled`](dim::Unscaled)) dimensions
    ///
    /// Unless you require precise control over dimensions, it is recommended to
    /// use `ShadedTheme::default()` instead.
    #[inline]
    pub fn new(dims: dim::Unscaled) -> Self {
        let base = SimpleTheme::new(dims);
        ShadedTheme { base }
    }
}

const NORMS_FRAME: (f32, f32) = (-0.7, 0.7);
const NORMS_TRACK: (f32, f32) = (0.0, -0.7);
const NORMS_SUNK: (f32, f32) = (-0.7, 0.0);
const NORMS_RAISED: (f32, f32) = (0.0, 0.7);

pub struct DrawHandle<'a, DS: DrawSharedImpl> {
    draw: DrawIface<'a, DS>,
    ev: &'a mut EventState,
    w: &'a mut dim::Window,
    palette: &'a Palette,
}

impl<DS: DrawSharedImpl> Theme<DS> for ShadedTheme
where
    DS::Draw: DrawRoundedImpl + DrawShadedImpl,
{
    type Draw<'a> = DrawHandle<'a, DS>;

    fn configure(&mut self, config: &RefCell<Config>, change: ConfigAction) {
        <SimpleTheme as Theme<DS>>::configure(&mut self.base, config, change);
    }

    fn dimensions(&self) -> &dim::Unscaled {
        &self.base.dims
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
            palette: &self.base.palette,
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
        <SimpleTheme as Theme<DS>>::clear_color(&self.base)
    }
}

impl<'a, DS: DrawSharedImpl> DrawHandle<'a, DS>
where
    DS::Draw: DrawRoundedImpl + DrawShadedImpl,
{
    // Type-cast to flat_theme's DrawHandle. Should be equivalent to transmute.
    fn as_flat<'b, 'c>(&'b mut self) -> <FlatTheme as Theme<DS>>::Draw<'c>
    where
        'a: 'c,
        'b: 'c,
    {
        FlatTheme::draw_upcast(self.draw.re(), self.ev, self.w, self.palette)
    }

    /// Draw an input field with optional navigation highlight.
    /// Return the inner rect.
    fn input_field(&mut self, outer: Rect, bg_col: Rgba, nav_focus: bool) -> Quad {
        let outer = Quad::conv(outer);
        let inner = outer.shrink(self.w.dims.frame as f32);
        #[cfg(debug_assertions)]
        {
            if !(inner.a < inner.b) {
                log::warn!("input_field: frame too small: {outer:?}");
            }
        }

        let outer_col = self.palette.background;
        let inner_col = if nav_focus { self.palette.accent_soft } else { outer_col };
        self.draw
            .shaded_square_frame(outer, inner, NORMS_SUNK, outer_col, inner_col);

        self.draw.rect(inner, bg_col);
        inner
    }

    /// Draw a grip (for slider, scroll bar)
    fn draw_grip(&mut self, rect: Rect, state: InputState) {
        let outer = Quad::conv(rect);
        let thickness = outer.size().min_comp() / 2.0;
        let inner = outer.shrink(thickness);
        let col = self.palette.accent_state(state);
        self.draw
            .shaded_round_frame(outer, inner, NORMS_RAISED, col);

        if let Some(col) = self.palette.nav_region(state) {
            let outer = outer.shrink(thickness / 4.0);
            self.draw.rounded_frame(outer, inner, 0.6, col);
        }
    }
}

#[kas::extends(ThemeDraw using self.as_flat())]
impl<'a, DS: DrawSharedImpl> ThemeDraw for DrawHandle<'a, DS>
where
    DS::Draw: DrawRoundedImpl + DrawShadedImpl,
{
    fn components(&mut self) -> (&dim::Window, &mut dyn Draw, &mut EventState) {
        (self.w, &mut self.draw, self.ev)
    }

    fn palette(&self) -> &Palette {
        self.palette
    }

    fn draw_rounded(&mut self) -> Option<&mut dyn DrawRounded> {
        Some(&mut self.draw)
    }

    fn new_pass<'b>(
        &mut self,
        inner_rect: Rect,
        offset: Offset,
        class: PassType,
        f: Box<dyn FnOnce(&mut dyn ThemeDraw) + 'b>,
    ) {
        let mut shadow = Default::default();
        let mut outer_rect = inner_rect;
        if class == PassType::Overlay {
            shadow = Quad::conv(inner_rect);
            shadow.a += self.w.dims.shadow_a;
            shadow.b += self.w.dims.shadow_b;
            let a = Coord::conv_to(Floor, shadow.a);
            let b = Coord::conv_to(Ceil, shadow.b);
            outer_rect = Rect::new(a, (b - a).cast());
        }
        let mut draw = self.draw.new_pass(outer_rect, offset, class);

        if class == PassType::Overlay {
            shadow += offset.cast();
            let inner = Quad::conv(inner_rect + offset);
            draw.rounded_frame_2col(shadow, inner, Rgba::BLACK, Rgba::TRANSPARENT);
        }

        let mut handle = DrawHandle {
            draw,
            ev: self.ev,
            w: self.w,
            palette: self.palette,
        };
        f(&mut handle);
    }

    fn frame(&mut self, id: &Id, rect: Rect, style: FrameStyle, bg: Color) -> Color {
        match style {
            FrameStyle::Frame => {
                let outer = Quad::conv(rect);
                let inner = outer.shrink(self.w.dims.frame as f32);
                let col = self.palette.background;
                self.draw.shaded_round_frame(outer, inner, NORMS_FRAME, col);
            }
            FrameStyle::Popup => {
                let outer = Quad::conv(rect);
                self.draw.rect(outer, self.palette.background);
            }
            FrameStyle::MenuEntry => {
                let state = InputState::new_all(self.ev, id);
                if let Some(col) = self.palette.menu_entry(state) {
                    let outer = Quad::conv(rect);
                    self.draw.rect(outer, col);
                }
            }
            FrameStyle::Button | FrameStyle::InvisibleButton => {
                let state = InputState::new_all(self.ev, id);
                if style == FrameStyle::InvisibleButton && !state.under_mouse() {
                    return bg;
                }
                let outer = Quad::conv(rect);
                let frame = self.w.dims.button_frame as f32 + self.w.dims.button_inner as f32;
                let inner = outer.shrink(frame);

                let col_bg = self.palette.adjust_for_state(
                    bg.try_from_palette(self.palette)
                        .unwrap_or(self.palette.accent_soft),
                    state,
                );
                self.draw
                    .shaded_round_frame(outer, inner, NORMS_RAISED, col_bg);
                self.draw.rect(inner, col_bg);

                if let Some(col) = self.palette.nav_region(state) {
                    let outer = outer.shrink(self.w.dims.m_inner as f32);
                    self.draw.rounded_frame(outer, inner, 0.6, col);
                }
            }
            FrameStyle::Tab(dir) | FrameStyle::ActiveTab(dir) => {
                let state = InputState::new_all(self.ev, id);
                let outer = Quad::conv(rect);
                let mut inner =
                    outer.shrink(self.w.dims.button_frame as f32 + self.w.dims.button_inner as f32);
                match dir {
                    Direction::Right => inner.a.0 = outer.a.0,
                    Direction::Down => inner.a.1 = outer.a.1,
                    Direction::Left => inner.b.0 = outer.b.0,
                    Direction::Up => inner.b.1 = outer.b.1,
                }

                let (bg, col_bg) = if matches!(style, FrameStyle::ActiveTab(_)) {
                    (Color::ACCENT_SOFT, self.palette.accent_soft)
                } else {
                    (bg, bg.as_background(self.palette))
                };
                let col_bg = self.palette.adjust_for_state(col_bg, state);
                self.draw
                    .shaded_round_frame(outer, inner, NORMS_RAISED, col_bg);
                self.draw.rect(inner, col_bg);

                if let Some(col) = self.palette.nav_region(state) {
                    let outer = outer.shrink(self.w.dims.m_inner as f32);
                    self.draw.rounded_frame(outer, inner, 0.6, col);
                }

                return bg;
            }
            FrameStyle::Input => {
                let state = InputState::new_except_depress(self.ev, id);
                let bg_col = bg.as_field(self.palette, state);
                self.input_field(rect, bg_col, state.nav_focus());
            }
            FrameStyle::Window => {
                let outer = Quad::conv(rect);
                let inner = outer.shrink(self.w.dims.frame_window as f32);
                let col = self.palette.background;
                self.draw
                    .shaded_round_frame(outer, inner, NORMS_RAISED, col);
                self.draw.rect(inner, col);
            }
            style => return self.as_flat().frame(id, rect, style, bg),
        }
        bg
    }

    fn separator(&mut self, rect: Rect) {
        let outer = Quad::conv(rect);
        let inner = outer.shrink(outer.size().min_comp() / 2.0);
        let col = self.palette.background;
        self.draw.shaded_round_frame(outer, inner, NORMS_TRACK, col);
    }

    fn check_box(&mut self, id: &Id, rect: Rect, checked: bool, last_change: Option<Instant>) {
        let state = InputState::new_all(self.ev, id);
        let bg_col = self.palette.field(state);
        let inner = self.input_field(rect, bg_col, state.nav_focus());

        self.as_flat()
            .check_mark(inner, state, checked, last_change);
    }

    fn radio_box(&mut self, id: &Id, rect: Rect, checked: bool, last_change: Option<Instant>) {
        let state = InputState::new_all(self.ev, id);
        let anim_fade = 1.0 - self.w.anim.fade_bool(&mut self.draw, checked, last_change);

        let bg_col = self.palette.field(state);

        let inner = self
            .input_field(rect, bg_col, state.nav_focus())
            .shrink(self.w.dims.m_inner as f32);

        if anim_fade < 1.0 {
            let v = inner.size() * (anim_fade / 2.0);
            let inner = Quad::from_coords(inner.a + v, inner.b - v);
            let col = self.palette.check_mark_state(state);
            self.draw.shaded_circle(inner, NORMS_RAISED, col);
        }
    }

    fn scroll_bar(&mut self, id: &Id, id2: &Id, rect: Rect, h_rect: Rect, _: Direction) {
        // track
        let outer = Quad::conv(rect);
        let inner = outer.shrink(outer.size().min_comp() / 2.0);
        let col = self.palette.background;
        self.draw.shaded_round_frame(outer, inner, NORMS_TRACK, col);

        // grip
        let state = InputState::new2(self.ev, id, id2);
        self.draw_grip(h_rect, state);
    }

    fn slider(&mut self, id: &Id, id2: &Id, rect: Rect, h_rect: Rect, dir: Direction) {
        // track
        let mut outer = Quad::conv(rect);
        outer = match dir.is_horizontal() {
            true => outer.shrink_vec(Vec2(0.0, outer.size().1 * (3.0 / 8.0))),
            false => outer.shrink_vec(Vec2(outer.size().0 * (3.0 / 8.0), 0.0)),
        };
        let inner = outer.shrink(outer.size().min_comp() / 2.0);
        let col = self.palette.background;
        self.draw.shaded_round_frame(outer, inner, NORMS_TRACK, col);

        // grip
        let state = InputState::new2(self.ev, id, id2);
        self.draw_grip(h_rect, state);
    }

    fn progress_bar(&mut self, _: &Id, rect: Rect, dir: Direction, value: f32) {
        let mut outer = Quad::conv(rect);
        let inner = outer.shrink(outer.size().min_comp() / 2.0);
        let col = self.palette.frame;
        self.draw.shaded_round_frame(outer, inner, NORMS_TRACK, col);

        if dir.is_horizontal() {
            outer.b.0 = outer.a.0 + value * (outer.b.0 - outer.a.0);
        } else {
            outer.b.1 = outer.a.1 + value * (outer.b.1 - outer.a.1);
        }
        let thickness = outer.size().min_comp() / 2.0;
        let inner = outer.shrink(thickness);
        let col = self.palette.accent_soft;
        self.draw
            .shaded_round_frame(outer, inner, NORMS_RAISED, col);
    }
}
