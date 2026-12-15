// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! [`Runner`], platforms and backends
//!
//! Start by constructing a [`Runner`] or its [`Default`](type@Default)
//! type-def (requires a backend be enabled, e.g. "wgpu").

use crate::Widget;
use crate::config::{AutoFactory, Config, ConfigFactory};
use crate::theme::Theme;
use crate::window::{Properties, WindowId};
pub use kas_core::runner::{AppData, ClosedError, Error, Platform, Proxy, ReadMessage, Result};
use kas_core::runner::{PreLaunchState, graphics::GraphicsInstance};
#[allow(unused)]
use kas_core::theme::{FlatTheme, SimpleTheme};
use kas_core::winit::event_loop::{EventLoop, OwnedDisplayHandle};
#[cfg(feature = "wgpu")]
use kas_wgpu::draw::CustomPipeBuilder;
use std::cell::{Ref, RefMut};

#[cfg(not(any(feature = "wgpu", feature = "soft")))]
compile_error!("At least one of the following features must be enabled: wgpu, soft");

pub trait GraphicsBackend {
    type Instance: GraphicsInstance + 'static;

    type DefaultTheme: Theme<<Self::Instance as GraphicsInstance>::Shared> + Default + 'static;

    #[doc(hidden)]
    fn into_instance(self, display: OwnedDisplayHandle) -> Result<Self::Instance>;
}

/// Backend using WGPU
#[cfg(feature = "wgpu")]
#[derive(Debug, Default)]
pub struct WgpuBackend<CB: CustomPipeBuilder = ()> {
    custom: CB,
    options: kas_wgpu::Options,
    read_env_vars: bool,
}
#[cfg(feature = "wgpu")]
impl<CB: CustomPipeBuilder> GraphicsBackend for WgpuBackend<CB> {
    type Instance = kas_wgpu::Instance<CB>;
    type DefaultTheme = FlatTheme;

    fn into_instance(mut self, display: OwnedDisplayHandle) -> Result<Self::Instance> {
        if self.read_env_vars {
            self.options.load_from_env();
        }

        Ok(kas_wgpu::Instance::new(
            self.options,
            self.custom,
            Box::new(display),
        ))
    }
}

/// Backend using software rendering
#[cfg(feature = "soft")]
#[derive(Debug, Default)]
pub struct SoftBackend;
#[cfg(feature = "soft")]
impl GraphicsBackend for SoftBackend {
    type Instance = kas_soft::Instance;
    type DefaultTheme = SimpleTheme;

    fn into_instance(self, display: OwnedDisplayHandle) -> Result<Self::Instance> {
        kas_soft::Instance::new(display).map_err(|err| err.into())
    }
}

/// The default backend
pub struct DefaultBackend;
#[cfg(feature = "wgpu")]
impl GraphicsBackend for DefaultBackend {
    type Instance = kas_wgpu::Instance<()>;
    type DefaultTheme = FlatTheme;

    fn into_instance(self, display: OwnedDisplayHandle) -> Result<Self::Instance> {
        WgpuBackend::<()>::default().into_instance(display)
    }
}
#[cfg(all(not(feature = "wgpu"), feature = "soft"))]
impl GraphicsBackend for DefaultBackend {
    type Instance = kas_soft::Instance;
    type DefaultTheme = SimpleTheme;

    fn into_instance(self, display: OwnedDisplayHandle) -> Result<Self::Instance> {
        SoftBackend.into_instance(display)
    }
}

/// First-stage builder for a [`Runner`]
#[derive(Debug)]
pub struct Builder<B: GraphicsBackend, C: ConfigFactory = AutoFactory> {
    el: EventLoop,
    backend: B,
    cf: C,
}

impl<B: GraphicsBackend> Builder<B> {
    /// Try constructing an instance
    #[inline]
    pub fn new(backend: B) -> Result<Self> {
        Ok(Builder {
            el: EventLoop::new()?,
            backend,
            cf: AutoFactory::default(),
        })
    }
}

#[cfg(feature = "wgpu")]
impl<CB: CustomPipeBuilder, C: ConfigFactory> Builder<WgpuBackend<CB>, C> {
    /// Use a `custom` pipe builder
    #[inline]
    pub fn with_custom_pipe<CB2: CustomPipeBuilder>(
        self,
        custom: CB2,
    ) -> Builder<WgpuBackend<CB2>, C> {
        Builder {
            el: self.el,
            backend: WgpuBackend {
                custom,
                options: self.backend.options,
                read_env_vars: self.backend.read_env_vars,
            },
            cf: self.cf,
        }
    }

    /// Specify the default WGPU options
    ///
    /// These options serve as a default, but may still be replaced by values
    /// read from env vars unless disabled via [`Self::read_env_vars`].
    #[inline]
    pub fn with_wgpu_options(mut self, options: kas_wgpu::Options) -> Self {
        self.backend.options = options;
        self
    }

    /// En/dis-able reading options from environment variables
    ///
    /// Default: `true`. If enabled, options will be read from env vars where
    /// present (see [`kas_wgpu::Options::load_from_env`]).
    #[inline]
    pub fn read_env_vars(mut self, read_env_vars: bool) -> Self {
        self.backend.read_env_vars = read_env_vars;
        self
    }
}

impl<B: GraphicsBackend> Builder<B> {
    /// Use the specified [`ConfigFactory`]
    #[inline]
    pub fn with_config<CF: ConfigFactory>(self, config_factory: CF) -> Builder<B, CF> {
        Builder {
            el: self.el,
            backend: self.backend,
            cf: config_factory,
        }
    }
}

impl<B: GraphicsBackend, C: ConfigFactory> Builder<B, C> {
    /// Build with `data`
    pub fn build<Data: AppData>(self, data: Data) -> Result<Runner<Data, B>> {
        Ok(Runner {
            data,
            graphics: self.backend.into_instance(self.el.owned_display_handle())?,
            state: PreLaunchState::new(self.cf, self.el)?,
            windows: vec![],
        })
    }
}

/// Runner pre-launch state
pub struct Runner<Data: AppData, B: GraphicsBackend = DefaultBackend> {
    data: Data,
    graphics: B::Instance,
    state: PreLaunchState,
    windows: Vec<Box<kas_core::runner::Window<Data, B::Instance>>>,
}

impl Runner<()> {
    /// Construct a builder using the default backend
    #[inline]
    pub fn builder() -> Result<Builder<DefaultBackend>> {
        Builder::new(DefaultBackend)
    }

    /// Construct a builder using the WGPU backend
    #[cfg(feature = "wgpu")]
    #[inline]
    pub fn wgpu() -> Result<Builder<WgpuBackend<()>>> {
        Builder::new(WgpuBackend::default())
    }

    /// Construct a builder using the software backend
    #[cfg(feature = "soft")]
    #[inline]
    pub fn soft() -> Result<Builder<SoftBackend>> {
        Builder::new(SoftBackend)
    }
}

impl<Data: AppData> Runner<Data> {
    /// Construct a new instance with default options and theme
    ///
    /// All user interfaces are expected to provide `data: Data`: widget data
    /// shared across all windows. If not required this may be `()`.
    ///
    /// Configuration is supplied by [`AutoFactory`]. To use a different source
    /// use a [builder pattern](Self::builder).
    #[inline]
    pub fn new(data: Data) -> Result<Self> {
        Runner::builder()?.build(data)
    }
}

impl<Data: AppData, B: GraphicsBackend> Runner<Data, B> {
    /// Access config
    #[inline]
    pub fn config(&self) -> Ref<'_, Config> {
        self.state.config().borrow()
    }

    /// Access config mutably
    #[inline]
    pub fn config_mut(&mut self) -> RefMut<'_, Config> {
        self.state.config().borrow_mut()
    }

    /// Add a window constructed over a `widget`
    pub fn add(
        &mut self,
        widget: impl Widget<Data = Data> + 'static,
        title: impl ToString,
        properties: Properties,
    ) -> WindowId {
        self.add_boxed(Box::new(widget), title.to_string(), properties)
    }

    /// Add a window over a boxed `widget`
    pub fn add_boxed(
        &mut self,
        widget: Box<dyn Widget<Data = Data>>,
        title: String,
        properties: Properties,
    ) -> WindowId {
        let id = self.state.next_window_id();
        let win = kas_core::runner::Window::new_boxed(
            self.state.config().clone(),
            self.state.platform(),
            id,
            widget,
            title,
            properties,
        );
        self.windows.push(win);
        id
    }

    /// Add a window over a `widget`, inline
    #[inline]
    pub fn with(
        mut self,
        widget: impl Widget<Data = Data> + 'static,
        title: impl ToString,
        properties: Properties,
    ) -> Self {
        let _ = self.add(widget, title, properties);
        self
    }

    /// Add a window over a boxed `widget`, inline
    #[inline]
    pub fn with_boxed(
        mut self,
        widget: Box<dyn Widget<Data = Data>>,
        title: impl ToString,
        properties: Properties,
    ) -> Self {
        let _ = self.add_boxed(widget, title.to_string(), properties);
        self
    }

    /// Create a proxy which can be used to update the UI from another thread
    pub fn create_proxy(&self) -> Proxy {
        self.state.create_proxy()
    }

    /// Run the main loop with the default theme.
    #[inline]
    pub fn run(self) -> Result<()> {
        self.run_with(<B as GraphicsBackend>::DefaultTheme::default())
    }

    /// Run the main loop with the given theme.
    #[inline]
    pub fn run_with<T>(self, mut theme: T) -> Result<()>
    where
        T: Theme<<B::Instance as GraphicsInstance>::Shared> + 'static,
    {
        theme.configure(self.state.config(), kas_core::ConfigAction::all());

        self.state
            .run(self.data, self.graphics, theme, self.windows)
    }
}
