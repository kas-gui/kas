// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Graphics backend interfaces
//!
//! This module exposes interfaces and utilities for use by graphics backend
//! implementations like `kas-wgpu` and `kas-soft`.

use crate::draw::color::Rgba;
use crate::draw::{DrawIface, DrawSharedImpl, WindowCommon};
use crate::geom::Size;
use std::time::Instant;
use thiserror::Error;

/// Possible run-time errors
#[non_exhaustive]
#[derive(Error, Debug)]
pub enum RunError {
    /// Failure from the graphics sub-system
    #[error("error from graphics sub-system")]
    Graphics(Box<dyn std::error::Error + 'static>),

    #[error("window creation failed")]
    CreateWindow(#[from] winit::error::CreateWindowError),

    /// A general error that may occur during a request to the windowing system.
    #[error("operation failed")]
    RequestError(#[from] winit::error::RequestError),
}

/// Frame presentation outcomes
#[non_exhaustive]
#[derive(Debug)]
pub enum PresentResult {
    /// Success
    ///
    /// Includes the time at which rendering finishes (excluding synchronisation delays).
    Success(Instant),
    /// The frame was dropped, e.g. due to timeout or being occluded.
    Dropped,
    /// The surface is outdated and should be reconfigured.
    ///
    /// (The frame may or may not have been presented.)
    ReconfigureSurface,
    /// A fatal error: the window should be closed.
    ///
    /// An error message should be logged by the method returning this result.
    Fatal,
}

/// Graphics features requirement and support
pub struct GraphicsFeatures {
    /// Support for sub-pixel font rendering
    pub subpixel_rendering: bool,
}

/// Context for a graphics backend
pub trait GraphicsInstance {
    /// Draw state shared by all windows
    type Shared: DrawSharedImpl;

    /// Window surface
    type Surface: WindowSurface<Shared = Self::Shared>;

    /// Construct shared state
    ///
    /// Providing a `surface` may aid construction of a graphics adapter
    /// (see [`compatible_surface`](https://docs.rs/wgpu/latest/wgpu/type.RequestAdapterOptions.html#structfield.compatible_surface)).
    ///
    /// The given `features` should be enabled if available.
    fn new_shared(
        &mut self,
        surface: Option<&Self::Surface>,
        features: GraphicsFeatures,
    ) -> std::result::Result<Self::Shared, RunError>;

    /// Consume the window and construct a drawable surface
    ///
    /// It is required to call [`WindowSurface::configure`] after this.
    fn new_surface(
        &mut self,
        window: Box<dyn winit::window::Window>,
        transparent: bool,
    ) -> std::result::Result<Self::Surface, RunError>
    where
        Self: Sized;
}

/// Window graphical surface requirements
pub trait WindowSurface {
    /// Shared draw state
    type Shared: kas::draw::DrawSharedImpl;

    /// Get current surface size
    fn size(&self) -> Size;

    /// Resize surface
    ///
    /// Returns `true` when the new `size` did not match the old surface size.
    fn configure(&mut self, shared: &mut Self::Shared, size: Size) -> bool;

    /// Construct a DrawIface object
    fn draw_iface<'iface>(
        &'iface mut self,
        shared: &'iface mut kas::draw::SharedState<Self::Shared>,
    ) -> DrawIface<'iface, Self::Shared>;

    /// Access common data
    fn common_mut(&mut self) -> &mut WindowCommon;

    /// Present frame
    ///
    /// Return time at which render finishes
    fn present(&mut self, shared: &mut Self::Shared, clear_color: Rgba) -> PresentResult;

    /// Access the owned winit window
    fn winit_window(&self) -> &dyn winit::window::Window;
}
