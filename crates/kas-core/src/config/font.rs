// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Font configuration

use crate::ConfigAction;
use crate::theme::TextClass;
use kas_text::fonts::{
    FamilyName, FamilySelector, FamilySet, FontSelector, FontSize, FontStyle, FontWeight,
    FontWidth, GenericFamily, PxSize, Resolver, Size, library,
};
use std::collections::{BTreeMap, btree_map};

/// A message which may be used to update [`FontConfig`]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum FontConfigMsg {
    /// Standard font size
    Size(PxSize),
}

/// Font class properties
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FontClass {
    /// Font size
    ///
    /// If unspecified, the base font size is used.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub size: FontSize,
    /// Font family
    ///
    /// If unspecified, [`GenericFamily::SystemUi`] is used.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "defaults::empty_set",
            skip_serializing_if = "FamilySet::is_empty"
        )
    )]
    pub families: FamilySet,
    /// Font weight
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub weight: FontWeight,
    /// Font width
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub width: FontWidth,
    /// Font style
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub style: FontStyle,
}

impl Default for FontClass {
    fn default() -> Self {
        FontClass {
            size: Default::default(),
            families: FamilySet::EMPTY,
            weight: Default::default(),
            width: Default::default(),
            style: Default::default(),
        }
    }
}

impl From<FontSize> for FontClass {
    fn from(size: FontSize) -> Self {
        FontClass {
            size,
            ..Default::default()
        }
    }
}

impl From<PxSize> for FontClass {
    fn from(size: PxSize) -> Self {
        FontClass {
            size: size.into(),
            ..Default::default()
        }
    }
}

impl From<FamilySet> for FontClass {
    fn from(families: FamilySet) -> Self {
        FontClass {
            families,
            ..Default::default()
        }
    }
}

impl From<FamilyName> for FontClass {
    fn from(name: FamilyName) -> Self {
        FontClass {
            families: name.into(),
            ..Default::default()
        }
    }
}

impl From<FontWeight> for FontClass {
    fn from(weight: FontWeight) -> Self {
        FontClass {
            weight,
            ..Default::default()
        }
    }
}

impl From<FontWidth> for FontClass {
    fn from(width: FontWidth) -> Self {
        FontClass {
            width,
            ..Default::default()
        }
    }
}

impl From<FontStyle> for FontClass {
    fn from(style: FontStyle) -> Self {
        FontClass {
            style,
            ..Default::default()
        }
    }
}

impl FontClass {
    fn as_selector(&self, resolver: &mut Resolver) -> FontSelector {
        let family = if self.families.is_empty() {
            FamilySelector::SYSTEM_UI
        } else {
            self.families.resolve_as_selector(resolver)
        };

        FontSelector {
            family,
            weight: self.weight,
            width: self.width,
            style: self.style,
        }
    }
}

/// Font configuration
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FontConfig {
    /// Base font size, in units of pixels-per-Em
    #[cfg_attr(feature = "serde", serde(default = "defaults::size"))]
    size: PxSize,

    /// Font classes
    #[cfg_attr(feature = "serde", serde(default = "defaults::classes"))]
    classes: BTreeMap<TextClass, FontClass>,

    /// Compiled font selectors
    #[cfg_attr(feature = "serde", serde(skip))]
    fonts: BTreeMap<TextClass, FontSelector>,

    /// Text glyph rastering settings
    ///
    /// Changing this at run-time is not currently supported.
    #[cfg_attr(feature = "serde", serde(default))]
    raster: RasterConfig,
}

impl Default for FontConfig {
    fn default() -> Self {
        FontConfig {
            size: defaults::size(),
            classes: defaults::classes(),
            fonts: Default::default(),
            raster: Default::default(),
        }
    }
}

/// Sub-pixel font rendering control
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SubpixelMode {
    /// No sub-pixel rendering
    ///
    /// This is the default because it is the simplest, always supported and never wrong.
    #[default]
    None,
    /// Horizontal RGB sub-pixels
    ///
    /// This is the most common LCD display type.
    HorizontalRGB,
}

impl SubpixelMode {
    /// Returns true if any subpixel rendering mode is enabled
    pub fn any_subpixel(self) -> bool {
        self != SubpixelMode::None
    }
}

/// Font raster settings
///
/// These are not used by the theme, but passed through to the rendering
/// backend.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RasterConfig {
    //// Raster mode/engine (backend dependent)
    ////
    /// The `mode` parameter selects rendering mode (though depending on crate
    /// features, not all options will be available). The default mode is `4`.
    /// In case the crate is built without the required `fontdue` or `swash`
    /// feature, the rasterer falls back to mode `0`.
    ///
    /// -   `mode == 0`: use `ab_glyph` for rastering
    /// -   `mode == 1`: use `ab_glyph` and align glyphs to side bearings
    /// -   `mode == 2`: deprecated
    /// -   `mode == 3`: use `swash` for rastering
    /// -   `mode == 4`: use `swash` for rastering with hinting
    #[cfg_attr(feature = "serde", serde(default = "defaults::mode"))]
    pub mode: u8,
    /// Subpixel positioning threshold
    ///
    /// Text with height `h` less than this threshold will use sub-pixel
    /// positioning (see below), which should make letter spacing more
    /// accurate for small fonts.
    ///
    /// Units: physical pixels per Em ("dpem"). Default value: 18.
    #[cfg_attr(feature = "serde", serde(default = "defaults::subpixel_threshold"))]
    pub subpixel_threshold: u8,
    /// Subpixel steps (horizontal)
    ///
    /// The number of sub-pixel positioning steps to use on the x-axis for
    /// horizontal text (when enabled; see [`Self::subpixel_threshold`]).
    ///
    /// Minimum: 1 (no sub-pixel positioning). Maximum: 16. Default: 3.
    #[cfg_attr(feature = "serde", serde(default = "defaults::subpixel_x_steps"))]
    pub subpixel_x_steps: u8,
    /// Subpixel rendering mode
    pub subpixel_mode: SubpixelMode,
}

impl Default for RasterConfig {
    fn default() -> Self {
        RasterConfig {
            mode: defaults::mode(),
            subpixel_threshold: defaults::subpixel_threshold(),
            subpixel_x_steps: defaults::subpixel_x_steps(),
            subpixel_mode: Default::default(),
        }
    }
}

/// Getters
impl FontConfig {
    /// Get the base font size
    #[inline]
    pub fn base_size(&self) -> PxSize {
        self.size
    }

    /// Get the font size for the given class
    #[inline]
    pub fn font_size(&self, class: TextClass) -> PxSize {
        self.classes
            .get(&class)
            .map(|desc| desc.size.as_px(self.size))
            .unwrap_or(self.size)
    }

    /// Get the (class, size) map for non-default font sizes
    pub(crate) fn non_default_size(
        &self,
        scale_factor: f32,
    ) -> impl Iterator<Item = (TextClass, Size)> {
        self.classes.iter().filter_map(move |(class, desc)| {
            (desc.size != FontSize::default())
                .then_some((*class, desc.size.scale_by(self.size, scale_factor)))
        })
    }

    /// Get a [`FontSelector`] for `class`
    #[inline]
    pub fn get_font_selector(&self, class: TextClass) -> FontSelector {
        self.fonts.get(&class).cloned().unwrap_or_default()
    }
}

/// Setters
impl FontConfig {
    /// Set standard font size
    pub fn set_size(&mut self, size: PxSize) -> ConfigAction {
        if self.size != size {
            self.size = size;
            ConfigAction::THEME_DATA
        } else {
            ConfigAction::empty()
        }
    }

    /// Add a new font class
    ///
    /// If an existing specification of `class` is found then `spec` is ignored.
    /// This allows user preferences loaded from configuration files to persist.
    pub fn add_class(&mut self, class: TextClass, spec: FontClass) -> ConfigAction {
        match self.classes.entry(class) {
            btree_map::Entry::Vacant(entry) => entry.insert(spec),
            _ => return ConfigAction::empty(),
        };

        if self.fonts.is_empty() {
            ConfigAction::empty()
        } else {
            self.init();
            ConfigAction::THEME_DATA
        }
    }

    /// Replace a font class
    ///
    /// Unlike [`Self::add_class`], this method will replace existing class
    /// specifications. **This is a temporary interface** which should not be
    /// used when configuration changes may be saved to standard paths.
    pub fn override_class(&mut self, class: TextClass, spec: FontClass) -> ConfigAction {
        if self.classes.insert(class, spec).is_some() {
            self.init();
            ConfigAction::THEME_DATA
        } else {
            ConfigAction::empty()
        }
    }
}

/// Other functions
impl FontConfig {
    /// Apply config effects which only happen on startup
    pub(super) fn init(&mut self) {
        let mut resolver = library().resolver();
        self.fonts = self
            .classes
            .iter()
            .map(|(k, v)| (*k, v.as_selector(&mut resolver)))
            .collect();
    }

    /// Get raster config
    #[inline]
    pub fn raster(&self) -> &RasterConfig {
        &self.raster
    }
}

#[cfg(feature = "serde")]
fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

mod defaults {
    use super::*;

    pub fn size() -> PxSize {
        PxSize::from_px(16.0)
    }

    #[cfg(feature = "serde")]
    pub fn empty_set() -> FamilySet {
        FamilySet::EMPTY
    }

    pub fn classes() -> BTreeMap<TextClass, FontClass> {
        let list = [
            (TextClass::Standard, FontClass::default()),
            (TextClass::Small, FontClass {
                size: FontSize::Relative(0.8),
                ..FontClass::default()
            }),
            (TextClass::Serif, FontClass {
                families: GenericFamily::Serif.into(),
                ..FontClass::default()
            }),
            (TextClass::SansSerif, FontClass {
                families: GenericFamily::SansSerif.into(),
                ..FontClass::default()
            }),
            (TextClass::Monospace, FontClass {
                families: GenericFamily::Monospace.into(),
                ..FontClass::default()
            }),
            (TextClass::FontIcon, FontClass {
                size: FontSize::Relative(2.0),
                ..FontClass::default()
            }),
        ];
        list.into_iter().collect()
    }

    pub fn mode() -> u8 {
        4
    }
    pub fn subpixel_threshold() -> u8 {
        18
    }
    pub fn subpixel_x_steps() -> u8 {
        3
    }
}
