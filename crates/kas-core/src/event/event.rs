// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Event handling: `Event` type and dependencies

use super::{EventCx, IsUsed, TimerId, Unused, Used};
#[allow(unused)] use super::{EventState, GrabMode};
use super::{Key, KeyEvent, NamedKey, PhysicalKey, Press, PressStart};
use crate::geom::{Affine, Offset, Vec2};
#[allow(unused)] use crate::{Events, window::Popup};
use crate::{Id, dir::Direction, window::WindowId};
use cast::CastApprox;
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use winit::data_transfer::{DataTransferId, TypedData};

/// Input Method Editor events
///
/// This enum describes [input method](https://en.wikipedia.org/wiki/Input_method) events.
///
/// This `enum` closely follows the specification of [`winit::event::Ime`],
/// hence its documentation may prove useful.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ime<'a> {
    /// Notifies when the IME was enabled.
    ///
    /// This may mean, for example, that a virtual keyboard is now active with
    /// focus on the recipient. This event does not mean that physical keyboard
    /// input is disabled (or that it should be ignored).
    ///
    /// The widget should call [`EventState::set_ime_cursor_area`] immediately
    /// and each time the area changes (relative to the widget's coordinate
    /// space), until [`Ime::Disabled`] is received. Failure to do so will
    /// result in the widget's entire `rect` being used as the IME cursor area.
    Enabled,

    /// Notifies when the IME was disabled.
    ///
    /// Any pending (uncommitted) pre-edit should be cleared (cancelled).
    Disabled,

    /// Notifies when a new composing text should be set at the cursor position.
    ///
    /// When `text.is_empty()` the pre-edit was cleared. Synthetic events with
    /// empty text and `cursor: None` are generated immediately before an
    /// [`Ime::Commit`] event.
    ///
    /// `cursor` represents the selection-start and cursor indices within
    /// `text`. If `cursor.is_none()` then no cursor should be shown.
    Preedit {
        text: &'a str,
        cursor: Option<(usize, usize)>,
    },

    /// Notifies when text should be inserted into the editor widget.
    ///
    /// Right before this event winit will send empty [`Self::Preedit`] event.
    Commit { text: &'a str },

    /// Delete text surrounding the cursor or selection.
    ///
    /// This event does not affect the pre-edit string.
    DeleteSurrounding {
        /// Bytes to remove before the selection
        ///
        /// Assuming the selection starts at `s` (or the cursor is at `s` with
        /// an empty selection), bytes in the range `s - before_bytes .. s`
        /// should be deleted.
        before_bytes: usize,
        /// Bytes to remove after the selection
        ///
        /// Assuming the selection ends at `c`, bytes in the range
        /// `c .. c + after_bytes` should be deleted.
        after_bytes: usize,
    },
}

/// Events addressed to a widget
///
/// Note that a few events are received by disabled widgets; see
/// [`Event::pass_when_disabled`].
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub enum Event<'a> {
    /// Not an event
    #[doc(hidden)]
    None,
    /// Command input
    ///
    /// A generic "command". The source is often but not always a key press.
    /// In many cases (but not all) the target widget has navigation focus.
    ///
    /// A [`PhysicalKey`] is attached when the command is caused by a key press.
    /// The recipient may use this to call [`EventCx::depress_with_key`].
    ///
    /// If a widget has keyboard input focus (see
    /// [`EventCx::request_key_focus`]) it will instead receive
    /// [`Event::Key`] for key presses (but may still receive `Event::Command`
    /// from other sources).
    Command(Command, Option<PhysicalKey>),
    /// Keyboard input: `event, is_synthetic`
    ///
    /// This is only received by a widget with
    /// [keyboard focus](EventCx::request_key_focus).
    ///
    /// On some platforms, synthetic key events are generated when a window
    /// gains or loses focus with a key held (see documentation of
    /// [`winit::event::WindowEvent::KeyboardInput`]). This is indicated by the
    /// second parameter, `is_synthetic`. Unless you need to track key states
    /// it is advised only to match `Event::Key(event, false)`.
    ///
    /// Some key presses can be mapped to a [`Command`]. To do this (normally
    /// only when `event.state == ElementState::Pressed && !is_synthetic`), use
    /// `cx.config().shortcuts(|s| s.try_match(cx.modifiers(), &event.logical_key)`
    /// or (omitting shortcut matching) `Command::new(event.logical_key)`.
    /// Note that if the handler returns [`Unused`] the widget might
    /// then receive [`Event::Command`] for the same key press, but this is not
    /// guaranteed (behaviour may change in future versions).
    ///
    /// For standard text input, simply consume `event.text` when
    /// `event.state == ElementState::Pressed && !is_synthetic`.
    /// NOTE: unlike Winit, we force `text = None` for control chars and when
    /// <kbd>Ctrl</kbd>, <kbd>Alt</kbd> or <kbd>Super</kbd> modifier keys are
    /// pressed. This is subject to change.
    Key(&'a KeyEvent, bool),
    /// An Input Method Editor event
    ///
    /// IME events are only received with
    /// [IME focus](EventCx::request_ime_focus).
    ///
    /// On [`Ime::Enabled`],
    /// the widget should call [`EventState::set_ime_cursor_area`] immediately
    /// and each time the area changes (relative to the widget's coordinate
    /// space), until [`Ime::Disabled`] is received. Failure to do so will
    /// result in the widget's entire `rect` being used as the IME cursor area.
    Ime(Ime<'a>),
    /// A mouse or touchpad scroll event
    Scroll(ScrollDelta),
    /// A mouse or touch-screen move/zoom/rotate event
    ///
    /// This event is sent for certain types of grab ([`PressStart::grab`]),
    /// enabling two-finger scale/rotate gestures as well as translation.
    ///
    /// Mouse-grabs generate translation (`delta` component) only. Touch grabs
    /// optionally also generate rotation and scaling components, depending on
    /// the [`GrabMode`].
    Pan(Affine),
    /// Movement of mouse pointer without press
    ///
    /// This event is only sent one case: when the mouse is moved while a
    /// [`Popup`] is open and there is not an active [`PressStart::grab`] on the
    /// mouse pointer.
    ///
    /// This event may be sent 10+ times per frame, thus it is important that
    /// the handler be fast. It may be useful to schedule a pre-draw update
    /// with [`EventState::request_frame_timer`] to handle any post-move
    /// updates.
    PointerMove { press: Press },
    /// A mouse button was pressed or touch event started
    ///
    /// Call [`PressStart::grab`] in order to "grab" corresponding motion
    /// and release events.
    ///
    /// This event is sent to the widget under the mouse or touch position. If
    /// no such widget is found, this event is not sent.
    PressStart(PressStart),
    /// Movement of mouse or a touch press
    ///
    /// This event is only sent when a ([`PressStart::grab`]) is active.
    /// Motion events for the grabbed mouse pointer or touched finger are sent.
    ///
    /// If `cur_id` is `None`, no widget was found at the coordinate (either
    /// outside the window or [`crate::Tile::try_probe`] failed).
    ///
    /// This event may be sent 10+ times per frame, thus it is important that
    /// the handler be fast. It may be useful to schedule a pre-draw update
    /// with [`EventState::request_frame_timer`] to handle any post-move
    /// updates.
    PressMove { press: Press, delta: Vec2 },
    /// End of a click/touch press
    ///
    /// If `success`, this is a button-release or touch finish; otherwise this
    /// is a cancelled/interrupted grab. "Activation events" (e.g. clicking of a
    /// button or menu item) should only happen on `success`. "Movement events"
    /// such as panning, moving a slider or opening a menu should not be undone
    /// when cancelling: the panned item or slider should be released as is, or
    /// the menu should remain open.
    ///
    /// This event is only sent when a ([`PressStart::grab`]) is active.
    /// Release/cancel events for the same mouse button or touched finger are
    /// sent.
    ///
    /// If `cur_id` is `None`, no widget was found at the coordinate (either
    /// outside the window or [`crate::Tile::try_probe`] failed).
    PressEnd { press: Press, success: bool },
    /// Update from a timer
    ///
    /// This event must be requested by [`EventState::request_timer`].
    Timer(TimerId),
    /// A data transfer
    ///
    /// This event may be returned when requesting clipboard contents or
    /// drag-and-drop data.
    DataTransfer {
        id: DataTransferId,
        value: Arc<dyn TypedData>,
    },
    /// Notification that a popup has been closed
    ///
    /// This is sent to the popup when closed.
    /// Since popups may be removed directly by the [`EventCx`], the parent should
    /// clean up any associated state here.
    #[doc(hidden)]
    PopupClosed(WindowId),
    /// Notification that a widget has gained navigation focus
    ///
    /// Navigation focus implies that the widget is highlighted and will be the
    /// primary target of [`Event::Command`], and is thus able to receive basic
    /// keyboard input (e.g. arrow keys). To receive full keyboard input
    /// ([`Event::Key`]), call [`EventCx::request_key_focus`].
    ///
    /// With [`FocusSource::Pointer`] the widget should already have received
    /// [`Event::PressStart`].
    ///
    /// With [`FocusSource::Key`], [`EventCx::set_scroll`] is
    /// called automatically (to ensure that the widget is visible) and the
    /// response will be forced to [`Used`].
    NavFocus(FocusSource),
    /// Notification that a widget has lost navigation focus
    LostNavFocus,
    /// Notification that a widget has gained selection focus
    ///
    /// This focus must be requested by calling
    /// [`EventCx::request_sel_focus`] or [`EventCx::request_key_focus`].
    SelFocus(FocusSource),
    /// Notification that a widget has lost selection focus
    ///
    /// In the case the widget also had character focus, [`Event::LostKeyFocus`] is
    /// received first.
    LostSelFocus,
    /// Notification that a widget has gained keyboard input focus
    ///
    /// This focus must be requested by calling
    /// [`EventCx::request_key_focus`].
    ///
    /// This is always preceded by [`Event::SelFocus`] and is received prior to
    /// [`Event::Key`] events.
    KeyFocus,
    /// Notification that a widget has lost keyboard input focus
    LostKeyFocus,
    /// Notification that the mouse moves over or leaves a widget
    ///
    /// The state is `true` on mouse over, `false` when the mouse leaves.
    ///
    /// Note: actions other than redraw requests and changing the mouse pointer
    /// (on mouse motion) may not have immediate effect.
    #[doc(hidden)]
    MouseOver(bool),
}

impl<'a> std::ops::Add<Offset> for Event<'a> {
    type Output = Self;

    #[inline]
    fn add(mut self, offset: Offset) -> Self {
        self += offset;
        self
    }
}

impl<'a> std::ops::AddAssign<Offset> for Event<'a> {
    fn add_assign(&mut self, offset: Offset) {
        match self {
            Event::PointerMove { press } => {
                press.coord += offset;
            }
            Event::PressStart(press) => {
                *press += offset;
            }
            Event::PressMove { press, .. } => {
                press.coord += offset;
            }
            Event::PressEnd { press, .. } => {
                press.coord += offset;
            }
            _ => (),
        }
    }
}

impl<'a> Event<'a> {
    /// Call `f` on "click" or any "activation" event
    ///
    /// This is a convenience method which calls `f` on any of the following:
    ///
    /// -   Mouse click and release on the same widget
    /// -   Touchscreen press and release on the same widget
    /// -   `Event::Command(cmd, _)` where [`cmd.is_activate()`](Command::is_activate)
    ///
    /// This method has some side effects:
    ///
    /// -   [`Event::PressStart`] is grabbed using [`GrabMode::Click`]
    /// -   [`Event::Command`] with a key will cause `id` to be depressed until
    ///     that key is released (see [`EventCx::depress_with_key`]).
    pub fn on_click<F: FnOnce(&mut EventCx)>(self, cx: &mut EventCx, id: Id, f: F) -> IsUsed {
        match self {
            Event::Command(cmd, code) if cmd.is_activate() => {
                cx.depress_with_key(id, code);
                f(cx);
                Used
            }
            Event::PressStart(press) if press.is_primary() => press.grab_click(id).complete(cx),
            Event::PressEnd { press, success, .. } => {
                if success && id == press.id {
                    f(cx);
                }
                Used
            }
            _ => Unused,
        }
    }

    /// Pass to disabled widgets?
    ///
    /// When a widget is disabled:
    ///
    /// -   New input events (`Command`, `PressStart`, `Scroll`) are not passed
    /// -   Continuing input actions (`PressMove`, `PressEnd`) are passed (or
    ///     the input sequence may be terminated).
    /// -   New focus notifications are not passed
    /// -   Focus-loss notifications are passed
    /// -   Requested events like `Timer` are passed
    pub fn pass_when_disabled(&self) -> bool {
        use Event::*;
        match self {
            None => true,
            Command(_, _) => false,
            Key(_, _) | Scroll(_) => false,
            PointerMove { .. } | PressStart(_) => false,
            Pan { .. } | PressMove { .. } | PressEnd { .. } => true,
            DataTransfer { .. } => false,
            Timer(_) | PopupClosed(_) => true,
            NavFocus { .. } | SelFocus(_) | KeyFocus | MouseOver(true) => false,
            LostNavFocus | LostKeyFocus | LostSelFocus | MouseOver(false) => true,
            Ime(super::Ime::Disabled) => true,
            Ime(_) => false,
        }
    }

    /// Can the event be received by [`Events::handle_event`] during unwinding?
    ///
    /// Some events are sent to the widget with navigation focus (e.g.
    /// [`Event::Command`]). Others are sent to the widget under the mouse (e.g.
    /// [`Event::PressStart`]). All these events may be "reused" by an ancestor
    /// widget if not [`Used`] by the original target.
    ///
    /// Other events are sent to a specific widget as a result of a request
    /// (e.g. [`Event::Key`], [`Event::PressEnd`]), or as a notification of
    /// focus change (e.g. [`Event::LostKeyFocus`]). These events may never be
    /// "reused".
    ///
    /// Note: this could alternatively be seen as a property of the addressing
    /// mechanism, currently just an [`Id`].
    pub fn is_reusable(&self) -> bool {
        use Event::*;
        match self {
            None => false,

            // Events sent to navigation focus given some code,
            // otherwise sent to a specific target.
            Command(_, code) => code.is_some(),

            // Events sent to mouse focus
            Scroll(_) | Pan { .. } => true,
            PointerMove { .. } | PressStart(_) => true,

            // Events sent to requester
            Key(_, _) | Ime(_) => false,
            PressMove { .. } | PressEnd { .. } => false,
            Timer(_) => false,
            DataTransfer { .. } => false,

            // Notifications of focus/status change
            PopupClosed(_) => false,
            NavFocus { .. } | LostNavFocus => false,
            SelFocus(_) | LostSelFocus => false,
            KeyFocus | LostKeyFocus => false,
            MouseOver(_) => false,
        }
    }
}

/// Command input ([`Event::Command`])
///
/// `Command` events are mostly produced as a result of OS-specific keyboard
/// bindings; for example,  [`Command::Copy`] is produced by pressing
/// <kbd>Command+C</kbd> on MacOS or <kbd>Ctrl+C</kbd> on other platforms.
/// See [`crate::config::Shortcuts`] for more on these bindings.
///
/// A `Command` event does not necessarily come from keyboard input; for example
/// some menu widgets send [`Command::Activate`] to trigger an entry as a result
/// of mouse input.
///
/// *Most* `Command` entries represent an action (such as `Copy` or `FindNext`)
/// but some represent an important key whose action may be context-dependent
/// (e.g. `Escape`, `Space`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[non_exhaustive]
pub enum Command {
    /// Escape key
    ///
    /// Each press of this key should somehow relax control. It is expected that
    /// widgets receiving this key repeatedly eventually (soon) have no more
    /// use for this themselves and return it via [`Unused`].
    ///
    /// This is in some cases remapped to [`Command::Deselect`].
    Escape,
    /// Programmatic activation
    ///
    /// A synthetic event to activate widgets. Consider matching
    /// [`Command::is_activate`] or using using [`Event::on_click`]
    /// instead for generally applicable activation.
    Activate,
    /// Return / enter key
    ///
    /// This may insert a line-break or may activate something.
    Enter,
    /// Space bar key
    Space,
    /// Tab key
    ///
    /// This key is used to insert (horizontal) tabulators as well as to
    /// navigate focus (in reverse when combined with Shift).
    ///
    /// This is usually not sent to widgets but instead used for navigation.
    Tab,

    /// Move view up without affecting selection
    ViewUp,
    /// Move view down without affecting selection
    ViewDown,

    /// Move left
    Left,
    /// Move right
    Right,
    /// Move up
    Up,
    /// Move down
    Down,
    /// Move left one word
    WordLeft,
    /// Move right one word
    WordRight,
    /// Move to start (of the line)
    Home,
    /// Move to end (of the line)
    End,
    /// Move to start of the document
    DocHome,
    /// Move to end of the document
    DocEnd,
    /// Move up a page
    PageUp,
    /// Move down a page
    PageDown,

    /// Capture a screenshot
    Snapshot,
    /// Lock output of screen
    ScrollLock,
    /// Pause key
    Pause,
    /// Insert key
    Insert,

    /// Delete forwards
    Delete,
    /// Delete backwards (Backspace key)
    DelBack,
    /// Delete forwards one word
    DelWord,
    /// Delete backwards one word
    DelWordBack,

    /// Clear any selections
    Deselect,
    /// Select all contents
    SelectAll,

    /// Find (start)
    Find,
    /// Find and replace (start)
    FindReplace,
    /// Find next
    FindNext,
    /// Find previous
    FindPrevious,

    /// Make text bold
    Bold,
    /// Make text italic
    Italic,
    /// Underline text
    Underline,
    /// Insert a link
    Link,

    /// Copy to clipboard and clear
    Cut,
    /// Copy to clipboard
    Copy,
    /// Copy from clipboard
    Paste,
    /// Undo the last action
    Undo,
    /// Redo the last undone action
    Redo,

    /// New document
    New,
    /// Open document
    Open,
    /// Save document
    Save,
    /// Print document
    Print,

    /// Navigate forwards one page/item
    NavNext,
    /// Navigate backwards one page/item
    NavPrevious,
    /// Navigate to the parent item
    ///
    /// May be used to browse "up" to a parent directory.
    NavParent,
    /// Navigate "down"
    ///
    /// This is an opposite to `NavParent`, and will mostly not be used.
    NavDown,

    /// Open a new tab
    TabNew,
    /// Navigate to next tab
    TabNext,
    /// Navigate to previous tab
    TabPrevious,

    /// Show help
    Help,
    /// Rename
    Rename,
    /// Refresh
    Refresh,
    /// Debug
    Debug,
    /// Spell-check tool
    SpellCheck,
    /// Open the context menu
    ContextMenu,
    /// Open or activate the application menu / menubar
    Menu,
    /// Make view fullscreen
    Fullscreen,

    /// Close window/tab/popup
    Close,
    /// Exit program (e.g. Ctrl+Q)
    Exit,
}

impl Command {
    /// Try constructing from a [`winit::keyboard::Key`]
    pub fn new(key: &Key) -> Option<Self> {
        match key {
            Key::Named(named) => Some(match named {
                NamedKey::ScrollLock => Command::ScrollLock,
                NamedKey::Enter => Command::Enter,
                NamedKey::Tab => Command::Tab,
                NamedKey::ArrowDown => Command::Down,
                NamedKey::ArrowLeft => Command::Left,
                NamedKey::ArrowRight => Command::Right,
                NamedKey::ArrowUp => Command::Up,
                NamedKey::End => Command::End,
                NamedKey::Home => Command::Home,
                NamedKey::PageDown => Command::PageDown,
                NamedKey::PageUp => Command::PageUp,
                NamedKey::Backspace => Command::DelBack,
                NamedKey::Clear => Command::Deselect,
                NamedKey::Copy => Command::Copy,
                NamedKey::Cut => Command::Cut,
                NamedKey::Delete => Command::Delete,
                NamedKey::Insert => Command::Insert,
                NamedKey::Paste => Command::Paste,
                NamedKey::Redo | NamedKey::Again => Command::Redo,
                NamedKey::Undo => Command::Undo,
                NamedKey::ContextMenu => Command::ContextMenu,
                NamedKey::Escape => Command::Escape,
                NamedKey::Execute => Command::Activate,
                NamedKey::Find => Command::Find,
                NamedKey::Help => Command::Help,
                NamedKey::Pause => Command::Pause,
                NamedKey::Select => Command::SelectAll,
                NamedKey::PrintScreen => Command::Snapshot,
                // NamedKey::Close => CloseDocument ?
                NamedKey::New => Command::New,
                NamedKey::Open => Command::Open,
                NamedKey::Print => Command::Print,
                NamedKey::Save => Command::Save,
                NamedKey::SpellCheck => Command::SpellCheck,
                NamedKey::BrowserBack | NamedKey::GoBack => Command::NavPrevious,
                NamedKey::BrowserForward => Command::NavNext,
                NamedKey::BrowserRefresh => Command::Refresh,
                NamedKey::Exit => Command::Exit,
                _ => return None,
            }),
            Key::Character(s) if s == " " => Some(Command::Space),
            _ => None,
        }
    }

    /// True for "activation" commands
    ///
    /// This matches:
    ///
    /// -   [`Self::Activate`] — programmatic activation
    /// -   [`Self::Enter`] —  <kbd>Enter</kbd> and <kbd>Return</kbd> keys
    /// -   [`Self::Space`] — <kbd>Space</kbd> key
    pub fn is_activate(self) -> bool {
        use Command::*;
        matches!(self, Activate | Enter | Space)
    }

    /// Convert to selection-focus command
    ///
    /// Certain limited commands may be sent to widgets with selection focus but
    /// not character or navigation focus.
    pub fn suitable_for_sel_focus(self) -> bool {
        use Command::*;
        matches!(self, Escape | Cut | Copy | Deselect)
    }

    /// Convert arrow keys to a direction
    pub fn as_direction(self) -> Option<Direction> {
        match self {
            Command::Left => Some(Direction::Left),
            Command::Right => Some(Direction::Right),
            Command::Up => Some(Direction::Up),
            Command::Down => Some(Direction::Down),
            _ => None,
        }
    }
}

/// Reason that navigation focus is received
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FocusSource {
    /// Focus is received as a result of a mouse or touch event
    Pointer,
    /// Focus is received as a result of keyboard navigation (usually
    /// <kbd>Tab</kbd>) or a command ([`Event::Command`])
    Key,
    /// Focus is received from a programmatic event
    Synthetic,
}

impl FocusSource {
    pub fn key_or_synthetic(self) -> bool {
        match self {
            FocusSource::Pointer => false,
            FocusSource::Key | FocusSource::Synthetic => true,
        }
    }
}

/// Type used by [`Event::Scroll`]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollDelta {
    /// Scroll a given number of lines
    ///
    /// Positive values indicate that the content that is being scrolled should
    /// move right and down (revealing more content left and up).
    /// Typically values are integral but this is not guaranteed.
    Lines(f32, f32),
    /// Scroll a given number of pixels
    ///
    /// For a ‘natural scrolling’ touch pad (that acts like a touch screen) this
    /// means moving your fingers right and down should give positive values,
    /// and move the content right and down (to reveal more things left and up).
    PixelDelta(Vec2),
}

impl ScrollDelta {
    /// True if the x-axis delta is zero
    pub fn is_vertical(self) -> bool {
        match self {
            ScrollDelta::Lines(0.0, _) => true,
            ScrollDelta::PixelDelta(Vec2(0.0, _)) => true,
            _ => false,
        }
    }

    /// True if the y-axis delta is zero
    pub fn is_horizontal(self) -> bool {
        match self {
            ScrollDelta::Lines(_, 0.0) => true,
            ScrollDelta::PixelDelta(Vec2(_, 0.0)) => true,
            _ => false,
        }
    }

    /// Convert to a pan offset
    ///
    /// Line deltas are converted to a distance based on `scroll_distance` configuration.
    pub fn as_offset(self, cx: &EventState) -> Vec2 {
        match self {
            ScrollDelta::Lines(x, y) => cx.config().event().scroll_distance((x, y)),
            ScrollDelta::PixelDelta(d) => d,
        }
    }

    /// Convert to a zoom factor
    pub fn as_factor(self, _: &EventState) -> f32 {
        // TODO: this should be configurable?
        match self {
            ScrollDelta::Lines(_, y) => -0.5 * y,
            ScrollDelta::PixelDelta(Vec2(_, y)) => -0.01 * y,
        }
    }

    /// Convert to a pan offset or zoom factor
    ///
    /// This is used for surfaces where panning/scrolling is preferred over
    /// zooming, though both are supported (for example, a web page).
    /// The <kbd>Ctrl</kbd> key is used to select between the two modes.
    pub fn as_offset_or_factor(self, cx: &EventState) -> Result<Vec2, f32> {
        if cx.modifiers().control_key() {
            Err(self.as_factor(cx))
        } else {
            Ok(self.as_offset(cx))
        }
    }

    /// Convert to a zoom factor or pan offset
    ///
    /// This is used for surfaces where zooming is preferred over panning,
    /// though both are supported (for example, a map view where click-and-drag
    /// may also be used to pan). Mouse wheel actions always zoom while the
    /// touchpad scrolling may cause either effect.
    pub fn as_factor_or_offset(self, cx: &EventState) -> Result<f32, Vec2> {
        if matches!(self, ScrollDelta::Lines(_, _)) || cx.modifiers().control_key() {
            Ok(self.as_factor(cx))
        } else {
            Err(self.as_offset(cx))
        }
    }

    /// Attempt to interpret as a mouse wheel action
    ///
    /// Infers the "scroll delta" as an integral step, if appropriate.
    /// This may be used e.g. to change the selected value of a `ComboBox`.
    ///
    /// Positive values indicate scrolling up.
    pub fn as_wheel_action(self, cx: &EventState) -> Option<i32> {
        match self {
            ScrollDelta::Lines(_, y) if cx.config().event().mouse_wheel_actions() => {
                y.try_cast_approx().ok()
            }
            _ => None,
        }
    }
}

#[cfg(test)]
#[test]
fn sizes() {
    use core::mem::size_of;
    assert_eq!(size_of::<Command>(), 1);
    assert_eq!(size_of::<PhysicalKey>(), 8);
    assert_eq!(size_of::<KeyEvent>(), 128);
    assert_eq!(size_of::<ScrollDelta>(), 12);
    assert_eq!(size_of::<Affine>(), 32);
    assert_eq!(size_of::<Press>(), 24);
    assert_eq!(size_of::<TimerId>(), 8);
    assert_eq!(size_of::<WindowId>(), 4);
    assert_eq!(size_of::<FocusSource>(), 1);
    assert_eq!(size_of::<Event>(), 40);
}
