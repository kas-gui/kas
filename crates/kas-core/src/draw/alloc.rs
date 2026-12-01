// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Graphics backend interfaces
//!
//! This module exposes interfaces and utilities for use by graphics backend
//! implementations like `kas-wgpu` and `kas-soft`.

use crate::draw::ImageId;
use crate::geom::{Quad, Size};
use std::num::NonZeroU32;
use std::time::Instant;

/// Construct a new [`ImageId`] from a non-zero `u32` value
#[inline]
pub const fn image_id(nz: NonZeroU32) -> ImageId {
    ImageId(nz)
}

/// Allocation failed: too large or zero sized
#[derive(thiserror::Error, Debug)]
#[error("failed to allocate: size too large or zero-sized")]
pub struct AllocError;

/// An allocation within a texture
#[derive(Debug)]
pub struct Allocation {
    /// Atlas (texture) number
    pub atlas: u32,
    /// Allocation identifier within the atlas
    pub alloc: u32,
    /// Origin within the texture
    ///
    /// (Integer coordinates, for use when uploading.)
    pub origin: (u32, u32),
    /// Texture coordinates (for drawing)
    pub tex_quad: Quad,
}

/// Support allocation of sprites within a texture
pub trait Allocator {
    fn allocate(&mut self, size: Size) -> Result<Allocation, AllocError>;
    fn deallocate(&mut self, atlas: u32, alloc: u32);
}

/// Animation status
#[derive(Copy, Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
#[crate::impl_default(AnimationState::None)]
pub(crate) enum AnimationState {
    /// No frames are queued
    None,
    /// Animation in progress: draw at the next frame time
    Animate,
    /// Timed-animation in progress: draw at the given time
    Timed(Instant),
}

impl AnimationState {
    /// Merge two states (take earliest)
    pub(super) fn merge_in(&mut self, rhs: AnimationState) {
        use AnimationState::*;
        *self = match (*self, rhs) {
            (Animate, _) | (_, Animate) => Animate,
            (Timed(t1), Timed(t2)) => Timed(t1.min(t2)),
            (Timed(t), _) | (_, Timed(t)) => Timed(t),
            (None, None) => None,
        }
    }
}
