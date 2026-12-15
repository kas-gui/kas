// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Configuration options

use super::Config;
use std::cell::RefCell;
#[cfg(feature = "toml")] use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Configuration read/write/format errors
#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("read error")]
    IoError(#[from] std::io::Error),

    #[error("parse error")]
    Parse(Box<dyn std::error::Error>),
}

/// A factory able to source and (optionally) save [`Config`]
pub trait ConfigFactory: Sized {
    /// Construct a [`Config`] object
    ///
    /// This method may construct a default object and/or read configuration
    /// data from an external source.
    ///
    /// Returning an [`Error`] here will prevent startup of the UI. As such,
    /// it is often preferable to return a warning and return default
    /// configuration data.
    fn make(&mut self) -> Result<Rc<RefCell<Config>>, Error>;

    /// Convert `Self` into a configuration-writer
    ///
    /// This method (if implemented) converts the `ConfigFactory` into a writer
    /// able to save configuration data. This writer is normally called as the
    /// application is being moved into the background or closed, but only if
    /// configuration has changed.
    fn into_writer(self) -> Option<Box<dyn FnMut(&Config)>> {
        None
    }
}

/// Always use default [`Config`]
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DefaultFactory;

impl ConfigFactory for DefaultFactory {
    fn make(&mut self) -> Result<Rc<RefCell<Config>>, Error> {
        Ok(Rc::new(RefCell::new(Config::default())))
    }
}

/// Config mode
///
/// The mode defaults to [`Self::ReadWrite`].
#[cfg(feature = "toml")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConfigMode {
    /// Read-only mode
    Read,
    /// Read-write mode
    ///
    /// Dirty (i.e. changed) configuration will be written out on exit.
    #[default]
    ReadWrite,
    /// Missing configuration files will be written with full default values on start-up.
    WriteDefault,
}

/// Read and write config from disk
///
/// The default-constructed instance is [`Self::new(ConfigMode::ReadWrite)`](Self::new).
#[cfg(feature = "toml")]
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ReadWriteFactory {
    path: PathBuf,
    mode: ConfigMode,
    loaded: bool,
    fail_on_error: bool,
}

#[cfg(feature = "toml")]
impl ReadWriteFactory {
    /// Construct, using the given `mode`
    ///
    /// Uses a platform-specific configuration path.
    pub fn new(mode: ConfigMode) -> Self {
        ReadWriteFactory {
            path: PathBuf::new(),
            mode,
            loaded: false,
            fail_on_error: false,
        }
    }

    /// Construct with a given path (instead of using a platform-specific path)
    pub fn new_with_path(path: PathBuf, mode: ConfigMode) -> Self {
        ReadWriteFactory {
            path,
            mode,
            loaded: true,
            fail_on_error: false,
        }
    }

    /// Fail immediately in case of read error
    ///
    /// By default, [`Config::default`] will be returned on read error.
    pub fn fail_on_error(mut self) -> Self {
        self.fail_on_error = true;
        self
    }

    /// Construct a new instance, reading from environment variables
    ///
    /// The following environment variables are read, in case-insensitive mode.
    ///
    /// # Config files
    ///
    /// WARNING: file formats are not stable and may not be compatible across
    /// KAS versions (aside from patch versions)!
    ///
    /// The `KAS_CONFIG_DIR` variable, if given, provides a path to the KAS
    /// config directory. This factory will attempt to read and/or write
    /// `config.toml` from this directory according to `KAS_CONFIG_MODE`.
    /// If `KAS_CONFIG_DIR` is not specified, a platform-default path is used:
    ///
    /// -   Linux: `$XDG_CONFIG_HOME/kas` or `$HOME/.config/kas`
    /// -   macOS: `$HOME/Library/Application Support/Kas`
    /// -   Windows: `{FOLDERID_RoamingAppData}\Kas\config`
    ///
    /// The `KAS_CONFIG_MODE` variable determines the read/write mode:
    ///
    /// -   `Read`: read-only
    /// -   `ReadWrite`: read on start-up, write dirty configuration on exit/suspend
    /// -   `WriteDefault`: if configuration files are not found, write out
    ///     platform-default options on start-up; otherwise, this acts like `ReadWrite`
    ///
    /// If `KAS_CONFIG_FAIL_ON_ERROR` is true, config read errors are fatal.
    /// Otherwise default configuration will be used on read error.
    pub fn from_env() -> Self {
        use std::env::{var, var_os};

        let mut path = PathBuf::new();
        let mut mode = ConfigMode::ReadWrite;
        let mut loaded = false;
        let mut fail_on_error = false;

        if let Some(v) = var_os("KAS_CONFIG_DIR") {
            path = v.into();
            path.push("config.toml");
            loaded = true;
        }

        if let Ok(mut v) = var("KAS_CONFIG_MODE") {
            v.make_ascii_uppercase();
            mode = match v.as_str() {
                "READ" => ConfigMode::Read,
                "READWRITE" => ConfigMode::ReadWrite,
                "WRITEDEFAULT" => ConfigMode::WriteDefault,
                other => {
                    log::error!("from_env: bad var KAS_CONFIG_MODE={other}");
                    log::error!("from_env: supported config modes: Read, ReadWrite, WriteDefault");
                    mode
                }
            };
        }

        if let Ok(v) = var("KAS_CONFIG_FAIL_ON_ERROR") {
            fail_on_error = match v.parse() {
                Ok(b) => b,
                _ => {
                    log::error!("from_env: bad var KAS_CONFIG_FAIL_ON_ERROR={v}");
                    true
                }
            };
        }

        ReadWriteFactory {
            path,
            mode,
            loaded,
            fail_on_error,
        }
    }
}

#[cfg(feature = "toml")]
impl ConfigFactory for ReadWriteFactory {
    fn make(&mut self) -> Result<Rc<RefCell<Config>>, Error> {
        if !self.loaded {
            if let Some(dirs) = directories::ProjectDirs::from("", "", "Kas") {
                self.path = dirs.config_dir().join("config.toml");
            };
            self.loaded = true;
        }

        if !self.path.as_os_str().is_empty() {
            match std::fs::read_to_string(&self.path) {
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
                Err(err) if self.fail_on_error => return Err(err.into()),
                Err(err) => {
                    log::warn!("Failed to read file: {err}");
                    log::warn!("Path: {}", self.path.display());
                    self.mode = ConfigMode::Read; // disable writing
                }
                Ok(content) => match toml::from_str(&content) {
                    Ok(config) => {
                        if self.mode != ConfigMode::Read
                            && let Ok(meta) = std::fs::metadata(&self.path)
                            && meta.permissions().readonly()
                        {
                            log::warn!("Config is read-only: {}", self.path.display());
                            self.mode = ConfigMode::Read;
                        }

                        return Ok(Rc::new(RefCell::new(config)));
                    }
                    Err(err) if self.fail_on_error => return Err(Error::Parse(Box::new(err))),
                    Err(err) => {
                        log::warn!("Failed to read file: {err}");
                        log::warn!("Path: {}", self.path.display());
                        self.mode = ConfigMode::Read; // disable writing
                    }
                },
            }
        }

        let config = Config::default();
        if self.mode == ConfigMode::WriteDefault {
            write_toml(&self.path, &config);
        }

        Ok(Rc::new(RefCell::new(config)))
    }

    fn into_writer(self) -> Option<Box<dyn FnMut(&Config)>> {
        if self.path.as_os_str().is_empty() || self.mode == ConfigMode::Read {
            return None;
        }

        let path = self.path;
        Some(Box::new(move |config| write_toml(&path, config)))
    }
}

/// A selected [`ConfigFactory`] implementation
///
/// This is a newtype over an implementation of [`ConfigFactory`], dependent on
/// feature flags. Currently, this uses:
///
/// -   `cfg(feature = "toml")`: `ReadWriteFactory::from_env()`
/// -   Otherwise: [`DefaultFactory::default()`]
#[cfg(not(feature = "toml"))]
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct AutoFactory(DefaultFactory);

/// A selected [`ConfigFactory`] implementation
///
/// This is a newtype over an implementation of [`ConfigFactory`], dependent on
/// feature flags. Currently, this uses:
///
/// -   `cfg(feature = "toml")`: [`ReadWriteFactory::from_env()`]
/// -   Otherwise: [`DefaultFactory::default()`]
#[cfg(feature = "toml")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AutoFactory(ReadWriteFactory);

#[cfg(feature = "toml")]
impl Default for AutoFactory {
    fn default() -> Self {
        AutoFactory(ReadWriteFactory::from_env())
    }
}

impl ConfigFactory for AutoFactory {
    #[inline]
    fn make(&mut self) -> Result<Rc<RefCell<Config>>, Error> {
        self.0.make()
    }

    #[inline]
    fn into_writer(self) -> Option<Box<dyn FnMut(&Config)>> {
        self.0.into_writer()
    }
}

#[cfg(feature = "toml")]
fn write_toml(path: &Path, config: &Config) {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        log::warn!("Failed to create directory: {err}");
        log::warn!("Path: {}", path.display());
        return;
    }

    match toml::to_string(config) {
        Err(err) => log::warn!("Failed to serialize Config: {err}"),
        Ok(content) => match std::fs::write(path, &content) {
            Err(err) => {
                log::warn!("Failed to write config: {err}");
                log::warn!("Path: {}", path.display());
            }
            Ok(()) => log::info!("Config written: {}", path.display()),
        },
    }
}
