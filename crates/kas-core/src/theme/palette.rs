// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Standard theme colors
//!
//! It is suggested to rename the 'palette' item used on import:
//! ```ignore
//! use kas::theme::palette::Srgb as Palette;
//! ```

use crate::Id;
use crate::draw::color::{Rgba, Rgba8Srgb};
use crate::event::EventState;

bitflags::bitflags! {
    /// Input and highlighting state of a widget
    ///
    /// This is mostly an implementation detail used to control the appearance
    /// of theme-drawn elements.
    #[derive(Copy, Clone, Default)]
    pub struct InputState: u8 {
        /// Disabled widgets are not responsive to input and usually drawn in grey.
        ///
        /// All other states should be ignored when disabled.
        const DISABLED = 1 << 0;
        /// True if the mouse is over this element
        const UNDER_MOUSE = 1 << 2;
        /// Elements such as buttons, handles and menu entries may be depressed
        /// (visually pushed) by a click or touch event or an access key.
        /// This is often visualised by a darker colour and/or by offsetting
        /// graphics. Depressed items typically ignore the `UNDER_MOUSE` state.
        const DEPRESS = 1 << 3;
        /// Keyboard navigation of UIs moves a "focus" from widget to widget.
        const NAV_FOCUS = 1 << 4;
        /// "Input focus" implies this widget is ready to receive text input
        /// (e.g. typing into an input field or a virtual keyboard).
        const INPUT_FOCUS = 1 << 5;
        /// "Selection focus" allows things such as text to be selected. Selection
        /// focus implies that the widget also has character focus.
        const SEL_FOCUS = 1 << 6;
    }
}

impl InputState {
    /// Construct, setting all components
    pub fn new_all(ev: &EventState, id: &Id) -> Self {
        let mut state = Self::new_except_depress(ev, id);
        if ev.is_depressed(id) {
            state |= InputState::DEPRESS;
        }
        state
    }

    /// Construct, setting all but depress status
    pub fn new_except_depress(ev: &EventState, id: &Id) -> Self {
        let mut state = InputState::empty();
        if ev.is_disabled(id) {
            state |= InputState::DISABLED;
        }
        if ev.is_under_mouse(id) {
            state |= InputState::UNDER_MOUSE;
        }
        if ev.has_nav_focus(id) {
            state |= InputState::NAV_FOCUS;
        }
        match ev.has_input_focus(id) {
            None => (),
            Some(false) => state |= InputState::SEL_FOCUS,
            Some(true) => state |= InputState::SEL_FOCUS | InputState::INPUT_FOCUS,
        }
        state
    }

    /// Construct as [`Self::new_all`], but also set [`InputState::UNDER_MOUSE`]
    /// if `id2` is under the mouse pointer.
    pub fn new2(ev: &EventState, id: &Id, id2: &Id) -> Self {
        let mut state = Self::new_all(ev, id);
        if ev.is_under_mouse(id2) {
            state |= InputState::UNDER_MOUSE;
        }
        state
    }

    /// Extract `DISABLED` bit
    #[inline]
    pub fn disabled(self) -> bool {
        self.contains(InputState::DISABLED)
    }

    /// Extract `UNDER_MOUSE` bit
    #[inline]
    pub fn under_mouse(self) -> bool {
        self.contains(InputState::UNDER_MOUSE)
    }

    /// Extract `DEPRESS` bit
    #[inline]
    pub fn depress(self) -> bool {
        self.contains(InputState::DEPRESS)
    }

    /// Extract `NAV_FOCUS` bit
    #[inline]
    pub fn nav_focus(self) -> bool {
        self.contains(InputState::NAV_FOCUS)
    }

    /// Extract `INPUT_FOCUS` bit
    #[inline]
    pub fn input_focus(self) -> bool {
        self.contains(InputState::INPUT_FOCUS)
    }

    /// Check for any of `UNDER_MOUSE`, `NAV_FOCUS` or `INPUT_FOCUS`
    #[inline]
    pub fn has_focus(self) -> bool {
        self.intersects(InputState::UNDER_MOUSE | InputState::NAV_FOCUS | InputState::INPUT_FOCUS)
    }

    /// Extract `SEL_FOCUS` bit
    #[inline]
    pub fn sel_focus(self) -> bool {
        self.contains(InputState::SEL_FOCUS)
    }
}

/// Access state: "is disabled"
///
/// This is implemented for `bool` and [`InputState`].
pub trait IsDisabled {
    fn is_disabled(&self) -> bool;
}
impl IsDisabled for InputState {
    fn is_disabled(&self) -> bool {
        self.disabled()
    }
}
impl IsDisabled for bool {
    fn is_disabled(&self) -> bool {
        *self
    }
}

/// An enumeration of theme color categories
///
/// See also [`Generic`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Enumeration {
    Background,
    Frame,
    Field,
    FieldDisabled,
    FieldError,
    Accent,
    AccentSoft,
    NavFocus,
    Text,
    TextInvert,
    TextDisabled,
    TextSelection,
}

impl Enumeration {
    /// Construct from a `u8`
    pub fn try_from(n: u8) -> Option<Self> {
        Some(match n {
            0 => Self::Background,
            1 => Self::Frame,
            2 => Self::Field,
            3 => Self::FieldDisabled,
            4 => Self::FieldError,
            5 => Self::Accent,
            6 => Self::AccentSoft,
            7 => Self::NavFocus,
            8 => Self::Text,
            9 => Self::TextInvert,
            10 => Self::TextDisabled,
            11 => Self::TextSelection,
            _ => return None,
        })
    }
}

impl std::str::FromStr for Enumeration {
    type Err = ();

    #[inline]
    fn from_str(name: &str) -> Result<Enumeration, Self::Err> {
        Ok(match name {
            "background" => Self::Background,
            "frame" => Self::Frame,
            "field" => Self::Field,
            "field-disabled" => Self::FieldDisabled,
            "field-error" => Self::FieldError,
            "accent" => Self::Accent,
            "accent-soft" => Self::AccentSoft,
            "nav-focus" => Self::NavFocus,
            "text" => Self::Text,
            "text-invert" => Self::TextInvert,
            "text-disabled" => Self::TextDisabled,
            "text-selection" => Self::TextSelection,
            _ => return Err(()),
        })
    }
}

/// The standard set of theme colours
///
/// See also [`Enumeration`].
#[allow(clippy::derive_partial_eq_without_eq)]
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Generic<C> {
    /// True if this is a dark theme
    pub is_dark: bool,

    /// Adjustment (multiplier) for "depressed" state
    ///
    /// Buttons held down will have their (linear) color values multiplied by
    /// this value. Suggested default: `mul_depress = 0.75`.
    pub mul_depress: f32,
    /// Adjustment (multiplier) for "highlighted" state
    ///
    /// Buttons under the mouse pointer will have their (linear) color values
    /// mapped to `col * mul_highlight + add_highlight` (saturating).
    /// Suggested default: `mul_highlight = 1.33`.
    pub mul_highlight: f32,
    /// Minimum value for "highlighted" state colors
    ///
    /// Buttons under the mouse pointer will have their (linear) color values
    /// mapped to `col * mul_highlight + add_highlight` (saturating).
    pub add_highlight: C,

    /// Background colour
    pub background: C,
    /// Colour for frames and separators (usually close to background, not always used)
    pub frame: C,

    /// Background colour of an input field
    pub field: C,
    /// Background colour of an input field (disabled state)
    pub field_disabled: C,
    /// Background colour of an input field (error state)
    pub field_error: C,
    /// Theme accent
    ///
    /// This should be a bold colour, used for small details like check-marks
    /// but not fine details like text.
    pub accent: C,
    /// Soft version of accent
    ///
    /// A softer variant of the accent colour used as a background. Both
    /// [`Self::accent`] and [`Self::text`] should have good contrast relative
    /// to this.
    pub accent_soft: C,
    /// Bold accent (for nav-focus)
    ///
    /// This may be the same as `accent` or may be bolder (higher contrast vs
    /// `accent_soft` and `background`). This may be used for text and fine
    /// lines.
    pub nav_focus: C,
    /// Standard text color
    ///
    /// Many text elements automatically choose between [`Self::text`] and
    /// [`Self::text_invert`] depending on the background color (picking
    /// whichever would have the most contrast).
    pub text: C,
    /// Fallback text color
    ///
    /// Many text elements automatically choose between [`Self::text`] and
    /// [`Self::text_invert`] depending on the background color (picking
    /// whichever would have the most contrast).
    pub text_invert: C,
    /// Disabled text colour
    ///
    /// This is often used with a background of [`Self::field_disabled`].
    pub text_disabled: C,
    /// Selected text background colour
    ///
    /// This may be the same as `accent_soft`.
    pub text_selection: C,
}

impl<C> std::ops::Index<Enumeration> for Generic<C> {
    type Output = C;
    fn index(&self, e: Enumeration) -> &C {
        match e {
            Enumeration::Background => &self.background,
            Enumeration::Frame => &self.frame,
            Enumeration::Field => &self.field,
            Enumeration::FieldDisabled => &self.field_disabled,
            Enumeration::FieldError => &self.field_error,
            Enumeration::Accent => &self.accent,
            Enumeration::AccentSoft => &self.accent_soft,
            Enumeration::NavFocus => &self.nav_focus,
            Enumeration::Text => &self.text,
            Enumeration::TextInvert => &self.text_invert,
            Enumeration::TextDisabled => &self.text_disabled,
            Enumeration::TextSelection => &self.text_selection,
        }
    }
}

/// [`Generic`] parameterised for reading and writing using sRGB
pub type Srgb = Generic<Rgba8Srgb>;

/// [`Generic`] parameterised for graphics usage
pub type Linear = Generic<Rgba>;

impl From<&Srgb> for Linear {
    fn from(palette: &Srgb) -> Self {
        Generic {
            is_dark: palette.is_dark,
            mul_depress: palette.mul_depress,
            mul_highlight: palette.mul_highlight,
            add_highlight: palette.add_highlight.into(),
            background: palette.background.into(),
            frame: palette.frame.into(),
            accent: palette.accent.into(),
            accent_soft: palette.accent_soft.into(),
            nav_focus: palette.nav_focus.into(),
            field: palette.field.into(),
            field_disabled: palette.field_disabled.into(),
            field_error: palette.field_error.into(),
            text: palette.text.into(),
            text_invert: palette.text_invert.into(),
            text_disabled: palette.text_disabled.into(),
            text_selection: palette.text_selection.into(),
        }
    }
}

impl From<Srgb> for Linear {
    fn from(col: Srgb) -> Self {
        Generic::from(&col)
    }
}

impl From<&Linear> for Srgb {
    fn from(palette: &Linear) -> Self {
        Generic {
            is_dark: palette.is_dark,
            mul_depress: palette.mul_depress,
            mul_highlight: palette.mul_highlight,
            add_highlight: palette.add_highlight.into(),
            background: palette.background.into(),
            frame: palette.frame.into(),
            accent: palette.accent.into(),
            accent_soft: palette.accent_soft.into(),
            nav_focus: palette.nav_focus.into(),
            field: palette.field.into(),
            field_disabled: palette.field_disabled.into(),
            field_error: palette.field_error.into(),
            text: palette.text.into(),
            text_invert: palette.text_invert.into(),
            text_disabled: palette.text_disabled.into(),
            text_selection: palette.text_selection.into(),
        }
    }
}

impl From<Linear> for Srgb {
    fn from(col: Linear) -> Self {
        Generic::from(&col)
    }
}

impl Srgb {
    /// Default "light" scheme
    pub const LIGHT: Srgb = Generic {
        is_dark: false,
        mul_depress: 0.75,
        mul_highlight: 1.33,
        add_highlight: Rgba8Srgb::parse("555555"),
        background: Rgba8Srgb::parse("EFF0F1"),
        frame: Rgba8Srgb::parse("BCBCBC"),
        accent: Rgba8Srgb::parse("8347f2"),
        accent_soft: Rgba8Srgb::parse("bfa7f1"),
        nav_focus: Rgba8Srgb::parse("6235b5"),
        field: Rgba8Srgb::parse("FFFFFF"),
        field_disabled: Rgba8Srgb::parse("DCDCDC"),
        field_error: Rgba8Srgb::parse("FFBCBC"),
        text: Rgba8Srgb::parse("000000"),
        text_invert: Rgba8Srgb::parse("FFFFFF"),
        text_disabled: Rgba8Srgb::parse("AAAAAA"),
        text_selection: Rgba8Srgb::parse("bfa7f1"),
    };

    /// Dark scheme
    pub const DARK: Srgb = Generic {
        is_dark: true,
        mul_depress: 0.75,
        mul_highlight: 1.33,
        add_highlight: Rgba8Srgb::parse("555555"),
        background: Rgba8Srgb::parse("292C30"),
        frame: Rgba8Srgb::parse("AAAAAA"),
        accent: Rgba8Srgb::parse("F74C00"),
        accent_soft: Rgba8Srgb::parse("A52B00"),
        nav_focus: Rgba8Srgb::parse("D03E00"),
        field: Rgba8Srgb::parse("000000"),
        field_disabled: Rgba8Srgb::parse("606060"),
        field_error: Rgba8Srgb::parse("a06868"),
        text: Rgba8Srgb::parse("FFFFFF"),
        text_invert: Rgba8Srgb::parse("000000"),
        text_disabled: Rgba8Srgb::parse("AAAAAA"),
        text_selection: Rgba8Srgb::parse("A52B00"),
    };

    /// Blue scheme
    pub const BLUE: Srgb = Generic {
        background: Rgba8Srgb::parse("EFFAFF"),
        frame: Rgba8Srgb::parse("DADADA"),
        accent: Rgba8Srgb::parse("3fafd7"),
        accent_soft: Rgba8Srgb::parse("9bcada"),
        nav_focus: Rgba8Srgb::parse("3B697A"),
        text_selection: Rgba8Srgb::parse("9bcada"),
        ..Self::LIGHT
    };
}

impl Linear {
    /// Adjust a colour depending on state
    pub fn adjust_for_state(&self, col: Rgba, state: InputState) -> Rgba {
        if state.disabled() {
            col.average()
        } else if state.depress() {
            col.multiply(self.mul_depress)
        } else if state.under_mouse() || state.input_focus() {
            col.multiply(self.mul_highlight)
                .saturating_add(self.add_highlight)
        } else {
            col
        }
    }

    /// Get the color of an input field background
    pub fn field(&self, state: impl IsDisabled) -> Rgba {
        if state.is_disabled() {
            self.field_disabled
        } else {
            self.field
        }
    }

    /// Get colour for navigation highlight region, if any
    pub fn nav_region(&self, state: InputState) -> Option<Rgba> {
        if state.disabled() {
            None
        } else if state.nav_focus() {
            Some(self.nav_focus)
        } else if state.under_mouse() {
            Some(self.accent)
        } else {
            None
        }
    }

    /// Get accent colour, adjusted for state
    #[inline]
    pub fn accent_state(&self, state: InputState) -> Rgba {
        self.adjust_for_state(self.accent, state)
    }

    /// Get soft accent colour, adjusted for state
    #[inline]
    pub fn accent_soft_state(&self, state: InputState) -> Rgba {
        self.adjust_for_state(self.accent_soft, state)
    }

    /// Get colour for a check box mark, depending on state
    #[inline]
    pub fn check_mark_state(&self, state: InputState) -> Rgba {
        self.adjust_for_state(self.accent, state)
    }

    /// Get background highlight colour of a menu entry, if any
    pub fn menu_entry(&self, state: InputState) -> Option<Rgba> {
        if state.depress() || state.nav_focus() {
            Some(self.accent_soft.multiply(self.mul_depress))
        } else if state.under_mouse() {
            Some(self.accent_soft)
        } else {
            None
        }
    }

    /// Get appropriate text colour over the given background
    pub fn text_over(&self, bg: Rgba) -> Rgba {
        let bg_sum = bg.sum();
        if (bg_sum - self.text_invert.sum()).abs() > (bg_sum - self.text.sum()).abs() {
            self.text_invert
        } else {
            self.text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumeration_round_trip() {
        for e in [
            Enumeration::Background,
            Enumeration::Frame,
            Enumeration::Field,
            Enumeration::FieldDisabled,
            Enumeration::FieldError,
            Enumeration::Accent,
            Enumeration::AccentSoft,
            Enumeration::NavFocus,
            Enumeration::Text,
            Enumeration::TextInvert,
            Enumeration::TextDisabled,
            Enumeration::TextSelection,
        ] {
            assert_eq!(Enumeration::try_from(e as u8), Some(e));
        }
        assert_eq!(Enumeration::try_from(12), None);
    }
}
