// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Window types

use super::common::{RunError, WindowSurface};
use super::shared::Shared;
use super::{AppData, GraphicsInstance, Platform};
use crate::action::WindowActions;
use crate::cast::Cast;
use crate::config::{Config, WindowConfig};
use crate::dir::{Direction, Directional};
use crate::draw::PassType;
use crate::draw::color::Rgba;
use crate::event::{ConfigCx, EventState, InputEvent};
use crate::geom::{Coord, Offset, Rect, Size};
use crate::layout::{Align, Margins, SolveCache};
use crate::messages::Erased;
use crate::runner::PresentResult;
use crate::theme::{DrawCx, SizeCx, Theme, ThemeDraw, dimensions};
use crate::window::{
    Decorations, PopupDescriptor, Properties, WindowErased, WindowId, WindowWidget,
};
use crate::{ActionClose, ActionResize, ConfigAction, Id, Layout, Tile, TileExt, Widget, autoimpl};
use linear_map::LinearMap;
use raw_window_handle::HasWindowHandle;
use std::cell::RefCell;
use std::mem::take;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use winit::dpi::PhysicalSize;
use winit::error::CreateWindowError;
use winit::event::{ButtonSource, ElementState, PointerKind, PointerSource, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::{self as ww, ImeRequest, ImeRequestError, WindowAttributes};

/// Window fields requiring a frame or surface
struct WindowData<G: GraphicsInstance> {
    /// Graphical surface
    graphical: G::Surface,
    /// Frame rate counter
    frame_count: (Instant, u32),
    #[cfg(feature = "accesskit")]
    accesskit: accesskit_winit::Adapter,

    // NOTE: cached components could be here or in Window
    solve_cache: SolveCache,
}

impl<G: GraphicsInstance> WindowData<G> {
    #[inline]
    fn window(&self) -> &dyn winit::window::Window {
        self.graphical.winit_window()
    }
}

/// Per-window data
#[cfg_attr(not(feature = "internal_doc"), doc(hidden))]
#[cfg_attr(docsrs, doc(cfg(internal_doc)))]
#[autoimpl(Debug ignore self.widget, self.ev_state, self.surface)]
pub struct Window<A: AppData, G: GraphicsInstance> {
    surface: Option<(dimensions::Window, WindowData<G>)>,
    actions: WindowActions,
    ev_state: EventState,
    pub(super) widget: crate::window::Window<A>,
    popup_windows: LinearMap<WindowId, Box<dyn winit::window::Window>>,
}

// Public functions, for use by the toolkit
impl<A: AppData, G: GraphicsInstance> Window<A, G> {
    /// Construct window state (widget)
    #[inline]
    pub fn new_boxed(
        config: Rc<RefCell<Config>>,
        platform: Platform,
        window_id: WindowId,
        widget: Box<dyn Widget<Data = A>>,
        title: String,
        props: Properties,
    ) -> Box<Self> {
        let config = WindowConfig::new(config);
        Box::new(Window {
            surface: None,
            actions: WindowActions::None,
            ev_state: EventState::new(window_id, config, platform),
            widget: crate::window::Window::new(widget, title, props),
            popup_windows: LinearMap::new(),
        })
    }

    #[inline]
    pub(super) fn window_id(&self) -> WindowId {
        self.ev_state.window_id
    }

    #[inline]
    pub(super) fn winit_window(&self) -> Option<&dyn winit::window::Window> {
        self.surface.as_ref().map(|d| d.1.window())
    }

    /// Open the window and create render surfaces
    pub(super) fn create_surfaces<T: Theme<G::Shared>>(
        &mut self,
        shared: &mut Shared<A, G, T>,
        data: &A,
        el: &dyn ActiveEventLoop,
        #[allow(unused)] modal_parent: Option<&dyn winit::window::Window>,
    ) -> Result<winit::window::WindowId, RunError> {
        debug_assert!(self.surface.is_none());
        debug_assert!(self.popup_windows.is_empty());
        let time = Instant::now();

        self.ev_state.update_config(1.0);
        let config = self.ev_state.config();
        let mut theme = shared.theme.new_window(config);

        let node = self.widget.as_node(data);
        let _: WindowActions = self.ev_state.full_configure(&theme, node);

        let props = self.widget.properties();
        let transparent = props.transparent;
        let (restrict_min, restrict_max) = (props.restrict_min, props.restrict_max);

        // Construct a window without a size (on Wayland the precise scale
        // factor is not known before constructing the window):
        let mut attrs = WindowAttributes::default();
        attrs.visible = false;
        attrs.window_icon = props.icon.take();
        attrs.transparent = transparent;
        attrs.decorations = self.ev_state.decorations == Decorations::Server;
        if attrs.decorations {
            attrs.title = self.widget.title().to_string();
        }
        let window = el.create_window(attrs)?;
        // TODO: handle modal windows on all platforms: skip taskbar and set owner (not parent) window.
        /* #[cfg(windows_platform)]
        if let Some(_handle) = modal_parent.and_then(|p| p.window_handle().ok()) {
            use winit::platform::windows::WindowExtWindows;
            window.set_skip_taskbar(true);
        } */

        // Reconfigure if necessary (this is cheap):
        let scale_factor = window.scale_factor();
        if scale_factor != 1.0 {
            self.ev_state.update_config(scale_factor as f32);

            let config = self.ev_state.config();
            shared.theme.update_window(&mut theme, config);

            // Update text size which is assigned during configure
            let node = self.widget.as_node(data);
            let _: WindowActions = self.ev_state.full_configure(&theme, node);
        }

        let cx = SizeCx::new(&mut self.ev_state, &theme);
        let mut solve_cache = SolveCache::default();
        solve_cache.find_constraints(self.widget.as_node(data), &cx);

        if self.ev_state.platform().is_desktop() {
            let mut ideal = solve_cache.ideal(true).as_physical();

            let mut restrict_min = restrict_min.then(|| solve_cache.min(true).as_physical());
            let mut restrict_max = restrict_max.then_some(ideal);

            if let Some(mode) = window
                .current_monitor()
                .and_then(|mon| mon.current_video_mode())
            {
                let max_physical_size = mode.size();
                ideal.width = ideal.width.min(max_physical_size.width);
                ideal.height = ideal.height.min(max_physical_size.height);

                if let Some(size) = restrict_min.as_mut() {
                    size.width = size.width.min(max_physical_size.width);
                    size.height = size.height.min(max_physical_size.height);
                }

                if let Some(size) = restrict_max.as_mut() {
                    size.width = size.width.min(max_physical_size.width);
                    size.height = size.height.min(max_physical_size.height);
                }
            }

            const ZERO: PhysicalSize<u32> = PhysicalSize::new(0, 0);
            if ideal != ZERO
                && let Some(size) = window.request_surface_size(ideal.into())
            {
                debug_assert_eq!(size, window.surface_size());
            } else {
                // We will receive WindowEvent::Resized and resize then.
                // Unfortunately we can't rely on this since some platforms (X11)
                // don't always behave as expected, thus we must resize now.
            }

            if let Some(size) = restrict_min
                && size != ZERO
            {
                window.set_min_surface_size(Some(size.into()));
            }
            if let Some(size) = restrict_max
                && size != ZERO
            {
                window.set_max_surface_size(Some(size.into()));
            }
        }

        let size: Size = window.surface_size().cast();
        log::info!(
            "Window::resume: constructed with physical size {size:?}, scale factor {scale_factor}",
        );

        let winit_id = window.id();

        #[cfg(feature = "accesskit")]
        let accesskit = todo!(); // FIXME: accesskit_winit::Adapter::with_event_loop_proxy(el, &window, el.create_proxy());

        let mut surface = shared.instance.new_surface(window, transparent)?;
        shared.create_draw_shared(&surface)?;
        surface.configure(&mut shared.draw.as_mut().unwrap().draw, size);

        let window = WindowData {
            graphical: surface,
            frame_count: (Instant::now(), 0),

            #[cfg(feature = "accesskit")]
            accesskit,

            solve_cache,
        };
        self.actions = WindowActions::Redraw;
        self.surface = Some((theme, window));

        self.apply_size(data, true, false);

        log::trace!(target: "kas_perf::wgpu::window", "resume: {}µs", time.elapsed().as_micros());
        Ok(winit_id)
    }

    /// Application suspended. Close popups and clean up temporary state.
    pub(super) fn suspend<T: Theme<G::Shared>>(
        &mut self,
        shared: &mut Shared<A, G, T>,
        data: &A,
        el: &dyn ActiveEventLoop,
    ) -> Option<ActionClose> {
        for popup in self.popup_windows.drain().rev() {
            // TODO: close popup window
        }

        if let Some((ref theme, ref mut window)) = self.surface {
            self.ev_state.suspended(shared);

            // NOTE: this is called on the root window; it may still send pending events to popups
            let id = self.ev_state.window_id;
            let mut awh = ActiveWindowHandle { id, window, el };
            let actions =
                self.ev_state
                    .flush_pending(shared, theme, &mut awh, self.widget.as_node(data));

            if actions == WindowActions::Close {
                Some(ActionClose)
            } else {
                // ignore resize, redraw actions
                None
            }
        } else {
            None
        }
    }

    /// Destroy render surface(s)
    pub(super) fn destroy_surfaces(&mut self) {
        debug_assert!(self.popup_windows.is_empty());
        self.surface = None;
    }

    /// Handle an event
    ///
    /// Returns `true` to force polling temporarily.
    pub(super) fn handle_event<T: Theme<G::Shared>>(
        &mut self,
        shared: &mut Shared<A, G, T>,
        data: &A,
        el: &dyn ActiveEventLoop,
        event: WindowEvent,
    ) -> bool {
        let Some((ref mut theme, ref mut window)) = self.surface else {
            return false;
        };

        #[cfg(feature = "accesskit")]
        todo!(); // FIXME: window.accesskit.process_event(&window.window, &event);

        let event = match event {
            WindowEvent::Moved(_) | WindowEvent::Destroyed => return false,
            WindowEvent::SurfaceResized(size) => {
                // TODO
                if window
                    .graphical
                    .configure(&mut shared.draw.as_mut().unwrap().draw, size.cast())
                {
                    self.apply_size(data, false, false);
                }
                return false;
            }
            WindowEvent::ScaleFactorChanged {
                scale_factor,
                mut surface_size_writer,
            } => {
                // TODO
                // This event is generated when constructing a window but already handled
                if scale_factor as f32 == self.ev_state.config.scale_factor() {
                    return false;
                }

                // Note: API allows us to set new window size here.
                self.ev_state.update_config(scale_factor as f32);

                let config = self.ev_state.config();
                shared.theme.update_window(theme, config);

                // Force a reconfigure to update text objects:
                self.reconfigure(data);

                let Some((ref theme, ref mut window)) = self.surface else {
                    unreachable!()
                };
                let cx = SizeCx::new(&mut self.ev_state, theme);
                window
                    .solve_cache
                    .find_constraints(self.widget.as_node(data), &cx);
                let min = window.solve_cache.min(true);

                let is_desktop = self.ev_state.platform().is_desktop();
                let size = window.graphical.size();
                let restrict_min = self.widget.properties().restrict_min;
                let mut apply = true;
                if is_desktop && restrict_min && size < min {
                    let size = size.max(min);
                    apply = surface_size_writer
                        .request_surface_size(size.as_physical())
                        .is_err();
                };
                if apply {
                    self.apply_size(data, false, false);
                }
                return false;
            }
            // TODO
            WindowEvent::RedrawRequested => return self.do_draw(shared, data, el).is_err(),

            WindowEvent::CloseRequested => {
                self.actions = WindowActions::Close;
                return false;
            }
            // NOTE: we can probably avoid using the popup id for the rest
            WindowEvent::Focused(state) => InputEvent::Focused(state),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => InputEvent::KeyboardInput {
                event,
                is_synthetic,
            },
            WindowEvent::ModifiersChanged(modifiers) => {
                InputEvent::ModifiersChanged(modifiers.state())
            }
            WindowEvent::Ime(ime) => InputEvent::Ime(ime),
            WindowEvent::PointerMoved {
                position,
                source: PointerSource::Mouse,
                ..
            } => InputEvent::MouseMoved {
                position: position.into(),
            },
            WindowEvent::PointerMoved {
                position,
                source: PointerSource::Touch { finger_id, .. },
                ..
            } => InputEvent::TouchMoved {
                finger_id,
                position: position.into(),
            },
            WindowEvent::PointerEntered {
                kind: PointerKind::Mouse,
                ..
            } => InputEvent::MouseEntered,
            WindowEvent::PointerLeft {
                kind: PointerKind::Mouse,
                ..
            } => InputEvent::MouseLeft,
            WindowEvent::MouseWheel { delta, .. } => InputEvent::MouseWheel { delta },
            WindowEvent::PointerButton {
                state,
                button: ButtonSource::Mouse(button),
                ..
            } => InputEvent::MouseButton { button, state },
            WindowEvent::PointerButton {
                state,
                position,
                button: ButtonSource::Touch { finger_id, .. },
                ..
            } => match state {
                ElementState::Pressed => InputEvent::TouchStart {
                    finger_id,
                    position: position.into(),
                },
                ElementState::Released => InputEvent::TouchEnd {
                    finger_id,
                    position: position.into(),
                },
            },
            WindowEvent::DataTransferReceived { id, serial, value } => {
                InputEvent::DataTransferReceived { id, serial, value }
            }
            _ => return false,
        };

        // TODO: this id should (perhaps) depend on the window that the event was invoked on
        let id = self.ev_state.window_id;
        let mut awh = ActiveWindowHandle { id, window, el };
        let actions = self.ev_state.with(shared, theme, &mut awh, |cx| {
            cx.input_event(self.widget.as_node(data), event)
        });
        self.actions.upgrade(actions);
        false
    }

    /// Handle all pending items before event loop sleeps
    pub(super) fn flush_pending<T: Theme<G::Shared>>(
        &mut self,
        shared: &mut Shared<A, G, T>,
        data: &A,
        el: &dyn ActiveEventLoop,
    ) -> (Option<ActionClose>, Option<Instant>) {
        let Some((ref theme, ref mut window)) = self.surface else {
            return (None, None);
        };

        // NOTE: this is called on the root window; it may still send pending events to popups
        let id = self.ev_state.window_id;
        let mut awh = ActiveWindowHandle { id, window, el };
        let actions =
            self.ev_state
                .flush_pending(shared, theme, &mut awh, self.widget.as_node(data));
        self.actions.upgrade(actions);
        let actions = std::mem::take(&mut self.actions);
        if actions.is_close() {
            return (Some(ActionClose), None);
        }

        let resume = match (
            self.ev_state.next_resume(),
            window.graphical.common_mut().next_resume(),
        ) {
            (None, None) => None,
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (Some(a), Some(b)) => Some(a.min(b)),
        };

        if actions.resize() {
            self.apply_size(data, false, true);
        }
        let Some((ref mut theme, ref mut window)) = self.surface else {
            unreachable!();
        };
        if actions >= WindowActions::Moved {
            let mut awh = ActiveWindowHandle { id, window, el };
            let acts = self.ev_state.reprobe_coordinates(
                shared,
                theme,
                &mut awh,
                self.widget.as_node(data),
            );
            if acts > WindowActions::Moved {
                // Resize and Close actions are unlikely here; delay handling
                self.actions = acts;
            }
        }
        if let Some(icon) = self.ev_state.mouse.update_pointer_icon() {
            window.window().set_cursor(icon.into());
        }

        // NOTE: need_frame_update() does not imply a need to redraw, but other
        // approaches do not yield good frame timing for e.g. kinetic scrolling.
        if actions.redraw() || self.ev_state.need_frame_update() {
            window.window().request_redraw();
        }

        (None, resume)
    }

    /// Send an erased message
    pub(super) fn send_erased(&mut self, id: Id, msg: Erased) {
        self.ev_state.send_erased(id, msg);
    }

    /// Handle a configuration update
    pub(super) fn config_update<T: Theme<G::Shared>>(
        &mut self,
        shared: &mut Shared<A, G, T>,
        data: &A,
        action: ConfigAction,
    ) {
        let Some((ref mut theme, ref mut window)) = self.surface else {
            return;
        };

        if action.contains(ConfigAction::EVENT) {
            self.ev_state
                .update_config(window.window().scale_factor() as f32);
        }

        if action.contains(ConfigAction::THEME_SWITCH) {
            let config = self.ev_state.config();
            *theme = shared.theme.new_window(config);
            self.actions.upgrade(ActionResize);
        } else if action.contains(ConfigAction::THEME) {
            let config = self.ev_state.config();
            let actions = shared.theme.update_window(theme, config);
            self.actions.upgrade(actions);
        }

        self.reconfigure(data);
    }

    #[cfg(feature = "accesskit")]
    pub(super) fn accesskit_event<T: Theme<G::Shared>>(
        &mut self,
        shared: &mut Shared<A, G, T>,
        data: &A,
        event: accesskit_winit::WindowEvent,
    ) {
        let Some((ref theme, ref mut window)) = self.theme_and_window else {
            return;
        };

        use accesskit_winit::WindowEvent as WE;
        match event {
            WE::InitialTreeRequested => window
                .accesskit
                .update_if_active(|| self.ev_state.accesskit_tree_update(&self.widget)),
            WE::ActionRequested(request) => {
                let resize = self.ev_state.with(shared, theme, window, |cx| {
                    cx.handle_accesskit_action(self.widget.as_node(data), request);
                });
                window.resize = window.resize.or(resize);
            }
            WE::AccessibilityDeactivated => {
                self.ev_state.disable_accesskit();
            }
        }
    }

    pub(super) fn update_timer<T: Theme<G::Shared>>(
        &mut self,
        shared: &mut Shared<A, G, T>,
        data: &A,
        el: &dyn ActiveEventLoop,
        requested_resume: Instant,
    ) {
        let Some((ref theme, ref mut window)) = self.surface else {
            return;
        };

        if let Some(_redraw) = window.graphical.common_mut().immediate_redraw() {
            window.window().request_redraw();
        }

        let widget = self.widget.as_node(data);

        if Some(requested_resume) == self.ev_state.next_resume() {
            // NOTE: this is called on the root window; it may still send timer events to popups
            let id = self.ev_state.window_id;
            let mut awh = ActiveWindowHandle { id, window, el };
            let actions = self.ev_state.with(shared, theme, &mut awh, |cx| {
                cx.update_timer(widget);
            });
            self.actions.upgrade(actions);
        } else {
            #[allow(clippy::drop_non_drop)]
            drop(widget); // make the borrow checker happy
        }
    }

    pub(super) fn show_tooltip<T: Theme<G::Shared>>(
        &mut self,
        shared: &mut Shared<A, G, T>,
        el: &dyn ActiveEventLoop,
        target: Id,
        text: String,
    ) {
        let Some((ref theme, ref mut window)) = self.surface else {
            return;
        };

        let id = self.ev_state.window_id;
        let mut awh = ActiveWindowHandle { id, window, el };
        let actions = self.ev_state.with(shared, theme, &mut awh, |cx| {
            self.widget.show_tooltip(cx, target, text)
        });
        self.actions.upgrade(actions);
    }

    /// Add or update a popup with the given `id` and `popup` descriptor
    pub(super) fn add_or_update_popup(
        &mut self,
        el: &dyn ActiveEventLoop,
        data: &A,
        id: WindowId,
        popup: PopupDescriptor,
    ) {
        let Some((ref theme, ref surface)) = self.surface else {
            return;
        };
        let mut cx = SizeCx::new(&mut self.ev_state, theme);

        // Unfortunately winit doesn't tell us whether popups are supported
        // before we try constructing one.
        static POPUPS_ARE_NOT_SUPPORTED: AtomicBool = AtomicBool::new(false);
        if POPUPS_ARE_NOT_SUPPORTED.load(Ordering::Relaxed) {
            return self.widget.add_or_update_popup(&mut cx, data, id, popup);
        }

        let window_handle = match surface.graphical.winit_window().window_handle() {
            Ok(h) => h,
            Err(e) => {
                log::warn!("Failed to get window handle: {e}");
                return;
            }
        };

        let (size, m) = self
            .widget
            .as_node(data)
            .find_node(&popup.id, |mut node| {
                let mut cache = crate::layout::SolveCache::default();
                cache.find_constraints(node.re(), &mut cx);
                let ideal = cache.ideal(false);
                let m = cache.margins();
                (ideal, m)
            })
            .unwrap_or((Size(1, 1), Margins::ZERO));

        // Currently the only way to determine whether real popup windows are
        // supported is to try constructing one.

        let mut attr = WindowAttributes::default()
            .with_surface_size(size.as_physical())
            .with_resizable(false)
            .with_enabled_buttons(ww::WindowButtons::empty())
            .with_title("popup")
            .with_decorations(false)
            .with_window_type(ww::WindowType::Popup);

        if let Some((rect, offset)) = self.widget.as_tile().find_tile_rect(&popup.parent) {
            let anchor = match (popup.direction.is_vertical(), popup.align) {
                (false, Align::TL) => ww::WindowAnchor::Top,
                (false, Align::BR) => ww::WindowAnchor::Bottom,
                (true, Align::TL) => ww::WindowAnchor::Left,
                (true, Align::BR) => ww::WindowAnchor::Right,
                _ => ww::WindowAnchor::Center,
            };
            let anchor_pos = (rect.pos - m.as_offset()).as_physical().into();
            let anchor_size = m.pad(rect.size).as_physical().into();

            let gravity = match popup.direction {
                Direction::Right => ww::WindowGravity::Right,
                Direction::Down => ww::WindowGravity::Bottom,
                Direction::Left => ww::WindowGravity::Left,
                Direction::Up => ww::WindowGravity::Top,
            };
            let constraint_adjustment = if popup.direction.is_vertical() {
                ww::WindowConstraintAdjustment::FLIP_Y
            } else {
                ww::WindowConstraintAdjustment::FLIP_X
            };

            attr = attr.with_positioner(ww::WindowPositioner::new(
                anchor,
                (anchor_pos, anchor_size),
                offset.as_physical_position().into(),
                gravity,
                constraint_adjustment,
            ));
        }

        let attr = unsafe { attr.with_parent_window(Some(window_handle.as_raw())) };

        match el.create_window(attr) {
            Ok(win) => {
                self.popup_windows.insert(id, win);
                return;
            }
            Err(CreateWindowError::PopupNotSupported) => {
                POPUPS_ARE_NOT_SUPPORTED.store(true, Ordering::Relaxed);
                log::info!("Popup windows are not supported, falling back to emulated popups");
                self.widget.add_or_update_popup(&mut cx, data, id, popup);
                self.actions.upgrade(WindowActions::Moved);
            }
            Err(e) => {
                log::warn!("add_or_update_popup failed: {e}");
            }
        }
    }

    pub(super) fn send_close(&mut self, id: WindowId) {
        if id == self.ev_state.window_id {
            self.actions = WindowActions::Close;
        } else if self.widget.remove_popup(id) {
            self.actions.upgrade(WindowActions::Moved);
        }
    }
}

// Internal functions
impl<A: AppData, G: GraphicsInstance> Window<A, G> {
    fn reconfigure(&mut self, data: &A) {
        let time = Instant::now();
        let Some((ref theme, _)) = self.surface else {
            return;
        };

        let actions = self
            .ev_state
            .full_configure(theme, self.widget.as_node(data));
        self.actions.upgrade(actions);

        log::trace!(target: "kas_perf::wgpu::window", "reconfigure: {}µs", time.elapsed().as_micros());
    }

    pub(super) fn update(&mut self, data: &A) {
        let time = Instant::now();
        let Some((ref theme, _)) = self.surface else {
            return;
        };

        let mut cx = ConfigCx::new(theme, &mut self.ev_state);
        cx.update(self.widget.as_node(data));
        self.actions.upgrade(cx.take_actions());

        log::trace!(target: "kas_perf::wgpu::window", "update: {}µs", time.elapsed().as_micros());
    }

    /// Solve for size requirements, apply, then update window size bounds
    fn apply_size(&mut self, data: &A, first: bool, resize: bool) {
        let time = Instant::now();
        let Some((ref theme, ref mut window)) = self.surface else {
            return;
        };
        let rect = Rect::new(Coord::ZERO, window.graphical.size());
        log::debug!("apply_size: rect={rect:?}");

        let solve_cache = &mut window.solve_cache;
        let mut cx = SizeCx::new(&mut self.ev_state, theme);
        if resize {
            solve_cache.find_constraints(self.widget.as_node(data), &cx);
        }
        solve_cache.apply_rect(self.widget.as_node(data), &mut cx, rect, true);
        if first {
            solve_cache.print_widget_hierarchy(self.widget.as_tile());
        }
        debug_assert!(solve_cache.min(false) <= solve_cache.ideal(false));
        self.widget.resize_popups(&mut cx, data);

        // Update window size restrictions: the new width may have changed height requirements
        let props = self.widget.properties();
        let min_size = if props.restrict_min {
            window.solve_cache.min(true).as_physical()
        } else {
            PhysicalSize::new(1, 1)
        };
        let ww = window.window();
        if self.ev_state.platform().is_desktop() {
            ww.set_min_surface_size(Some(min_size.into()));
            ww.set_max_surface_size(
                props
                    .restrict_max
                    .then(|| window.solve_cache.ideal(true).as_physical().into()),
            );
        }

        ww.set_visible(true);
        ww.request_redraw();
        log::trace!(
            target: "kas_perf::wgpu::window",
            "apply_size: {}µs", time.elapsed().as_micros(),
        );
    }

    /// Draw
    ///
    /// Returns an error when drawing is aborted and further event handling may
    /// be needed before a redraw.
    pub(super) fn do_draw<T: Theme<G::Shared>>(
        &mut self,
        shared: &mut Shared<A, G, T>,
        data: &A,
        el: &dyn ActiveEventLoop,
    ) -> Result<(), ()> {
        let start = Instant::now();
        let Some((ref theme, ref mut window)) = self.surface else {
            return Ok(());
        };

        // TODO: current window id
        let id = self.ev_state.window_id;
        let mut awh = ActiveWindowHandle { id, window, el };
        let actions = self
            .ev_state
            .frame_update(shared, theme, &mut awh, &mut self.widget, data);
        self.actions.upgrade(actions);
        if self.actions == WindowActions::Redraw {
            self.actions = WindowActions::None;
        }
        let Some((ref mut theme, ref mut window)) = self.surface else {
            unreachable!();
        };

        #[cfg(feature = "accesskit")]
        if self.ev_state.accesskit_is_enabled() {
            window
                .accesskit
                .update_if_active(|| self.ev_state.accesskit_tree_update(&self.widget))
        }

        self.ev_state.clear_access_key_bindings();

        {
            let rect = Rect::new(Coord::ZERO, window.graphical.size());
            let draw = window.graphical.draw_iface(shared.draw.as_mut().unwrap());

            let mut draw = shared.theme.draw(draw, &mut self.ev_state, theme);
            let draw_cx = DrawCx::new(&mut draw, self.widget.id());
            self.widget.draw(draw_cx);

            draw.new_pass(
                rect,
                Offset::ZERO,
                PassType::Clip,
                Box::new(|draw: &mut dyn ThemeDraw| draw.event_state_overlay()),
            );
        }
        let time2 = Instant::now();

        self.actions
            .upgrade(window.graphical.common_mut().immediate_redraw());
        // NOTE: we used to return Err(()) if !action.is_empty() here, e.g. if a
        // widget requested a resize during draw. Likely it's better not to do
        // this even if the frame is imperfect.

        let clear_color = if self.widget.properties().transparent {
            Rgba::TRANSPARENT
        } else {
            shared.theme.clear_color()
        };
        let result = window
            .graphical
            .present(&mut shared.draw.as_mut().unwrap().draw, clear_color);

        match result {
            PresentResult::Success(time3) => {
                let text_dur_micros = take(&mut window.graphical.common_mut().dur_text);
                let end = Instant::now();
                log::trace!(
                    target: "kas_perf::wgpu::window",
                    "do_draw: {}μs ({}μs widgets, {}μs text, {}μs render, {}μs present)",
                    (end - start).as_micros(),
                    (time2 - start).as_micros(),
                    text_dur_micros.as_micros(),
                    (time3 - time2).as_micros(),
                    (end - time2).as_micros()
                );

                const SECOND: Duration = Duration::from_secs(1);
                window.frame_count.1 += 1;
                if window.frame_count.0 + SECOND <= end {
                    log::debug!(
                        "Window {:?}: {} frames in last second",
                        self.ev_state.window_id,
                        window.frame_count.1
                    );
                    window.frame_count.0 = end;
                    window.frame_count.1 = 0;
                }
            }
            PresentResult::Dropped => (),
            PresentResult::ReconfigureSurface => {
                let size: Size = window.window().surface_size().cast();
                window
                    .graphical
                    .configure(&mut shared.draw.as_mut().unwrap().draw, size);
            }
            PresentResult::Fatal => {
                self.actions = WindowActions::Close;
            }
        };

        Ok(())
    }
}

#[autoimpl(Deref, DerefMut using self.window)]
struct ActiveWindowHandle<'a, G: GraphicsInstance> {
    id: WindowId,
    window: &'a mut WindowData<G>,
    el: &'a dyn ActiveEventLoop,
}

#[crate::split_impl(for<'a, G: GraphicsInstance> ActiveWindowHandle<'a, G>)]
pub(crate) trait WindowDataErased {
    /// Access the [`ActiveEventLoop`]
    fn event_loop(&self) -> &dyn ActiveEventLoop {
        self.el
    }

    /// Enable / update / disable the Input Method Editor
    fn ime_request(&self, request: ImeRequest) -> Result<(), ImeRequestError> {
        self.window().request_ime_update(request)
    }

    /// Get an identifier for and handle to the current window
    ///
    /// This returns a handle to the current popup or top-level window.
    #[inline]
    fn current_window(&self) -> (WindowId, &dyn winit::window::Window) {
        (self.id, self.window())
    }

    /// Get a handle to the top-level window
    ///
    /// Note that this returns a handle to a top-level window. In the case of a
    /// popup, this method returns the handle of the popup's top-level parent
    /// window. An application may have multiple top-level windows.
    fn top_window(&self) -> &dyn winit::window::Window {
        self.window()
    }

    /// True if there is primary selection buffer (Linux)
    #[cfg(all(
        unix,
        not(any(target_os = "macos", target_os = "android", target_os = "emscripten")),
    ))]
    fn has_primary_selection(&self) -> bool {
        self.el.primary_selection_ext().is_some()
    }

    fn solve_cache(&mut self) -> &mut SolveCache {
        &mut self.window.solve_cache
    }
}
