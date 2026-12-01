// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! WGPU window surface

use crate::draw::{CustomPipe, DrawPipe, DrawWindow};
use kas::cast::Cast;
use kas::draw::color::Rgba;
use kas::draw::{DrawIface, DrawSharedImpl};
use kas::geom::Size;
use kas::runner::graphics::{PresentResult, RunError, WindowCommon, WindowSurface};
use kas::winit::window::Window;
use std::time::Instant;
use wgpu::rwh::HasWindowHandle;
use wgpu::{CurrentSurfaceTexture, PresentMode};

/// Per-window data
pub struct Surface<C: CustomPipe> {
    // SAFETY: field surface must come before field window
    pub(super) surface: wgpu::Surface<'static>,
    window: Box<dyn Window>,
    size: Size,
    transparent: bool,
    draw: DrawWindow<C::Window>,
}

impl<C: CustomPipe> Surface<C> {
    pub fn new(
        instance: &wgpu::Instance,
        window: Box<dyn Window>,
        transparent: bool,
    ) -> Result<Self, RunError>
    where
        Self: Sized,
    {
        let handle = window
            .window_handle()
            .map_err(|e| RunError::Graphics(Box::new(e)))?;
        let handle = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: None,
            raw_window_handle: handle.as_raw(),
        };

        // SAFETY: surface is dropped before window ensuring that
        // raw_window_handle is valid for the lifetime of the surface.
        // Note that the reference guarantees destruction order:
        // > The fields of a struct are dropped in declaration order.
        let result = unsafe { instance.create_surface_unsafe(handle) };

        let surface = result.map_err(|e| RunError::Graphics(Box::new(e)))?;
        Ok(Surface {
            surface,
            window,
            size: Size::ZERO,
            transparent,
            draw: Default::default(),
        })
    }
}

impl<C: CustomPipe> WindowSurface for Surface<C> {
    type Shared = DrawPipe<C>;

    fn size(&self) -> Size {
        self.size
    }

    fn configure(&mut self, shared: &mut Self::Shared, size: Size) -> bool {
        if size == self.size() {
            return false;
        }
        let size = size.min(Size::splat(shared.max_texture_dimension_2d().cast()));
        self.size = size;

        let time = Instant::now();

        shared.resize(&mut self.draw, size);

        use wgpu::CompositeAlphaMode::{Inherit, Opaque, PostMultiplied, PreMultiplied};
        let caps = self.surface.get_capabilities(&shared.adapter);
        let alpha_mode = match self.transparent {
            // FIXME: data conversion is needed somewhere:
            true if caps.alpha_modes.contains(&PreMultiplied) => PreMultiplied,
            true if caps.alpha_modes.contains(&PostMultiplied) => PostMultiplied,
            _ if caps.alpha_modes.contains(&Opaque) => Opaque,
            _ => Inherit, // it is specified that either Opaque or Inherit is supported
        };
        log::debug!("Surface::new: using alpha_mode={alpha_mode:?}");

        let present_mode = if caps.present_modes.contains(&PresentMode::Mailbox) {
            PresentMode::Mailbox
        } else {
            PresentMode::AutoVsync
        };

        let sc_desc = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: crate::draw::RENDER_TEX_FORMAT,
            color_space: wgpu::SurfaceColorSpace::Srgb,
            width: size.0.cast(),
            height: size.1.cast(),
            present_mode,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
        };

        self.surface.configure(&shared.device, &sc_desc);

        log::trace!(
            target: "kas_perf::wgpu::window",
            "do_resize: {}µs",
            time.elapsed().as_micros()
        );
        true
    }

    fn draw_iface<'iface>(
        &'iface mut self,
        shared: &'iface mut kas::draw::SharedState<Self::Shared>,
    ) -> DrawIface<'iface, Self::Shared> {
        DrawSharedImpl::draw_iface(shared, &mut self.draw)
    }

    fn common_mut(&mut self) -> &mut WindowCommon {
        &mut self.draw.common
    }

    fn present(&mut self, shared: &mut Self::Shared, clear_color: Rgba) -> PresentResult {
        let (frame, outdated) = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) => (frame, false),
            CurrentSurfaceTexture::Suboptimal(frame) => (frame, true),
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {
                return PresentResult::Dropped;
            }
            CurrentSurfaceTexture::Outdated => return PresentResult::ReconfigureSurface,
            CurrentSurfaceTexture::Lost => {
                log::error!("present surface: surface has been lost");
                return PresentResult::Fatal;
            }
            CurrentSurfaceTexture::Validation => {
                log::error!("present surface: validation error");
                return PresentResult::Fatal;
            }
        };

        let view = frame.texture.create_view(&Default::default());

        let clear_color = to_wgpu_color(clear_color);
        shared.render(&mut self.draw, &view, clear_color);

        let pre_present = Instant::now();
        shared.queue.present(frame);

        if !outdated {
            PresentResult::Success(pre_present)
        } else {
            PresentResult::ReconfigureSurface
        }
    }

    #[inline]
    fn winit_window(&self) -> &dyn Window {
        &*self.window
    }
}

fn to_wgpu_color(c: Rgba) -> wgpu::Color {
    wgpu::Color {
        r: c.r as f64,
        g: c.g as f64,
        b: c.b as f64,
        a: c.a as f64,
    }
}
