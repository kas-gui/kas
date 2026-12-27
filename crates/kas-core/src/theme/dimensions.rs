// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Theme dimensions and per-window data
//!
//! This module is for usage by theme implementations; for examples see
//! [`SimpleTheme`](super::SimpleTheme) and [`FlatTheme`](super::FlatTheme).

use kas_text::RunForme;
use kas_text::fonts::FontSelector;
use linear_map::LinearMap;
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32;

use super::{BarStyle, BoxStyle, FrameStyle, MarginStyle, MarkStyle, TextClass};
use crate::cast::{Ceil, Nearest, traits::*};
use crate::config::WindowConfig;
use crate::dir::{Direction, Directional};
use crate::geom::{Rect, Size, Vec2};
use crate::layout::{AlignPair, FrameRules, Margins, SizeRules, Stretch};
use crate::text::fonts;
use crate::{ActionResize, ConfigAction};

crate::impl_scope! {
    /// Parameterisation of [`Scaled`]
    ///
    /// All dimensions are multiplied by the DPI factor, then rounded to the
    /// nearest integer. Example: `(2.0 * 1.25).round() = 3.0`.
    ///
    /// "Reasonable defaults" are provided for all values.
    #[derive(Clone, Debug)]
    #[impl_default]
    pub struct Unscaled {
        /// Inner margin, used to draw highlight/selection boxes
        ///
        /// Guide size: 1px at 100%, 2px at 125%, 2px at 150%, 3px at 200%.
        ///
        /// This is the smallest of the fixed margin sizes, and only really
        /// useful to reserve space for drawing selection boxes.
        pub m_inner: f32 = 1.25,
        /// A small margin for inner layout
        ///
        /// Guide size: 2px at 100%, 3px at 125%, 4px at 150%, 5px at 200%.
        pub m_tiny: f32 = 2.4,
        /// Small external margin size
        ///
        /// Guide size: 4px at 100%, 5px at 125%, 7px at 150%, 9px at 200%.
        pub m_small: f32 = 4.35,
        /// Large margin, used between elements such as buttons
        ///
        /// Guide size: 7px at 100%, 9px at 125%, 11px at 150%, 15px at 200%.
        pub m_large: f32 = 7.4,
        /// Huge margin, used between things like file icons
        ///
        /// Guide size: 15px at 100%.
        pub m_huge: f32 = 15.0,
        /// Margin around text elements (horiz, vert)
        pub m_text: (f32, f32) = (3.3, 0.8),
        /// Frame size
        pub frame: f32 = 2.4,
        /// Window frame size
        pub frame_window: f32 = 4.0,
        /// Popup frame size
        pub frame_popup: f32 = 0.0,
        /// MenuEntry frame size (horiz, vert)
        pub menu_frame: f32 = 2.4,
        /// Button frame size (non-flat outer region)
        pub button_frame: f32 = 2.4,
        /// Button inner margin (also drawable)
        pub button_inner: f32 = 0.0,
        /// CheckBox size
        pub check_box: f32 = 18.0,
        /// Larger size of a mark
        pub mark: f32 = 10.0,
        /// Length of a slider grip (handle); minimum length of a scroll bar grip
        pub grip_len: f32 = 16.0,
        /// Minimum size for a horizontal scroll bar
        pub scroll_bar_size: Vec2 = Vec2(24.0, 8.0),
        /// Minimum size for a horizontal slider
        pub slider_size: Vec2 = Vec2(24.0, 12.0),
        /// Minimum size for a horizontal progress bar
        pub progress_bar: Vec2 = Vec2(24.0, 8.0),
        /// Shadow size (average)
        pub shadow_size: Vec2 = Vec2::ZERO,
        /// Proportional offset of shadow (range: -1..=1)
        pub shadow_rel_offset: Vec2 = Vec2::ZERO,
    }
}

/// Dimensions available within [`Window`]
#[derive(Clone, Debug)]
pub struct Scaled {
    /// Scale factor
    pub scale: f32,
    font_size: fonts::Size,
    class_size: LinearMap<TextClass, fonts::Size>,
    pub mark_line: f32,
    pub diagonal_mark_line: f32,
    pub min_line_len_em: f32,
    pub m_inner: u16,
    pub m_tiny: u16,
    pub m_small: u16,
    pub m_large: u16,
    pub m_huge: u16,
    pub m_text: (u16, u16),
    pub frame: i32,
    pub frame_window: i32,
    pub frame_popup: i32,
    pub menu_frame: i32,
    pub button_frame: i32,
    pub button_inner: u16,
    pub check_box: i32,
    pub mark: i32,
    pub grip_len: i32,
    pub scroll_bar: Size,
    pub slider: Size,
    pub progress_bar: Size,
    pub shadow_a: Vec2,
    pub shadow_b: Vec2,
}

impl Scaled {
    pub fn new(params: &Unscaled, config: &WindowConfig) -> Self {
        let scale = config.scale_factor();
        let font = config.font();

        let text_m0 = (params.m_text.0 * scale).cast_to(Nearest);
        let text_m1 = (params.m_text.1 * scale).cast_to(Nearest);

        let shadow_size = params.shadow_size * scale;
        let shadow_offset = shadow_size * params.shadow_rel_offset;

        let mark_line = (1.6 * scale).round().max(1.0);

        Scaled {
            scale,
            font_size: font.base_size().scale_by(scale),
            class_size: font.non_default_size(scale).collect(),
            mark_line,
            diagonal_mark_line: mark_line / f32::sqrt(2.0),
            min_line_len_em: 8.0,
            m_inner: (params.m_inner * scale).cast_to(Nearest),
            m_tiny: (params.m_tiny * scale).cast_to(Nearest),
            m_small: (params.m_small * scale).cast_to(Nearest),
            m_large: (params.m_large * scale).cast_to(Nearest),
            m_huge: (params.m_huge * scale).cast_to(Nearest),
            m_text: (text_m0, text_m1),
            frame: (params.frame * scale).cast_to(Nearest),
            frame_window: (params.frame_window * scale).cast_to(Nearest),
            frame_popup: (params.frame_popup * scale).cast_to(Nearest),
            menu_frame: (params.menu_frame * scale).cast_to(Nearest),
            button_frame: (params.button_frame * scale).cast_to(Nearest),
            button_inner: (params.button_inner * scale).cast_to(Nearest),
            check_box: i32::conv_to(Nearest, params.check_box * scale),
            mark: i32::conv_to(Nearest, params.mark * scale),
            grip_len: i32::conv_to(Nearest, params.grip_len * scale),
            scroll_bar: Size::conv_to(Nearest, params.scroll_bar_size * scale),
            slider: Size::conv_to(Nearest, params.slider_size * scale),
            progress_bar: Size::conv_to(Nearest, params.progress_bar * scale),
            shadow_a: shadow_offset - shadow_size,
            shadow_b: shadow_offset + shadow_size,
        }
    }
}

/// Per-window theme data
pub struct Window {
    /// Dimensions, according to the current scale factor
    pub dims: Scaled,
    /// Animation state
    pub anim: super::anim::AnimState,
    /// Glyph formes
    pub glyphs: RefCell<HashMap<(TextClass, &'static str), RunForme>>,
}

impl Window {
    /// Construct
    pub fn new(dims: &Unscaled, config: &WindowConfig) -> Self {
        let dims = Scaled::new(dims, config);
        let anim = super::anim::AnimState::new(&config.theme());
        let glyphs = Default::default();
        Window { dims, anim, glyphs }
    }

    /// Updates self based on new `config` data
    pub(crate) fn update(
        &mut self,
        dims: &Unscaled,
        config: &WindowConfig,
        action: ConfigAction,
    ) -> Option<ActionResize> {
        if action.contains(ConfigAction::ANIMATION) {
            self.anim = super::anim::AnimState::new(&config.theme());
        }

        if action.intersects(ConfigAction::SCALE_FACTOR | ConfigAction::FONT) {
            self.dims = Scaled::new(dims, config);
            self.glyphs.borrow_mut().clear();
            Some(ActionResize)
        } else {
            None
        }
    }

    /// Get the scale factor
    pub fn scale_factor(&self) -> f32 {
        self.dims.scale
    }

    /// Get the default font size for `class`
    pub fn font_size(&self, class: TextClass) -> fonts::Size {
        self.dims
            .class_size
            .get(&class)
            .cloned()
            .unwrap_or(self.dims.font_size)
    }

    /// Get the `(min, ideal)` line length for text which wraps
    pub fn wrapped_line_len(&self, _: TextClass, size: fonts::Size) -> (i32, i32) {
        let min: i32 = (size.dpem() * self.dims.min_line_len_em).cast_to(Nearest);
        (min, 2 * min)
    }

    /// The smallest reasonable size for a visible (non-frame) component
    ///
    /// This is used as a suggestion by some heuristics.
    pub fn min_element_size(&self) -> i32 {
        (self.dims.scale * 8.0).cast_to(Nearest)
    }

    /// The minimum size of a scrollable area
    pub fn min_scroll_size(&self, axis_is_vertical: bool, class: TextClass) -> i32 {
        let factor = if axis_is_vertical {
            3.0
        } else {
            self.dims.min_line_len_em
        };
        (self.font_size(class).dpem() * factor).cast_to(Ceil)
    }

    /// The length of the grip (draggable handle) on a scroll bar or slider
    pub fn grip_len(&self) -> i32 {
        self.dims.grip_len
    }

    /// The width of a vertical scroll bar
    pub fn scroll_bar_width(&self) -> i32 {
        self.dims.scroll_bar.1
    }

    /// Get margin size
    pub fn margins(&self, style: MarginStyle) -> Margins {
        match style {
            MarginStyle::None => Margins::ZERO,
            MarginStyle::Inner => Margins::splat(self.dims.m_inner),
            MarginStyle::Tiny => Margins::splat(self.dims.m_tiny),
            MarginStyle::Small => Margins::splat(self.dims.m_small),
            MarginStyle::Large => Margins::splat(self.dims.m_large),
            MarginStyle::Huge => Margins::splat(self.dims.m_huge),
            MarginStyle::Text => Margins::hv_splat(self.dims.m_text),
            MarginStyle::Px(px) => Margins::splat(u16::conv_to(Nearest, px * self.dims.scale)),
            MarginStyle::Em(em) => {
                Margins::splat(u16::conv_to(Nearest, em * self.dims.font_size.dpem()))
            }
        }
    }

    /// Size rules for a bar feature
    pub fn bar(&self, style: BarStyle, dir: Direction, axis_is_vertical: bool) -> SizeRules {
        let mut ideal_mul = 3;
        let (mut size, m) = match style {
            BarStyle::Progress => (self.dims.progress_bar, self.dims.m_large),
            BarStyle::Scroll => (self.dims.scroll_bar, 0),
            BarStyle::Separator => return SizeRules::fixed(self.dims.frame),
            BarStyle::Slider => {
                ideal_mul = 5;
                (self.dims.slider, self.dims.m_large)
            }
        };

        let mut stretch = Stretch::High;
        if dir.is_vertical() != axis_is_vertical {
            size = size.transpose();
            ideal_mul = 1;
            stretch = Stretch::None;
        }
        SizeRules::new(size.0, ideal_mul * size.0, stretch).with_margin(m)
    }

    /// Align a bar's rect
    pub fn align_bar(
        &self,
        style: BarStyle,
        dir: Direction,
        Rect { mut pos, mut size }: Rect,
    ) -> Rect {
        let ideal = match style {
            BarStyle::Progress => self.dims.progress_bar.1,
            BarStyle::Scroll => self.dims.scroll_bar.1,
            BarStyle::Separator => self.dims.frame,
            BarStyle::Slider => self.dims.slider.1,
        };

        match dir.is_vertical() {
            false if ideal < size.1 => {
                pos.1 += (size.1 - ideal) / 2;
                size.1 = ideal;
            }
            true if ideal < size.0 => {
                pos.0 += (size.0 - ideal) / 2;
                size.0 = ideal;
            }
            _ => (),
        };

        Rect { pos, size }
    }

    /// Size rules for a box feature
    pub fn r#box(&self, _: BoxStyle) -> SizeRules {
        SizeRules::fixed(self.dims.check_box).with_margin(self.dims.m_small)
    }

    /// Align a box's rect
    ///
    /// In case the input `rect` is larger than desired on either axis, it is
    /// reduced in size and offset within the original `rect` as is preferred.
    pub fn align_box(&self, _: BoxStyle, rect: Rect, align: AlignPair) -> Rect {
        let ideal_size = Size::splat(self.dims.check_box);
        align.aligned_rect(ideal_size, rect)
    }

    /// Size rules for static `text`
    pub fn glyphs(
        &self,
        class: TextClass,
        font: FontSelector,
        text: &'static str,
        axis_is_vertical: bool,
    ) -> SizeRules {
        let mut glyphs = self.glyphs.borrow_mut();
        let forme = glyphs.entry((class, text)).or_insert_with(|| {
            let size = self.font_size(class);
            RunForme::new(text, font, size)
                .unwrap_or_else(|_| RunForme::new("□", font, size).unwrap())
        });
        let bb = forme.bounding_box();
        let w = if axis_is_vertical { bb.1 } else { bb.0 }.cast_to(Ceil);
        SizeRules::fixed(w).with_margin(self.dims.m_tiny)
    }

    /// Size rules for a mark
    pub fn mark(&self, style: MarkStyle, axis_is_vertical: bool) -> SizeRules {
        let w = match style {
            MarkStyle::Chevron(dir) => match dir.is_vertical() == axis_is_vertical {
                true => self.dims.mark / 2 + i32::conv_to(Ceil, self.dims.mark_line),
                false => self.dims.mark + i32::conv_to(Ceil, self.dims.mark_line),
            },
            MarkStyle::X | MarkStyle::Plus | MarkStyle::Minus => {
                self.dims.mark + i32::conv_to(Ceil, self.dims.mark_line)
            }
        };
        SizeRules::fixed(w).with_margin(self.dims.m_tiny)
    }

    /// Size of a frame around another element
    pub fn frame(&self, style: FrameStyle, is_vert: bool) -> FrameRules {
        let outer = self.dims.m_large;
        match style {
            FrameStyle::None => FrameRules::ZERO,
            FrameStyle::Frame => FrameRules::new_sym(self.dims.frame, 0, outer),
            FrameStyle::Window => FrameRules::new_sym(self.dims.frame_window, 0, 0),
            FrameStyle::Popup => FrameRules::new_sym(self.dims.frame_popup, 0, 0),
            FrameStyle::MenuEntry => FrameRules::new_sym(self.dims.menu_frame, 0, 0),
            FrameStyle::NavFocus => FrameRules::new_sym(0, self.dims.m_inner, 0),
            FrameStyle::Button | FrameStyle::InvisibleButton => {
                FrameRules::new_sym(self.dims.button_frame, self.dims.button_inner, outer)
            }
            FrameStyle::Tab(dir) | FrameStyle::ActiveTab(dir) => {
                let inner = self.dims.button_inner;
                let (inner, outer) = if is_vert != dir.is_vertical() {
                    ((inner, inner), (outer, outer))
                } else if dir.is_reversed() {
                    ((self.dims.button_inner, 0), (outer, 0))
                } else {
                    ((0, self.dims.button_inner), (0, outer))
                };
                FrameRules::new(self.dims.button_frame, inner, outer)
            }
            FrameStyle::Input => FrameRules::new_sym(self.dims.frame, 0, outer),
        }
    }
}
