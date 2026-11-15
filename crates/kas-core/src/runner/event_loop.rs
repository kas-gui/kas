// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Event loop and handling

use super::{AppData, GraphicsInstance, Pending, Shared};
use super::{ProxyAction, Window};
use crate::Tile;
use crate::theme::Theme;
use crate::window::{WindowErased, WindowId};
use std::collections::HashMap;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::StartCause;
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window as ww;

/// Event-loop data structure (i.e. all run-time state)
pub(super) struct Loop<A: AppData, G: GraphicsInstance, T: Theme<G::Shared>> {
    /// State is suspended until we receive Event::Resumed
    suspended: bool,
    /// Window states
    windows: HashMap<WindowId, Box<Window<A, G>>>,
    popups: HashMap<WindowId, WindowId>,
    /// Translates our WindowId to winit's
    id_map: HashMap<ww::WindowId, WindowId>,
    /// Shared application state
    shared: Shared<A, G, T>,
    /// User-provided application data
    data: A,
    /// Timer resumes: (time, window identifier)
    resumes: Vec<(Instant, WindowId)>,
}

impl<A: AppData, G, T> ApplicationHandler for Loop<A, G, T>
where
    G: GraphicsInstance,
    T: Theme<G::Shared>,
{
    fn new_events(&mut self, el: &dyn ActiveEventLoop, cause: StartCause) {
        // TODO: ensure all popup events are forwarded correctly
        el.set_control_flow(ControlFlow::Wait);

        match cause {
            StartCause::ResumeTimeReached { .. } | StartCause::WaitCancelled { .. } => {
                let mut first_future = 0;
                for (i, resume) in self.resumes.iter().enumerate() {
                    if resume.0 > Instant::now() {
                        break;
                    }
                    first_future = i;

                    if let Some(w) = self.windows.get_mut(&resume.1) {
                        w.update_timer(&mut self.shared, &self.data, el, resume.0)
                    }
                }

                self.resumes.drain(..first_future);
            }
            _ => (),
        }
    }

    fn proxy_wake_up(&mut self, _: &dyn ActiveEventLoop) {
        while let Ok(event) = self.shared.proxy_rx.try_recv() {
            match event {
                ProxyAction::Close(window_id) => {
                    let mut parent_id = window_id;
                    if let Some(id) = self.popups.get(&window_id) {
                        parent_id = *id;
                    }
                    if let Some(window) = self.windows.get_mut(&parent_id) {
                        window.send_close(window_id);
                    }
                }
                ProxyAction::Exit => {
                    for (popup, parent) in self.popups.iter() {
                        if let Some(window) = self.windows.get_mut(parent) {
                            window.send_close(*popup);
                        }
                    }
                    for (id, window) in self.windows.iter_mut() {
                        window.send_close(*id);
                    }
                }
                ProxyAction::Message(msg) => {
                    // Message is pushed in self.about_to_wait()
                    self.shared.messages.push_erased(msg.into_erased());
                }
                #[cfg(feature = "accesskit")]
                ProxyAction::AccessKit(window_id, event) => {
                    if let Some(id) = self.id_map.get(&window_id)
                        && let Some(window) = self.windows.get_mut(id)
                    {
                        window.accesskit_event(&mut self.shared, &self.data, event);
                    }
                }
            }
        }
    }

    fn resumed(&mut self, _: &dyn ActiveEventLoop) {
        if self.suspended {
            self.data.resumed();
            self.suspended = false;
        }
    }

    fn can_create_surfaces(&mut self, el: &dyn ActiveEventLoop) {
        if self.suspended {
            self.resumed(el);
        }

        for window in self.windows.values_mut() {
            match window.create_surfaces(&mut self.shared, &self.data, el, None) {
                Ok(winit_id) => {
                    self.id_map.insert(winit_id, window.window_id());
                }
                Err(e) => {
                    log::error!("Unable to create window: {e}");
                }
            }
        }
    }

    fn window_event(
        &mut self,
        el: &dyn ActiveEventLoop,
        window_id: ww::WindowId,
        event: winit::event::WindowEvent,
    ) {
        let Some(window_id) = self.id_map.get(&window_id).cloned() else {
            return;
        };
        let mut parent_id = window_id;
        if let Some(id) = self.popups.get(&window_id) {
            parent_id = *id;
        }

        if let Some(window) = self.windows.get_mut(&parent_id)
            && window.handle_event(&mut self.shared, &self.data, el, event)
        {
            el.set_control_flow(ControlFlow::Poll);
        }
    }

    fn about_to_wait(&mut self, el: &dyn ActiveEventLoop) {
        self.flush_pending(el);

        // Distribute inter-window messages.
        // NOTE: sending of these messages will be delayed until the next call to flush_pending.
        self.shared.redirect_messages_by_type();
        while let Some((id, msg)) = self.shared.send_queue.pop_front() {
            if id.is_valid()
                && let Some(mut window_id) = id.window_id()
            {
                if let Some(win_id) = self.popups.get(&window_id) {
                    window_id = *win_id;
                }
                if let Some(window) = self.windows.get_mut(&window_id) {
                    window.send_erased(id, msg);
                }
            } else {
                if cfg!(debug_assertions) && id.is_valid() {
                    log::debug!("send queue: window not found for {id}");
                }
                self.shared.messages.push_erased(msg);
            }
        }
        self.shared.handle_messages(&mut self.data);

        self.resumes.sort_by_key(|item| item.0);

        if self.windows.is_empty() {
            if !self.suspended {
                self.destroy_surfaces(el);
            }
            el.exit();
        } else if matches!(el.control_flow(), ControlFlow::Poll) {
        } else if !self.shared.pending.is_empty() {
            // New pending events: do not handle immediately (which could
            // live-lock the loop), but also do not sleep.
            el.set_control_flow(ControlFlow::Poll);
        } else if let Some((instant, _)) = self.resumes.first() {
            el.set_control_flow(ControlFlow::WaitUntil(*instant));
        } else {
            el.set_control_flow(ControlFlow::Wait);
        };
    }

    fn suspended(&mut self, el: &dyn ActiveEventLoop) {
        if !self.suspended {
            self.popups.clear(); // we assume that window.suspend closes popups
            self.windows
                .retain(|_, window| window.suspend(&mut self.shared, &self.data, el).is_none());
            self.data.suspended();
            self.shared.suspended();
            self.suspended = true;
        }
    }

    fn destroy_surfaces(&mut self, el: &dyn ActiveEventLoop) {
        if !self.suspended {
            self.suspended(el);
        }

        for window in self.windows.values_mut() {
            window.destroy_surfaces();
        }
    }

    fn memory_warning(&mut self, _: &dyn ActiveEventLoop) {
        self.data.memory_warning();
    }
}

impl<A: AppData, G: GraphicsInstance, T: Theme<G::Shared>> Loop<A, G, T> {
    pub(super) fn new(
        mut windows: Vec<Box<Window<A, G>>>,
        shared: Shared<A, G, T>,
        data: A,
    ) -> Self {
        Loop {
            suspended: true,
            windows: windows.drain(..).map(|w| (w.window_id(), w)).collect(),
            popups: Default::default(),
            id_map: Default::default(),
            shared,
            data,
            resumes: vec![],
        }
    }

    fn add_window(
        &mut self,
        el: &dyn ActiveEventLoop,
        id: WindowId,
        mut window: Box<Window<A, G>>,
    ) {
        log::debug!("Pending: adding {}", window.widget.identify());
        if !self.suspended {
            // NOTE: do not support popup windows as parents for real windows
            let modal_parent = window
                .widget
                .properties()
                .modal_parent()
                .and_then(|id| self.windows.get(&id).and_then(|w| w.winit_window()));
            match window.create_surfaces(&mut self.shared, &self.data, el, modal_parent) {
                Ok(winit_id) => {
                    self.id_map.insert(winit_id, id);
                }
                Err(e) => {
                    log::error!("Unable to create window: {e}");
                }
            }
        }
        self.windows.insert(id, window);
    }

    fn flush_pending(&mut self, el: &dyn ActiveEventLoop) {
        let mut close_all = false;
        let mut any_closed = false;
        while let Some(pending) = self.shared.pending.pop_front() {
            match pending {
                Pending::UpdateAll => {
                    for window in self.windows.values_mut() {
                        window.update(&self.data);
                    }
                }
                Pending::UpdateWindow(id) => {
                    let mut parent = id;
                    if let Some(p) = self.popups.get(&id) {
                        parent = *p;
                    }
                    if let Some(window) = self.windows.get_mut(&parent) {
                        window.update(&self.data);
                    }
                }
                Pending::ConfigUpdate(action) => {
                    for window in self.windows.values_mut() {
                        window.config_update(&mut self.shared, &self.data, action);
                    }
                }
                Pending::ShowTooltip(id, text) => {
                    if let Some(win_id) = id.window_id()
                        && let Some(window) = self.windows.get_mut(&win_id)
                    {
                        window.show_tooltip(&mut self.shared, el, id, text);
                    }
                }
                Pending::AddPopup(parent_id, id, popup) => {
                    log::debug!("Pending: adding overlay");
                    // TODO: support pop-ups as a special window, where available
                    // NOTE: parent_id is a window identifier (unless we change the RunnerT impl)
                    self.windows
                        .get_mut(&parent_id)
                        .unwrap()
                        .add_or_update_popup(el, &self.data, id, popup);
                    self.popups.insert(id, parent_id);
                }
                Pending::RepositionPopup(id, popup) => {
                    if let Some(parent_id) = self.popups.get(&id) {
                        self.windows
                            .get_mut(parent_id)
                            .unwrap()
                            .add_or_update_popup(el, &self.data, id, popup);
                    }
                }
                Pending::AddWindow {
                    id,
                    widget,
                    title,
                    properties,
                } => self.add_window(
                    el,
                    id,
                    Window::new_boxed(
                        self.shared.config.clone(),
                        self.shared.platform,
                        id,
                        widget,
                        title,
                        properties,
                    ),
                ),
                Pending::CloseWindow(target) => {
                    let mut win_id = target;
                    if let Some(id) = self.popups.remove(&target) {
                        win_id = id;
                    }
                    if let Some(window) = self.windows.get_mut(&win_id) {
                        window.send_close(target);
                    }
                    any_closed = true;
                }
                Pending::Exit => close_all = true,
            }
        }

        self.resumes.clear();
        self.windows.retain(|window_id, window| {
            let (opt_close, resume) = window.flush_pending(&mut self.shared, &self.data, el);
            if let Some(instant) = resume {
                self.resumes.push((instant, *window_id));
            }

            if close_all || opt_close.is_some() {
                window.suspend(&mut self.shared, &self.data, el);

                // Call flush_pending again since suspend may queue messages.
                // We don't care about the returned WindowActions or resume times since
                // the window is being destroyed.
                let _ = window.flush_pending(&mut self.shared, &self.data, el);

                self.id_map.retain(|_, v| v != window_id);
                false
            } else {
                true
            }
        });

        if !close_all && any_closed {
            let mut max_id = 0;
            for id in self.windows.keys().chain(self.popups.keys()) {
                max_id = max_id.max(id.get());
            }
            self.shared.window_id_factory.reset_to(max_id);
        }
    }
}
