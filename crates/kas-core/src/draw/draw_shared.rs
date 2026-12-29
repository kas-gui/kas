// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Drawing APIs — shared draw state

use crate::ActionRedraw;
use crate::config::RasterConfig;
use crate::draw::color::Rgba;
use crate::draw::{DrawImpl, PassId, alloc::AllocError};
use crate::geom::{Quad, Size, Vec2};
use crate::text::{self, Forme, RunForme};
use crate::theme::Color;
use crate::theme::{self, palette::Linear as Palette};
use std::any::Any;
use std::num::NonZeroU32;
use std::sync::Arc;
use thiserror::Error;

use super::DrawIface;

/// Identifier for an image allocation
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImageId(pub(super) NonZeroU32);

/// Handle for an image
///
/// Serves both to identify an allocated image and to track the number of users
/// via reference counting.
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImageHandle(ImageId, Arc<()>);

impl ImageHandle {
    /// Convert to an [`ImageId`]
    #[inline]
    pub fn id(&self) -> ImageId {
        self.0
    }
}

/// Image formats available for upload
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ImageFormat {
    /// 8-bit unsigned RGBA values (4 bytes per pixel)
    Rgba8,
}

/// Upload failed
#[derive(Error, Debug)]
pub enum UploadError {
    /// Image atlas not found
    #[error("image_upload: unknown atlas {0}")]
    AtlasIndex(u32),
    /// No allocation found for the [`ImageId`] used
    #[error("image_upload: allocation not found: {0:?}")]
    ImageId(ImageId),
    /// Image not within bounds of texture
    #[error("image_upload: texture coordinates not within bounds")]
    TextureCoordinates,
    /// Wrong data length
    #[error("image_upload: bad data length (received {0} bytes)")]
    DataLen(u32),
}

/// Shared draw state
///
/// A single [`SharedState`] instance is shared by all windows and draw contexts.
/// This struct is built over a [`DrawSharedImpl`] object provided by the graphics backend,
/// which may be accessed directly for a lower-level API (though most methods
/// are available through [`SharedState`] directly).
///
/// Note: all functionality is implemented through the [`DrawShared`] trait to
/// allow usage where the `DS` type parameter is unknown. Some functionality is
/// also implemented directly to avoid the need for downcasting.
pub struct SharedState<DS: DrawSharedImpl> {
    /// The graphics backend's [`DrawSharedImpl`] object
    pub(crate) draw: DS,
}

impl<DS: DrawSharedImpl> SharedState<DS> {
    /// Construct (this is only called by the graphics backend)
    pub(crate) fn new(draw: DS) -> Self {
        SharedState { draw }
    }
}

/// Interface over [`SharedState`]
///
/// All methods concern management of resources for drawing.
#[crate::split_impl(for<DS: DrawSharedImpl> SharedState<DS>)]
pub trait DrawShared {
    /// Allocate an image
    ///
    /// Use [`SharedState::image_upload`] to set contents of the new image.
    #[inline]
    fn image_alloc(&mut self, format: ImageFormat, size: Size) -> Result<ImageHandle, AllocError> {
        self.draw
            .image_alloc(format, size)
            .map(|id| ImageHandle(id, Arc::new(())))
    }

    /// Upload an image to the GPU
    ///
    /// This should be called at least once on each image before display. May be
    /// called again to update the image contents.
    ///
    /// The `handle` must point to an existing allocation of size `(w, h)` and
    /// with image format `format` with `b` bytes-per-pixel such that
    /// `data.len() == b * w * h`. Data must be in row-major order.
    ///
    /// On success, this returns an [`ActionRedraw`] to indicate that any
    /// widgets using this image will require a redraw.
    #[inline]
    fn image_upload(
        &mut self,
        handle: &ImageHandle,
        data: &[u8],
    ) -> Result<ActionRedraw, UploadError> {
        self.draw.image_upload(handle.0, data).map(|_| ActionRedraw)
    }

    /// Potentially free an image
    ///
    /// The input `handle` is consumed. If this reduces its reference count to
    /// zero, then the image is freed.
    #[inline]
    fn image_free(&mut self, handle: ImageHandle) {
        if let Ok(()) = Arc::try_unwrap(handle.1) {
            self.draw.image_free(handle.0);
        }
    }

    /// Get the size of an image
    #[inline]
    fn image_size(&self, handle: &ImageHandle) -> Option<Size> {
        self.draw.image_size(handle.0)
    }
}

/// Implementation target for [`DrawShared`]
///
/// This is typically used via [`SharedState`].
pub trait DrawSharedImpl: Any + Sized {
    type Draw: DrawImpl;

    /// Construct a [`DrawIface`]
    ///
    /// For usage by graphics backends.
    fn draw_iface<'iface>(
        shared: &'iface mut SharedState<Self>,
        draw: &'iface mut Self::Draw,
    ) -> DrawIface<'iface, Self> {
        DrawIface {
            draw,
            shared,
            pass: PassId(0),
        }
    }

    /// Get the maximum 2D texture size
    fn max_texture_dimension_2d(&self) -> u32;

    /// Set font raster config
    fn set_raster_config(&mut self, config: &RasterConfig);

    /// Allocate an image
    ///
    /// Use [`DrawSharedImpl::image_upload`] to set contents of the new image.
    fn image_alloc(&mut self, format: ImageFormat, size: Size) -> Result<ImageId, AllocError>;

    /// Upload an image to the GPU
    ///
    /// This should be called at least once on each image before display. May be
    /// called again to update the image contents.
    fn image_upload(&mut self, id: ImageId, data: &[u8]) -> Result<(), UploadError>;

    /// Free an image allocation
    fn image_free(&mut self, id: ImageId);

    /// Query an image's size
    fn image_size(&self, id: ImageId) -> Option<Size>;

    /// Draw the image in the given `rect`
    fn draw_image(&self, draw: &mut Self::Draw, pass: PassId, id: ImageId, rect: Quad);

    /// Draw text from a [`RunForme`]
    fn text_run(
        &mut self,
        draw: &mut Self::Draw,
        pass: PassId,
        bb: Quad,
        text: &RunForme,
        col: Rgba,
    );

    /// Draw text with a list of color effects
    ///
    /// Text is drawn from `pos` and clipped to `bounding_box`.
    ///
    /// The `text` display must be prepared prior to calling this method.
    /// Typically this is done using a [`crate::text::Text`] object.
    ///
    /// The `bg` color may be specified; this is not drawn by this method but
    /// may affect the `text` color.
    fn draw_text(
        &mut self,
        draw: &mut Self::Draw,
        pass: PassId,
        pos: Vec2,
        bounding_box: Quad,
        text: &Forme,
        is_disabled: bool,
        tokens: &[(u32, theme::TextColors)],
        palette: &Palette,
        bg: Option<Color>,
    );

    /// Draw text decorations (e.g. underlines)
    ///
    /// The `text` display must be prepared prior to calling this method.
    /// Typically this is done using a [`crate::text::Text`] object.
    fn decorate_text(
        &mut self,
        draw: &mut Self::Draw,
        pass: PassId,
        pos: Vec2,
        bounding_box: Quad,
        text: &Forme,
        is_disabled: bool,
        decorations: &[(u32, text::Decoration)],
        palette: &Palette,
        bg: Option<Color>,
    );
}
