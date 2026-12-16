// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Theme configuration

use crate::ConfigAction;
use crate::theme::palette::Srgb as Palette;
use std::collections::BTreeMap;
use std::time::Duration;

/// A message which may be used to update [`ThemeConfig`]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum ThemeConfigMsg {
    /// Switches to the named theme, if found
    ///
    /// Note: theme switching requires use of [`MultiTheme`](crate::theme::MultiTheme)!
    SwitchTheme(String),
    /// Switches the active color palette to the named color scheme, if found
    SwitchScheme(String),
    /// Adds or updates a color scheme. Does not change the active palette.
    AddScheme(String, Palette),
    /// Removes a color scheme
    RemoveScheme(String),
    /// Set the text cursor blink rate (ms)
    CursorBlinkRate(u32),
    /// Set the fade duration (ms)
    FadeDurationMs(u32),
}

/// Event handling configuration
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ThemeConfig {
    /// The theme to use (used by `MultiTheme`)
    #[cfg_attr(feature = "serde", serde(default))]
    pub active_theme: String,

    /// The colour scheme to use
    #[cfg_attr(feature = "serde", serde(default = "defaults::default_scheme"))]
    pub active_scheme: String,

    /// All colour schemes
    /// TODO: possibly we should not save default schemes and merge when
    /// loading (perhaps via a `PartialConfig` type).
    #[cfg_attr(feature = "serde", serde(default = "defaults::color_schemes"))]
    pub color_schemes: BTreeMap<String, Palette>,

    /// Text cursor blink rate: delay between switching states
    #[cfg_attr(feature = "serde", serde(default = "defaults::cursor_blink_rate_ms"))]
    pub cursor_blink_rate_ms: u32,

    /// Transition duration used in animations
    #[cfg_attr(feature = "serde", serde(default = "defaults::transition_fade_ms"))]
    pub transition_fade_ms: u32,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        ThemeConfig {
            active_theme: "".to_string(),
            active_scheme: defaults::default_scheme(),
            color_schemes: defaults::color_schemes(),
            cursor_blink_rate_ms: defaults::cursor_blink_rate_ms(),
            transition_fade_ms: defaults::transition_fade_ms(),
        }
    }
}

impl ThemeConfig {
    pub(super) fn change_config(&mut self, msg: ThemeConfigMsg) -> ConfigAction {
        match msg {
            ThemeConfigMsg::SwitchTheme(name) => self.switch_theme(name),
            ThemeConfigMsg::SwitchScheme(name) => self.switch_scheme(name),
            ThemeConfigMsg::AddScheme(name, palette) => self.add_scheme(name, palette),
            ThemeConfigMsg::RemoveScheme(name) => {
                self.remove_scheme(&name);
                ConfigAction::empty()
            }
            ThemeConfigMsg::CursorBlinkRate(dur) => {
                self.cursor_blink_rate_ms = dur;
                ConfigAction::ANIMATION
            }
            ThemeConfigMsg::FadeDurationMs(dur) => {
                self.transition_fade_ms = dur;
                ConfigAction::ANIMATION
            }
        }
    }
}

impl ThemeConfig {
    /// Switches to the named theme, if found
    ///
    /// Note: theme switching requires use of [`MultiTheme`](crate::theme::MultiTheme)!
    pub fn switch_theme(&mut self, theme: impl ToString) -> ConfigAction {
        let theme = theme.to_string();
        if self.active_theme == theme {
            ConfigAction::empty()
        } else {
            self.active_theme = theme;
            ConfigAction::THEME_SWITCH
        }
    }

    /// Get the name of the active colour scheme
    #[inline]
    pub fn active_scheme(&self) -> &str {
        &self.active_scheme
    }

    /// Set the active colour scheme by name, if found
    ///
    /// Does nothing if the named scheme is not found.
    pub fn switch_scheme(&mut self, scheme: impl ToString) -> ConfigAction {
        let scheme = scheme.to_string();
        if self.color_schemes.keys().any(|k| *k == scheme) {
            self.active_scheme = scheme.to_string();
            ConfigAction::PALETTE
        } else {
            ConfigAction::empty()
        }
    }

    /// Iterate over all colour schemes
    #[inline]
    pub fn iter_schemes(&self) -> impl Iterator<Item = (&str, &Palette)> {
        self.color_schemes.iter().map(|(s, t)| (s.as_str(), t))
    }

    /// Get a colour scheme's palette
    #[inline]
    pub fn get_palette(&self, scheme: &str) -> Option<&Palette> {
        self.color_schemes.get(scheme)
    }

    /// Get the palette of the active color scheme
    #[inline]
    pub fn get_active_palette(&self) -> &Palette {
        // This *should* always resolve to something; use Palette::LIGHT in case of error
        self.color_schemes
            .get(&self.active_scheme)
            .unwrap_or(&Palette::LIGHT)
    }

    /// Add or update a colour scheme
    ///
    /// Replaces any existing scheme with the same name.
    pub fn add_scheme(&mut self, scheme: impl ToString, palette: Palette) -> ConfigAction {
        let scheme = scheme.to_string();
        let action = if scheme == self.active_scheme {
            ConfigAction::PALETTE
        } else {
            ConfigAction::empty()
        };

        self.color_schemes.insert(scheme, palette);
        action
    }

    /// Remove a colour scheme
    ///
    /// This method will never remove the [active scheme](Self::active_scheme).
    pub fn remove_scheme(&mut self, scheme: &str) {
        if scheme != self.active_scheme {
            self.color_schemes.remove(scheme);
        }
    }

    /// Get the cursor blink rate (delay)
    #[inline]
    pub fn cursor_blink_rate(&self) -> Duration {
        Duration::from_millis(self.cursor_blink_rate_ms as u64)
    }

    /// Get the fade duration used in transition animations
    #[inline]
    pub fn transition_fade_duration(&self) -> Duration {
        Duration::from_millis(self.transition_fade_ms as u64)
    }
}

mod defaults {
    use super::*;

    pub fn default_scheme() -> String {
        "light".to_string()
    }

    pub fn color_schemes() -> BTreeMap<String, Palette> {
        let mut schemes = BTreeMap::new();
        schemes.insert("light".to_string(), Palette::LIGHT);
        schemes.insert("dark".to_string(), Palette::DARK);
        schemes.insert("blue".to_string(), Palette::BLUE);
        schemes
    }

    pub fn cursor_blink_rate_ms() -> u32 {
        600
    }

    pub fn transition_fade_ms() -> u32 {
        150
    }
}
