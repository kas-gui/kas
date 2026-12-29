// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Glyph rastering
//!
//! This module contains helpers for glyph allocation, rastering and drawing,
//! for usage by graphics backends like `kas-wgpu` and `kas-soft`.

use crate::config::SubpixelMode;
use crate::text::{Decoration, DecorationType, LineStyle};
use crate::theme::{Color, TextColors, palette::Linear as Palette};
use kas::cast::{Trunc, traits::*};
use kas::config::RasterConfig;
use kas::draw::alloc::{AllocError, Allocation};
use kas::draw::{PassId, color::Rgba};
use kas::geom::{Quad, Vec2};
use kas_text::fonts::{self, FaceId, Size};
use kas_text::{Forme, Glyph, GlyphId, RunForme};
use rustc_hash::FxHashMap as HashMap;
use swash::zeno::Format;

/// Number of sub-pixel text sizes
///
/// Text `dpem * SCALE_STEPS` is rounded to the nearest integer, so for example
/// `SCALE_STEPS = 4.0` would support a text size of 5.25 pixels per Em.
/// In practice it's not very useful to support fractional text sizes.
const SCALE_STEPS: f32 = 1.0;

/// Support allocation of glyph sprites
///
/// Allocation failures will result in glyphs not drawing.
pub trait SpriteAllocator {
    /// Returns true if sub-pixel rendering is available
    fn query_subpixel_rendering(&self) -> bool;

    /// Allocate a sprite using an 8-bit coverage mask
    fn alloc_mask(&mut self, size: (u32, u32)) -> Result<Allocation, AllocError>;

    /// Allocate a sprite using a 32-bit RGBA coverage mask
    ///
    /// This is an optional feature, only used if
    /// [`Self::query_subpixel_rendering`] returns `true`.
    fn alloc_rgba_mask(&mut self, size: (u32, u32)) -> Result<Allocation, AllocError>;

    /// Allocate a sprite using a 32-bit RGBA bitmap
    ///
    /// This is only used for colored glyphs.
    fn alloc_rgba(&mut self, size: (u32, u32)) -> Result<Allocation, AllocError>;
}

/// Render queue
pub trait RenderQueue {
    /// Push a sprite to the render queue
    fn push_sprite(
        &mut self,
        pass: PassId,
        glyph_pos: Vec2,
        rect: Quad,
        col: Rgba,
        sprite: &Sprite,
    );
}

kas::impl_scope! {
    /// Font rastering configuration
    #[derive(Debug, PartialEq)]
    #[impl_default]
    pub struct Config {
        subpixel_threshold: f32 = 18.0,
        subpixel_x_steps: u8 = 3,
        subpixel_format: Format = Format::Alpha,
    }
}

impl Config {
    /// Choose a sub-pixel precision multiplier based on scale (pixels per Em)
    ///
    /// Must return an integer between 1 and 16.
    fn sub_pixel_x_steps(&self, size: Size) -> u8 {
        if size.dpem() < self.subpixel_threshold {
            self.subpixel_x_steps
        } else {
            1
        }
    }
}

enum Rasterer {
    #[cfg(feature = "ab_glyph")]
    AbGlyph,
    Swash,
}

impl Default for Rasterer {
    #[allow(clippy::needless_return, unreachable_code)]
    fn default() -> Self {
        return Rasterer::Swash;
    }
}

/// A Sprite descriptor
///
/// This descriptor is the hash key used to cache rastered glyphs. It encodes:
///
/// -   The font face
/// -   The glyph index
/// -   The font size, quantized using `SCALE_STEPS == 1.0` (hard-coded)
/// -   The horizontal sub-pixel offset, quantized according to [`Config`]
///     (derived from [`RasterConfig`])
//
// TODO(opt): quantize font-face properties like weight and slant or ignore
// where unused (e.g. for emojis). This isn't trivial since the data is encoded
// in FaceId, we need to guess which properties the rasterer will actually use,
// and we need to ensure that `SpriteDescriptor::new` is fast.
#[derive(Copy, Clone, Eq, PartialEq, Hash)]
pub struct SpriteDescriptor(u64);

impl std::fmt::Debug for SpriteDescriptor {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let dpem_steps = ((self.0 & 0x00FF_FFFF_0000_0000) >> 32) as u32;
        let x_steps = ((self.0 & 0x0F00_0000_0000_0000) >> 56) as u8;
        let y_steps = ((self.0 & 0xF000_0000_0000_0000) >> 60) as u8;
        f.debug_struct("SpriteDescriptor")
            .field("face", &self.face())
            .field("glyph", &self.glyph_u16())
            .field("dpem_steps", &dpem_steps)
            .field("offset_steps", &(x_steps, y_steps))
            .finish()
    }
}

impl SpriteDescriptor {
    /// Construct
    pub fn new(config: &Config, face: FaceId, glyph: Glyph, size: Size) -> Self {
        let face: u16 = face.get().cast();
        // Input GlyphId is 32-bit. We can only store 16 bits here.
        let glyph_id: u32 = if glyph.id.to_u32() <= 0xFFFF {
            glyph.id.to_u32()
        } else {
            GlyphId::NOTDEF.to_u32()
        };

        let steps = config.sub_pixel_x_steps(size);
        let mult = f32::conv(steps);
        let dpem = u32::conv_to(Trunc, size.dpem() * SCALE_STEPS + 0.5);
        let x_off = u8::conv_to(Trunc, glyph.position.0.fract() * mult) % steps;
        // y-offset serves little purpose since we don't support vertical text
        // and kas-text already rounds the v-caret to the nearest pixel.
        let y_off = 0;

        assert!(dpem & 0xFF00_0000 == 0 && x_off & 0xF0 == 0 && y_off & 0xF0 == 0);
        let packed = face as u64
            | ((glyph_id as u64) << 16)
            | ((dpem as u64) << 32)
            | ((x_off as u64) << 56)
            | ((y_off as u64) << 60);
        SpriteDescriptor(packed)
    }

    /// Get `FaceId` descriptor
    pub fn face(self) -> FaceId {
        FaceId::from((self.0 & 0x0000_0000_0000_FFFF) as u32)
    }

    /// Get glyph index (16-bit)
    pub fn glyph_u16(self) -> u16 {
        ((self.0 & 0x0000_0000_FFFF_0000) >> 16).cast()
    }

    /// Get font scale
    pub fn size(self) -> Size {
        let dpem_steps = ((self.0 & 0x00FF_FFFF_0000_0000) >> 32) as u32;
        Size::from_dpem(f32::conv(dpem_steps) / SCALE_STEPS)
    }

    /// Get fractional position
    ///
    /// This may optionally be used (depending on [`Config`]) to improve letter
    /// spacing at small font sizes. Returns the `(x, y)` offsets in the range
    /// `0.0 ≤ x < 1.0` (and the same for `y`).
    pub fn fractional_position(self, config: &Config) -> (f32, f32) {
        let mult = 1.0 / f32::conv(config.sub_pixel_x_steps(self.size()));
        let x_steps = ((self.0 & 0x0F00_0000_0000_0000) >> 56) as u8;
        let x = f32::conv(x_steps) * mult;
        let y = 0.0;
        (x, y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpriteType {
    /// 8-bit coverage mask
    Mask,
    /// 32-bit RGBA coverage mask
    RgbaMask,
    /// 32-bit RGBA bitmap
    Bitmap,
}

/// A Sprite
///
/// A "sprite" is a glyph rendered to a texture with fixed properties. This
/// struct contains everything needed to draw from the sprite.
#[derive(Clone, Debug, Default)]
pub struct Sprite {
    pub atlas: u32,
    pub ty: Option<SpriteType>,
    pub size: Vec2,
    pub offset: Vec2,
    pub tex_quad: Quad,
}

/// A sprite pending upload to the GPU texture
#[derive(Debug)]
pub struct UnpreparedSprite {
    pub atlas: u32,
    pub ty: SpriteType,
    pub origin: (u32, u32),
    pub size: (u32, u32),
    pub data: Vec<u8>,
}

/// A pipeline for rendering text
#[derive(Default)]
pub struct State {
    rasterer: Rasterer,
    #[allow(unused)]
    sb_align: bool,
    #[allow(unused)]
    hint: bool,
    config: Config,
    glyphs: HashMap<SpriteDescriptor, Sprite>,
    prepare: Vec<UnpreparedSprite>,
    scale_cx: swash::scale::ScaleContext,
}

impl State {
    /// Assign raster configuration
    pub fn set_raster_config(&mut self, config: &RasterConfig) {
        match config.mode {
            #[cfg(feature = "ab_glyph")]
            0 | 1 => self.rasterer = Rasterer::AbGlyph,
            3 | 4 => self.rasterer = Rasterer::Swash,
            x => log::warn!("raster mode {x} unavailable; falling back to default"),
        };

        self.sb_align = config.mode == 1;
        self.hint = config.mode == 4;

        self.config = Config {
            subpixel_threshold: config.subpixel_threshold.cast(),
            subpixel_x_steps: config.subpixel_x_steps.clamp(1, 16),
            subpixel_format: match config.subpixel_mode {
                SubpixelMode::None => Format::Alpha,
                SubpixelMode::HorizontalRGB => Format::Subpixel,
            },
        };

        // NOTE: possibly this should force re-drawing of all glyphs, but for
        // now that is out of scope
    }
    /*
    /// Access configuration data
    pub fn config(&self) -> &Config {
        &self.config
    }*/

    /// Returns access to the queue of unprepared sprites
    #[inline]
    pub fn unprepared_sprites(&mut self) -> &mut Vec<UnpreparedSprite> {
        &mut self.prepare
    }

    #[cfg(feature = "ab_glyph")]
    fn raster_ab_glyph(
        &mut self,
        allocator: &mut dyn SpriteAllocator,
        face_id: FaceId,
        size: Size,
        glyphs: &mut dyn Iterator<Item = Glyph>,
    ) {
        use ab_glyph::Font;

        let face_store = fonts::library().get_face(face_id);

        for glyph in glyphs {
            let desc = SpriteDescriptor::new(&self.config, face_id, glyph, size);
            if self.glyphs.contains_key(&desc) {
                continue;
            }

            let (mut x, y) = desc.fractional_position(&self.config);
            if self.sb_align && desc.size().dpem() >= self.config.subpixel_threshold {
                let sf = face_store.scale_by(size);
                x -= sf.h_side_bearing(glyph.id);
            }

            let font = face_store.ab_glyph();
            let scale = face_store.dpu(size).0 * font.height_unscaled();
            let Ok(id) = u16::try_from(glyph.id.to_u32()) else {
                continue;
            };
            let glyph = ab_glyph::Glyph {
                id: ab_glyph::GlyphId(id),
                scale: scale.into(),
                position: ab_glyph::point(x, y),
            };
            let Some(outline) = font.outline_glyph(glyph) else {
                log::warn!("raster_glyphs failed: unable to outline glyph");
                self.glyphs.insert(desc, Sprite::default());
                continue;
            };

            let bounds = outline.px_bounds();
            let offset: (i32, i32) = (bounds.min.x.cast_to(Trunc), bounds.min.y.cast_to(Trunc));
            let size = bounds.max - bounds.min;
            let size = (u32::conv_to(Trunc, size.x), u32::conv_to(Trunc, size.y));
            if size.0 == 0 || size.1 == 0 {
                // Ignore this common error
                self.glyphs.insert(desc, Sprite::default());
                continue;
            }

            let mut data = vec![0; usize::conv(size.0 * size.1)];
            outline.draw(|x, y, c| {
                // Convert to u8 with saturating conversion, rounding down:
                data[usize::conv((y * size.0) + x)] = (c * 256.0) as u8;
            });

            let Ok(alloc) = allocator.alloc_mask(size) else {
                log::warn!("raster_glyphs failed: unable to allocate");
                self.glyphs.insert(desc, Sprite::default());
                continue;
            };

            self.prepare.push(UnpreparedSprite {
                atlas: alloc.atlas,
                ty: SpriteType::Mask,
                origin: alloc.origin,
                size,
                data,
            });

            self.glyphs.insert(desc, Sprite {
                atlas: alloc.atlas,
                ty: Some(SpriteType::Mask),
                size: Vec2(size.0.cast(), size.1.cast()),
                offset: Vec2(offset.0.cast(), offset.1.cast()),
                tex_quad: alloc.tex_quad,
            });
        }
    }

    // NOTE: using dyn Iterator over impl Iterator is slightly slower but saves 2-4kB
    fn raster_swash(
        &mut self,
        allocator: &mut dyn SpriteAllocator,
        face_id: FaceId,
        size: Size,
        glyphs: &mut dyn Iterator<Item = Glyph>,
    ) {
        use swash::scale::{Render, Source, StrikeWith, image::Content};
        use swash::zeno::{Angle, Transform};

        let face = fonts::library().get_face(face_id);
        let font = face.swash();
        let synthesis = face.synthesis();

        let mut scaler = self
            .scale_cx
            .builder(font)
            .size(size.dpem())
            .hint(self.hint)
            .variations(
                synthesis
                    .variation_settings()
                    .iter()
                    .map(|(tag, value)| (swash::tag_from_bytes(&tag.to_be_bytes()), *value)),
            )
            .build();

        let sources = &[
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Bitmap(StrikeWith::BestFit),
            Source::Outline,
        ];

        let format = if allocator.query_subpixel_rendering() {
            self.config.subpixel_format
        } else {
            Format::Alpha
        };

        // Faux italic skew:
        let transform = synthesis
            .skew()
            .map(|angle| Transform::skew(Angle::from_degrees(angle), Angle::ZERO));
        // Faux bold:
        let embolden = if synthesis.embolden() { size.dpem() * 0.02 } else { 0.0 };

        for glyph in glyphs {
            let desc = SpriteDescriptor::new(&self.config, face_id, glyph, size);
            if self.glyphs.contains_key(&desc) {
                continue;
            }

            let Some(image) = Render::new(sources)
                .format(format)
                .offset(desc.fractional_position(&self.config).into())
                .transform(transform)
                .embolden(embolden)
                .render(&mut scaler, desc.glyph_u16())
            else {
                log::warn!("raster_glyphs failed: unable to construct renderer");
                self.glyphs.insert(desc, Sprite::default());
                continue;
            };

            let offset = (image.placement.left, -image.placement.top);
            let size = (image.placement.width, image.placement.height);
            if size.0 == 0 || size.1 == 0 {
                // Ignore this common error
                self.glyphs.insert(desc, Sprite::default());
                continue;
            }

            let sprite = match image.content {
                Content::Mask => {
                    let Ok(alloc) = allocator.alloc_mask(size) else {
                        log::warn!("raster_glyphs failed: unable to allocate");
                        self.glyphs.insert(desc, Sprite::default());
                        continue;
                    };

                    self.prepare.push(UnpreparedSprite {
                        atlas: alloc.atlas,
                        ty: SpriteType::Mask,
                        origin: alloc.origin,
                        size,
                        data: image.data,
                    });

                    Sprite {
                        atlas: alloc.atlas,
                        ty: Some(SpriteType::Mask),
                        size: Vec2(size.0.cast(), size.1.cast()),
                        offset: Vec2(offset.0.cast(), offset.1.cast()),
                        tex_quad: alloc.tex_quad,
                    }
                }
                Content::SubpixelMask => {
                    let Ok(alloc) = allocator.alloc_rgba_mask(size) else {
                        log::warn!("raster_glyphs failed: unable to allocate");
                        self.glyphs.insert(desc, Sprite::default());
                        continue;
                    };

                    self.prepare.push(UnpreparedSprite {
                        atlas: alloc.atlas,
                        ty: SpriteType::RgbaMask,
                        origin: alloc.origin,
                        size,
                        data: image.data,
                    });

                    Sprite {
                        atlas: alloc.atlas,
                        ty: Some(SpriteType::RgbaMask),
                        size: Vec2(size.0.cast(), size.1.cast()),
                        offset: Vec2(offset.0.cast(), offset.1.cast()),
                        tex_quad: alloc.tex_quad,
                    }
                }
                Content::Color => {
                    let Ok(alloc) = allocator.alloc_rgba(size) else {
                        log::warn!("raster_glyphs failed: unable to allocate");
                        self.glyphs.insert(desc, Sprite::default());
                        continue;
                    };

                    self.prepare.push(UnpreparedSprite {
                        atlas: alloc.atlas,
                        ty: SpriteType::Bitmap,
                        origin: alloc.origin,
                        size,
                        data: image.data,
                    });

                    Sprite {
                        atlas: alloc.atlas,
                        ty: Some(SpriteType::Bitmap),
                        size: Vec2(size.0.cast(), size.1.cast()),
                        offset: Vec2(offset.0.cast(), offset.1.cast()),
                        tex_quad: alloc.tex_quad,
                    }
                }
            };

            self.glyphs.insert(desc, sprite);
        }
    }

    /// Raster a sequence of glyphs
    ///
    /// This method prepares sprites and uploads to a texture atlas, ready for
    /// presentation. It is called automatically when text drawing methods
    /// encounter new glyphs.
    #[inline]
    pub fn raster_glyphs(
        &mut self,
        allocator: &mut dyn SpriteAllocator,
        face_id: FaceId,
        size: Size,
        mut glyphs: impl Iterator<Item = Glyph>,
    ) {
        match self.rasterer {
            #[cfg(feature = "ab_glyph")]
            Rasterer::AbGlyph => self.raster_ab_glyph(allocator, face_id, size, &mut glyphs),
            Rasterer::Swash => self.raster_swash(allocator, face_id, size, &mut glyphs),
        }
    }

    /// Draw a [`RunForme`]
    pub fn text_run(
        &mut self,
        allocator: &mut dyn SpriteAllocator,
        queue: &mut dyn RenderQueue,
        pass: PassId,
        bb: Quad,
        text: &RunForme,
        col: Rgba,
    ) {
        let face = text.face();
        let size = text.size();
        for glyph in text.glyphs() {
            let glyph = Glyph {
                index: glyph.index,
                id: glyph.id,
                position: glyph.position + bb.a.into(),
            };
            let desc = SpriteDescriptor::new(&self.config, face, glyph, size);
            let sprite = match self.glyphs.get(&desc) {
                Some(sprite) => sprite,
                None => {
                    self.raster_glyphs(allocator, face, size, text.glyphs().cloned());
                    match self.glyphs.get(&desc) {
                        Some(sprite) => sprite,
                        None => continue,
                    }
                }
            };
            queue.push_sprite(pass, Vec2::from(glyph.position), bb, col, sprite);
        }
    }

    /// Draw text with a single color
    pub fn text_with_color(
        &mut self,
        allocator: &mut dyn SpriteAllocator,
        queue: &mut dyn RenderQueue,
        pass: PassId,
        pos: Vec2,
        bb: Quad,
        text: &Forme,
        col: Rgba,
    ) {
        for run in text.runs::<()>(pos.into(), &[]) {
            let face = run.face_id();
            let size = run.size();
            for glyph in run.glyphs() {
                let desc = SpriteDescriptor::new(&self.config, face, glyph, size);
                let sprite = match self.glyphs.get(&desc) {
                    Some(sprite) => sprite,
                    None => {
                        self.raster_glyphs(allocator, face, size, run.glyphs());
                        match self.glyphs.get(&desc) {
                            Some(sprite) => sprite,
                            None => continue,
                        }
                    }
                };
                queue.push_sprite(pass, Vec2::from(glyph.position), bb, col, sprite);
            }
        }
    }

    /// Draw text with color effects
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        allocator: &mut dyn SpriteAllocator,
        queue: &mut dyn RenderQueue,
        pass: PassId,
        pos: Vec2,
        bb: Quad,
        text: &Forme,
        is_disabled: bool,
        tokens: &[(u32, TextColors)],
        palette: &Palette,
        bg: Option<Color>,
        mut draw_quad: impl FnMut(Quad, Rgba),
    ) {
        // Optimisation: use cheaper Forme::runs method
        if tokens.len() <= 1
            && tokens
                .first()
                .map(|e| e.1 == Default::default())
                .unwrap_or(true)
        {
            let col = Color::default().as_text(palette, bg, is_disabled);
            self.text_with_color(allocator, queue, pass, pos, bb, text, col);
            return;
        }

        for run in text.runs(pos.into(), tokens) {
            let face = run.face_id();
            let size = run.size();
            let for_glyph = |glyph: Glyph, token: TextColors| {
                let desc = SpriteDescriptor::new(&self.config, face, glyph, size);
                let sprite = match self.glyphs.get(&desc) {
                    Some(sprite) => sprite,
                    None => {
                        self.raster_glyphs(allocator, face, size, run.glyphs());
                        match self.glyphs.get(&desc) {
                            Some(sprite) => sprite,
                            None => return,
                        }
                    }
                };

                let col = token.as_text(palette, bg, is_disabled);
                queue.push_sprite(pass, glyph.position.into(), bb, col, sprite);
            };

            let for_range = |p: kas_text::Vec2, x2, colors: TextColors| {
                let Some(col) = colors.as_background(palette) else {
                    return;
                };

                let a = Vec2(p.0, run.line_top());
                let b = Vec2(x2, run.line_bottom());
                debug_assert!(a <= b, "expected {a:?} <= {b:?}");
                if let Some(quad) = Quad::from_coords(a, b).intersection(&bb) {
                    draw_quad(quad, col);
                }
            };

            run.glyphs_with_effects(for_glyph, for_range);
        }
    }

    /// Draw text decorations (e.g. underlines)
    #[allow(clippy::too_many_arguments)]
    pub fn decorate_text(
        &mut self,
        pos: Vec2,
        bb: Quad,
        text: &Forme,
        is_disabled: bool,
        tokens: &[(u32, Decoration)],
        palette: &Palette,
        bg: Option<Color>,
        mut draw_quad: impl FnMut(Quad, Rgba),
    ) {
        // Optimisation: do nothing
        if tokens.len() <= 1
            && tokens
                .first()
                .map(|e| e.1 == Default::default())
                .unwrap_or(true)
        {
            return;
        }

        for run in text.runs(pos.into(), tokens) {
            let sf = run.scaled_face();
            let for_range = |p: kas_text::Vec2, x2, token: Decoration| {
                let metrics = match token.dec {
                    DecorationType::None => return,
                    DecorationType::Underline => sf.underline_metrics(),
                    DecorationType::Strikethrough => sf.strikethrough_metrics(),
                };
                let Some(metrics) = metrics else { return };

                let a = Vec2(p.0, p.1 - metrics.top.ceil());
                let b = Vec2(x2, a.1 + metrics.thickness.ceil());
                let Some(quad) = Quad::from_coords(a, b).intersection(&bb) else {
                    return;
                };

                // Known limitation: this cannot depend on the background color.
                let col = token.color.as_text(palette, bg, is_disabled);

                match token.style {
                    LineStyle::Solid => draw_quad(quad, col),
                }
            };

            run.glyphs_with_effects(|_, _| (), for_range);
        }
    }
}
