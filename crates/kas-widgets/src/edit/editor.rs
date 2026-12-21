// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Text editor components
//!
//! The struct [`Editor`] provides a public API for text-editing actions.
//!
//! [`Component`] is a lower-level type for integrating a text editor into a
//! widget (this is used, for example, in [`TextInputCore`].
//!
//! [`Common`] and [`Part`] are lower-level components of [`Component`]: a
//! single-paragraph editor should have one of each while a multi-paragraph
//! editor might use multiple [`Part`]s.

use super::highlight::{self, Highlighter, Palette};
use super::*;
use icu_properties::{CodePointMapData, props};
use icu_segmenter::GraphemeClusterSegmenter;
use icu_segmenter::iterators::GraphemeClusterBreakIterator;
use icu_segmenter::scaffold::Utf8;
use kas::cast::{Cast, Ceil, Floor, Nearest};
use kas::data_transfer::TypeHint;
use kas::event::components::{TextInput, TextInputAction};
use kas::event::{
    ConfigCx, ElementState, FocusSource, Ime, ImePurpose, ImeSurroundingText, Scroll,
};
use kas::geom::{Rect, Vec2};
use kas::layout::{AlignHints, AxisInfo, SizeRules};
use kas::prelude::*;
use kas::text::fonts::{self, FontSelector};
use kas::text::{
    self, CursorRange, Direction, Forme, LineBreakBytes, LineRanges, NotReady, Status,
};
use kas::theme::{Color, DrawCx, SizeCx, TextClass};
use kas::util::UndoStack;
use kas::{Layout, autoimpl};
use std::borrow::Cow;
use std::num::NonZeroUsize;
use std::rc::Rc;

/// Action: text parts should have their status reset to [`Status::Empty`] and be re-prepared
#[must_use]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ActionResetStatus;

/// Action: parts must be re-prepared
#[must_use]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ActionPrepare;

/// Result type of [`Component::handle_event`]
#[derive(Debug)]
pub enum EventAction {
    /// Input event was not used
    Unused,
    /// Input event was consumed without action
    Used,
    /// Focus has been gained
    FocusGained,
    /// Focus has been lost
    FocusLost {
        /// Pre-edit cleared
        preedit: bool,
    },
    /// Cursor and/or selection changed
    Cursor {
        /// Pre-edit cleared
        preedit: bool,
    },
    /// Enter key in single-line editor
    Activate(Option<PhysicalKey>),
    /// Transient (uncommitted) edit by IME
    Preedit,
    /// Text was edited
    Edit {
        /// This is true on key input (e.g. pressing <kbd>A</kbd> or
        /// <kbd>Backspace</kbd>), false on edits from other causes (e.g. paste,
        /// undo, input method editor).
        is_key_input: bool,
        /// A range encompassing changes in the new text.
        ///
        /// This is not necessarily a tight range: it may include unaltered
        /// bytes.
        /// (Currently undo/redo ops return a part range with byte indices 0.)
        range: Range<TextIndex>,
    },
}

impl EventAction {
    /// If true, text has been edited and must be re-prepared.
    pub fn requires_repreparation(&self) -> bool {
        match *self {
            EventAction::FocusLost { preedit } | EventAction::Cursor { preedit } => preedit,
            EventAction::Preedit | EventAction::Edit { .. } => true,
            _ => false,
        }
    }

    /// If true, update the scroll position from the cursor
    pub fn requires_set_view_offset(&self) -> bool {
        match self {
            EventAction::FocusGained | EventAction::Cursor { .. } => true,
            EventAction::Edit { is_key_input, .. } => !is_key_input,
            _ => false,
        }
    }
}

impl From<IsUsed> for EventAction {
    #[inline]
    fn from(is_used: IsUsed) -> Self {
        match is_used {
            IsUsed::Used => Self::Used,
            IsUsed::Unused => Self::Unused,
        }
    }
}

/// Multi-part text index
///
/// This type may also be used with single-part editors, using `part = 0`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextIndex {
    part: u32,
    byte: u32,
}

impl TextIndex {
    /// Construct
    pub fn new(part: impl Cast<u32>, byte: impl Cast<u32>) -> Self {
        TextIndex {
            part: part.cast(),
            byte: byte.cast(),
        }
    }

    /// Get the part index
    pub fn part(&self) -> u32 {
        self.part
    }

    /// Get the byte index within the part
    pub fn byte(&self) -> usize {
        self.byte.cast()
    }
}

#[derive(Debug, PartialEq, Eq)]
struct StackItem {
    texts: Vec<(Rc<String>, LineBreakBytes)>,
    cursor: CursorRange<TextIndex>,
}

/// Editor state common to all parts
#[derive(Debug)]
pub struct Common {
    /// We store a copy of the widget id here, since the latter is inaccessible
    id: Id,
    palette: Palette,
    font: FontSelector,
    font_size: fonts::Size,
    default_line_break: LineBreakBytes,
    direction: Direction,
    wrap: bool,
    read_only: bool,
    has_key_focus: bool,
    edit_x_coord: Option<f32>,
    cursor: CursorRange<TextIndex>,
    last_edit: EditOp,
    last_is_mergeable: bool,
    undo_stack: UndoStack<StackItem>,
    current: CurrentAction,
    input_handler: TextInput,
}

impl Common {
    /// Construct a new instance
    #[inline]
    pub fn new(wrap: bool) -> Self {
        Common {
            id: Id::default(),
            palette: Palette::default(),
            font: FontSelector::default(),
            font_size: fonts::Size::from_dpem(16.0),
            default_line_break: LineBreakBytes::LF,
            direction: Direction::Auto,
            wrap,
            read_only: false,
            has_key_focus: false,
            edit_x_coord: None,
            cursor: CursorRange::default(),
            last_edit: EditOp::Initial,
            last_is_mergeable: false,
            undo_stack: UndoStack::new(),
            current: CurrentAction::None,
            input_handler: Default::default(),
        }
    }

    /// Configure `Common` data
    #[inline]
    #[must_use]
    pub fn configure(&mut self, cx: &SizeCx, id: Id) -> Option<ActionResetStatus> {
        self.id = id;
        let font = cx.config().font().get_font_selector(TextClass::Editor);
        let size = cx.font_size(TextClass::Editor);
        if font != self.font || size != self.font_size {
            self.font = font;
            self.font_size = size;
            Some(ActionResetStatus)
        } else {
            None
        }
    }

    /// Set the default line break encoding
    #[inline]
    pub fn set_default_line_break(&mut self, lb: LineBreakBytes) {
        self.default_line_break = lb;
    }

    /// Get the base text direction
    #[inline]
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// Set the base text direction
    #[inline]
    pub fn set_direction(&mut self, direction: Direction) -> ActionResetStatus {
        self.direction = direction;
        ActionResetStatus
    }

    /// Update the base text direction if in automatic mode to reflect the
    /// current text direction of the `part`
    pub fn update_direction(&mut self, part: &Part) {
        if self.direction.is_auto() {
            self.direction = if part.forme.text_is_rtl() {
                Direction::AutoRtl
            } else {
                Direction::Auto
            };
        }
    }

    /// Get whether wrapping is enabled
    #[inline]
    pub fn wrap(&self) -> bool {
        self.wrap
    }

    /// Read the highlighter's color palette
    #[inline]
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// Set the highlighter's color palette
    #[inline]
    pub fn set_palette(&mut self, palette: Palette) {
        self.palette = palette;
    }

    /// Get the highlighter's text background color
    #[inline]
    pub fn background_color(&self) -> Color {
        self.palette.background
    }

    /// Access the cursor index / selection range
    #[inline]
    pub fn cursor_range(&self) -> CursorRange<TextIndex> {
        CursorRange {
            anchor: self.cursor.anchor,
            cursor: self.cursor.cursor,
        }
    }

    /// Set the cursor index / range
    ///
    /// This does not add an undo entry or call action handlers on the guard.
    /// Changing the cursor ends the current group of edits.
    pub fn set_cursor(
        &mut self,
        parts: &mut impl PartList,
        cx: &mut EventState,
        range: impl Into<CursorRange<TextIndex>>,
    ) -> Option<ActionPrepare> {
        let action = self.cancel_current_action(parts, cx);
        self.set_cursor_(parts, range);
        self.last_is_mergeable = false;
        action
    }

    /// Set the cursor index / range
    ///
    /// This does not interact with undo history or call action handlers on the
    /// guard. It is recommended to clear or set the [`CurrentAction`] when
    /// calling this method.
    fn set_cursor_(&mut self, parts: &impl PartList, range: impl Into<CursorRange<TextIndex>>) {
        let range = range.into();
        self.validate_range(parts, range.to_range());
        self.cursor = range;
        self.edit_x_coord = None;
    }

    /// Checks whether any edits have landed
    ///
    /// This method may be used in sanity checks.
    pub fn is_unedited(&self) -> bool {
        self.last_edit == EditOp::Initial
    }
}

/// A text part for usage by an editor
///
/// This typically represents a single line of text or a paragraph, though this
/// is not strictly required.
///
/// ### Special behaviour
///
/// The wrapping widget may (optionally) wish to implement [`Viewport`] to
/// support scrolling of text content. Since this component is not a widget it
/// cannot implement [`Viewport`] directly, but it does provide the following
/// methods: [`Self::content_size`], [`Self::draw_with_offset`].
#[autoimpl(Debug)]
pub struct Part {
    rect: Rect,
    status: Status,
    forme: Forme,
    highlight: highlight::Cache,
    text: Rc<String>,
    /// Line break terminating this part.
    line_break: LineBreakBytes,
}

/// A list of parts
#[allow(clippy::len_without_is_empty)]
pub trait PartList {
    type Iter<'a>: Iterator<Item = &'a Part>
    where
        Self: 'a;
    type IterMut<'a>: Iterator<Item = &'a mut Part>
    where
        Self: 'a;

    fn len(&self) -> u32;

    fn get(&self, part: u32) -> &Part;
    fn get_mut(&mut self, part: u32) -> &mut Part;

    fn iter(&self) -> Self::Iter<'_>;
    fn iter_mut(&mut self) -> Self::IterMut<'_>;

    /// If `true`, this list supports insertion and deletion; if `false`, the
    /// list has exactly one `Part`.
    fn variable_length(&self) -> bool;
    fn insert(&mut self, index: u32, part: Part);
    fn remove(&mut self, index: u32) -> Part;
    fn delete(&mut self, range: Range<u32>);
}

impl PartList for Part {
    type Iter<'a> = std::iter::Once<&'a Part>;
    type IterMut<'a> = std::iter::Once<&'a mut Part>;

    #[inline]
    fn len(&self) -> u32 {
        1
    }

    #[inline]
    fn get(&self, part: u32) -> &Part {
        assert!(part == 0, "invalid part index");
        self
    }

    #[inline]
    fn get_mut(&mut self, part: u32) -> &mut Part {
        assert!(part == 0, "invalid part index");
        self
    }

    #[inline]
    fn iter(&self) -> Self::Iter<'_> {
        std::iter::once(self)
    }

    #[inline]
    fn iter_mut(&mut self) -> Self::IterMut<'_> {
        std::iter::once(self)
    }

    #[inline]
    fn variable_length(&self) -> bool {
        false
    }

    #[inline]
    fn insert(&mut self, _: u32, _: Part) {
        unimplemented!()
    }

    #[inline]
    fn remove(&mut self, _: u32) -> Part {
        unimplemented!()
    }

    #[inline]
    fn delete(&mut self, _: Range<u32>) {
        unimplemented!()
    }
}

impl PartList for Vec<Part> {
    type Iter<'a> = std::slice::Iter<'a, Part>;
    type IterMut<'a> = std::slice::IterMut<'a, Part>;

    #[inline]
    fn len(&self) -> u32 {
        Vec::len(self).cast()
    }

    #[inline]
    fn get(&self, part: u32) -> &Part {
        let p: usize = part.cast();
        <[Part]>::get(self, p).expect("invalid part index")
    }

    #[inline]
    fn get_mut(&mut self, part: u32) -> &mut Part {
        let p: usize = part.cast();
        <[Part]>::get_mut(self, p).expect("invalid part index")
    }

    #[inline]
    fn iter(&self) -> Self::Iter<'_> {
        <[Part]>::iter(self)
    }

    #[inline]
    fn iter_mut(&mut self) -> Self::IterMut<'_> {
        <[Part]>::iter_mut(self)
    }

    #[inline]
    fn variable_length(&self) -> bool {
        true
    }

    #[inline]
    fn insert(&mut self, index: u32, part: Part) {
        Vec::insert(self, index.cast(), part);
    }

    #[inline]
    fn remove(&mut self, index: u32) -> Part {
        Vec::remove(self, index.cast())
    }

    #[inline]
    fn delete(&mut self, range: Range<u32>) {
        let range: Range<usize> = range.cast();
        Vec::drain(self, range);
    }
}

/// Inner editor interface
///
/// This type provides an API usable by [`EditGuard`] and (read-only) via
/// [`Deref`](std::ops::Deref) from [`TextInputCore`] and [`TextInput`].
#[autoimpl(Debug)]
pub struct Editor {
    common: Common,
    part: Part,
    error_state: Option<Option<Cow<'static, str>>>,
}

/// Editor component
///
/// This is a component used to implement an editor widget. It is used, for
/// example, in [`TextInputCore`].
///
/// ### Special behaviour
///
/// This component implements [`Layout`], but only requests the minimum size
/// allocation required to display its current text contents. The wrapping
/// widget may wish to reserve extra space, use a higher stretch policy and
/// potentially also set an alignment hint.
///
/// See also [`Part`] (accessible through [`Self::part`]).
#[derive(Debug)]
pub struct Component<H: Highlighter>(pub Editor, pub H);

impl<H: Highlighter> Layout for Component<H> {
    #[inline]
    fn rect(&self) -> Rect {
        self.0.part.rect
    }

    #[inline]
    fn size_rules(&mut self, cx: &SizeCx, axis: AxisInfo) -> SizeRules {
        self.0.part.size_rules(&self.0.common, cx, axis)
    }

    #[inline]
    fn set_rect(&mut self, cx: &mut SizeCx, rect: Rect, _: AlignHints) {
        let rewrap = rect.size.0 != self.0.part.rect().size.0;
        self.0
            .part
            .prepare_wrap(&self.0.common, rect.size.0, rewrap);

        self.0.part.set_rect(rect);

        match self.0.common.current.clone() {
            CurrentAction::ImeStart(_) => {
                let b = self.0.common.cursor.cursor.byte();
                self.0.part.set_ime_cursor_area(&self.0.common, cx, b..b);
            }
            CurrentAction::ImePreedit { edit_range, .. } => {
                self.0
                    .part
                    .set_ime_cursor_area(&self.0.common, cx, edit_range.cast());
            }
            _ => (),
        }
    }

    #[inline]
    fn draw(&self, draw: DrawCx) {
        self.0
            .part
            .draw_with_offset(draw, &self.0.common, 0, self.rect(), Offset::ZERO);
    }
}

impl<H: Highlighter> Component<H> {
    /// Construct a new instance
    #[inline]
    pub fn new(wrap: bool) -> Self
    where
        H: Default,
    {
        let editor = Editor {
            common: Common::new(wrap),
            part: Part::empty(),
            error_state: None,
        };
        Component(editor, H::default())
    }

    /// Set whether long lines are automatically wrapped
    #[inline]
    pub fn set_wrap(&mut self, wrap: bool) {
        self.0.common.wrap = wrap;
        self.0.part.status = self.0.part.status.min(Status::Shaped);
    }

    /// Set the base text direction
    ///
    /// If [`Direction::Auto`] or [`Direction::AutoRtl`] is used, the direction
    /// will be updated on edit to persist the last used text direction to
    /// non-directional content.
    #[inline]
    pub fn set_direction(&mut self, direction: Direction) {
        self.0.common.direction = direction;
        self.0.part.status = Status::Empty;
    }

    /// Replace the highlighter
    #[inline]
    pub fn with_highlighter<H2: Highlighter>(self, highlighter: H2) -> Component<H2> {
        Component(self.0, highlighter)
    }

    /// Set a new highlighter of the same type
    pub fn set_highlighter(&mut self, highlighter: H) {
        self.1 = highlighter;
        self.0.part.require_reprepare();
    }

    /// Get the background color
    ///
    /// Uses the UI theme's error color if applicable.
    pub fn background_color(&self) -> Color {
        if self.0.error_state.is_some() {
            Color::ERROR
        } else {
            self.0.common.background_color()
        }
    }

    /// Set the initial text (inline)
    ///
    /// This method should only be used on a new `Component`.
    #[inline]
    #[must_use]
    pub fn with_text(mut self, text: impl ToString) -> Self {
        debug_assert!(self.0.common.is_unedited());

        self.0.part.text = Rc::new(text.to_string());
        let byte = if self.0.common.wrap { 0 } else { self.0.part.text.len() };
        let index = TextIndex::new(0, byte);
        self.0.common.cursor.set_position(index);
        self
    }

    /// Access the text part
    #[inline]
    pub fn part(&self) -> &Part {
        &self.0.part
    }

    /// Configure component
    #[inline]
    pub fn configure(&mut self, cx: &mut ConfigCx, id: Id) {
        if let Some(ActionResetStatus) = self.0.common.configure(&cx.size_cx(), id) {
            self.0.part.require_reprepare();
        }
        if let Some(_) = self.1.configure(cx) {
            self.0.common.palette = self.1.palette();
            self.0.part.require_reprepare();
        }

        self.prepare_runs();
    }

    fn prepare_runs(&mut self) {
        if self.0.part.status < Status::Shaped {
            self.0.part.prepare_runs(&self.0.common, &mut self.1);
            self.0.common.update_direction(&self.0.part);
        }
    }

    /// Fully prepare text for display
    ///
    /// This method performs all required steps of preparation according to the
    /// [`Status`] (which is advanced to [`Status::Ready`]).
    ///
    /// It is usually preferable to call [`Self::prepare_and_scroll`] after
    /// edits to the text to trigger any required resizing and scrolling.
    #[inline]
    pub fn prepare(&mut self) {
        if self.0.part.is_ready() {
            return;
        }

        self.prepare_runs();
        self.0
            .part
            .prepare_wrap(&self.0.common, self.rect().size.0, false);
    }

    /// Fully prepare text for display, ensuring the cursor is within view
    ///
    /// This method performs all required steps of preparation according to the
    /// [`Status`] (which is advanced to [`Status::Ready`]). This method should
    /// be called after changes to the text, alignment or wrap-width.
    #[inline]
    pub fn prepare_and_scroll(&mut self, cx: &mut EventCx) {
        if !self.0.part.is_ready() {
            if self.0.part.status < Status::Shaped {
                self.0.part.prepare_runs(&self.0.common, &mut self.1);
                self.0.common.update_direction(&self.0.part);
            }

            if self
                .0
                .part
                .prepare_wrap(&self.0.common, self.rect().size.0, false)
            {
                cx.resize();
                self.0.common.set_view_offset_from_cursor(&self.0.part, cx);
            }
            cx.redraw();
        }
    }

    /// Measure required vertical height, wrapping as configured
    ///
    /// Stops after `max_lines`, if provided.
    ///
    /// May partially prepare the text for display, but does not otherwise
    /// modify `self`.
    #[inline]
    pub fn measure_height(&mut self, wrap_width: f32, max_lines: Option<NonZeroUsize>) -> f32 {
        self.prepare_runs();
        self.0.part.forme.measure_height(wrap_width, max_lines)
    }

    /// Implementation of [`Viewport::draw_with_offset`]
    #[inline]
    pub fn draw_with_offset(&self, draw: DrawCx, rect: Rect, offset: Offset) {
        self.0
            .part
            .draw_with_offset(draw, &self.0.common, 0, rect, offset);
    }

    /// Handle an event
    #[inline]
    pub fn handle_event(&mut self, cx: &mut EventCx, event: Event) -> EventAction {
        let action = self.0.common.handle_event(&mut self.0.part, cx, event);
        if action.requires_repreparation() {
            self.prepare_and_scroll(cx);
        } else if action.requires_set_view_offset() {
            self.0.common.set_view_offset_from_cursor(&self.0.part, cx);
        }
        action
    }

    /// Clear the error state
    #[inline]
    pub fn clear_error(&mut self) {
        self.0.error_state = None;
    }
}

impl Part {
    /// Construct an empty part
    ///
    /// This part has no text and no terminating line-break.
    #[inline]
    pub fn empty() -> Self {
        Part {
            rect: Rect::ZERO,
            status: Status::Empty,
            forme: Forme::default(),
            highlight: Default::default(),
            text: Default::default(),
            line_break: LineBreakBytes::NONE,
        }
    }

    /// Construct a part with given text and terminating line-break
    pub fn new(text: impl ToString, line_break: LineBreakBytes) -> Self {
        Part::new_rc(Rc::new(text.to_string()), line_break)
    }

    /// Construct a part with given text and terminating line-break
    #[inline]
    pub fn new_rc(text: Rc<String>, line_break: LineBreakBytes) -> Self {
        Part {
            rect: Rect::ZERO,
            status: Status::Empty,
            forme: Forme::default(),
            highlight: Default::default(),
            text,
            line_break,
        }
    }

    /// Get text contents
    ///
    /// Note that this excludes the terminating line-break: see
    /// [`Self::line_ending`].
    #[inline]
    pub fn as_str(&self) -> &str {
        self.text.as_str()
    }

    /// Get the terminating line break, if any
    ///
    /// Note that this may be empty (usually the last `Part` will have no line
    /// ending).
    #[inline]
    pub fn line_ending(&self) -> &LineBreakBytes {
        &self.line_break
    }

    fn set_cursor(&self, common: &mut Common, p: u32, range: impl Into<CursorRange<usize>>) {
        let range = range.into();
        debug_assert!(range.anchor <= self.as_str().len());
        debug_assert!(range.cursor <= self.as_str().len());
        let anchor = TextIndex::new(p, range.anchor);
        let cursor = TextIndex::new(p, range.cursor);
        common.cursor = CursorRange { anchor, cursor };
    }

    /// Get text contents as a reference to the internal [`Rc`]
    #[inline]
    pub fn text(&self) -> &Rc<String> {
        &self.text
    }

    /// Clone text contents
    ///
    /// Text is stored using [`Rc`] internally.
    #[inline]
    pub fn clone_text(&self) -> Rc<String> {
        Rc::clone(&self.text)
    }

    /// Get the base directionality of the text
    ///
    /// [`Self::prepare_runs`] should be called before this method.
    #[inline]
    pub fn text_is_rtl(&self) -> bool {
        debug_assert!(self.status >= Status::Shaped);
        self.forme.text_is_rtl()
    }

    /// Check whether the text is fully prepared and ready for usage
    #[inline]
    pub fn is_ready(&self) -> bool {
        self.status == Status::Ready
    }

    /// Check the [`Status`] directly
    #[inline]
    pub fn status(&self) -> Status {
        self.status
    }

    /// Force full repreparation of text
    #[inline]
    pub fn require_reprepare(&mut self) {
        self.status = Status::Empty;
    }

    /// Perform run-breaking and shaping
    ///
    /// This represents a high-level step of preparation required before
    /// displaying text: it advances the [`Self::status`] to
    /// [`Status::Shaped`]. This method is safe to call from any status,
    /// though it is suggested to only call when the status is less than
    /// [`Status::Shaped`].
    #[inline]
    pub fn prepare_runs<H: Highlighter>(&mut self, common: &Common, highlighter: &mut H) {
        self.highlight.highlight(&self.text, highlighter);

        let text = self.text.as_str();
        let font_tokens = self.highlight.font_tokens(common.font_size, common.font);
        match self.status {
            Status::Empty => self
                .forme
                .set_text(text, common.direction)
                .with_tokens(font_tokens, true)
                .expect("no suitable font found"),
            _ => return,
        }

        self.status = Status::Shaped;
    }

    /// Get the assigned [`Rect`]
    #[inline]
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// Solve size rules
    pub fn size_rules(&mut self, common: &Common, cx: &SizeCx, axis: AxisInfo) -> SizeRules {
        let rules = if axis.is_horizontal() {
            let mut bound = 0i32;
            if common.wrap {
                let (min, ideal) = cx.wrapped_line_len(TextClass::Editor, common.font_size);
                if self.status >= Status::Shaped {
                    bound = self.forme.measure_width(ideal.cast()).cast_to(Ceil);
                }
                SizeRules::new(bound.min(min), bound.min(ideal), Stretch::Filler)
            } else {
                if self.status >= Status::Shaped {
                    bound = self.forme.measure_width(f32::INFINITY).cast_to(Ceil);
                }
                SizeRules::new(bound, bound, Stretch::Filler)
            }
        } else {
            let wrap_width = common
                .wrap
                .then(|| axis.other().map(|w| w.cast()))
                .flatten()
                .unwrap_or(f32::INFINITY);
            let mut bound = 0i32;
            if self.status >= Status::Shaped {
                bound = self.forme.measure_height(wrap_width, None).cast_to(Ceil);
            }
            SizeRules::new(bound, bound, Stretch::Filler)
        };

        rules.with_margins(cx.text_margins().extract(axis))
    }

    /// Set rect
    ///
    /// This `rect` is stored and available through [`Self::rect`].
    ///
    /// Note that this method does not perform line-wrapping; it is recommended
    /// to call [`Self::prepare_wrap`] before this method.
    ///
    /// Note that editors always use default alignment of content.
    ///
    /// Call [`Common::post_set_rect`] after calling `set_rect` on each part.
    #[inline]
    pub fn set_rect(&mut self, rect: Rect) {
        self.rect = rect;
    }

    /// Directly set the position
    ///
    /// This may be called instead of [`Self::set_rect`] if only `pos` changes.
    #[inline]
    pub fn set_pos(&mut self, pos: Coord) {
        self.rect.pos = pos;
    }

    /// Perform line wrapping and alignment
    ///
    /// This represents a high-level step of preparation required before
    /// displaying text: it advances [`Self::status`] from [`Status::Shaped`]
    /// to [`Status::Ready`].
    ///
    /// `width` is a required input (used for wrapping and alignment). If
    /// `width == 0` or [`Self::status`] is less than [`Status::Shaped`] then
    /// this method aborts (returns `false` without wrapping). Otherwise this
    /// method performs line-wrapping (if required by the existing status or if
    /// `rewrap`) and sets the status to [`Status::Ready`].
    ///
    /// Returns `true` when the size of the bounding-box changes.
    pub fn prepare_wrap(&mut self, common: &Common, width: i32, rewrap: bool) -> bool {
        if self.status < Status::Shaped || width == 0 {
            return false;
        };

        let bb = self.forme.bounding_box();

        if rewrap || self.status == Status::Shaped {
            let align_width = width.cast();
            let wrap_width = if !common.wrap { f32::INFINITY } else { align_width };
            self.forme
                .prepare_lines(wrap_width, align_width, Align::Default);
            self.forme.ensure_non_negative_alignment();
        }

        self.status = Status::Ready;
        bb != self.forme.bounding_box()
    }

    /// Measure required vertical height, wrapping as configured
    ///
    /// Stops after `max_lines`, if provided.
    ///
    /// [`Self::prepare_runs`] should be called before this.
    pub fn measure_height(
        &self,
        wrap_width: f32,
        max_lines: Option<NonZeroUsize>,
    ) -> Result<f32, NotReady> {
        if self.status >= Status::Shaped {
            Ok(self.forme.measure_height(wrap_width, max_lines))
        } else {
            Err(NotReady)
        }
    }

    /// Implementation of [`Viewport::content_size`]
    ///
    /// Returns [`Size::ZERO`] if not prepared.
    pub fn content_size(&self) -> Size {
        if !self.is_ready() {
            return Size::ZERO;
        }

        let (tl, br) = self.forme.bounding_box();
        (Vec2::from(br) - Vec2::from(tl)).cast_to(Ceil)
    }

    /// Implementation of [`Viewport::draw_with_offset`]
    pub fn draw_with_offset(
        &self,
        mut draw: DrawCx,
        common: &Common,
        p: u32,
        rect: Rect,
        offset: Offset,
    ) {
        if !self.is_ready() {
            return;
        }

        let pos = self.rect.pos - offset;
        let range = common.cursor.to_range();
        let range = if p < range.start.part || p > range.end.part {
            0..0
        } else {
            let start = if p == range.start.part {
                range.start.byte
            } else {
                debug_assert!(p > range.start.part);
                0
            };
            let end = if p == range.end.part {
                range.end.byte
            } else {
                debug_assert!(p < range.end.part);
                self.text.len().cast()
            };
            start..end
        };

        let color_tokens = self.highlight.color_tokens();
        let default_colors = TextColors {
            text: common.palette.foreground,
            highlight: None,
        };
        let mut buf = [(0, default_colors); 3];
        let mut vec = vec![];
        let tokens = if range.is_empty() {
            if color_tokens.is_empty() {
                &buf[..1]
            } else {
                color_tokens
            }
        } else if color_tokens.is_empty() {
            buf[1].0 = range.start;
            buf[1].1.text = common.palette.selection_foreground;
            buf[1].1.highlight = Some(common.palette.selection_background);
            buf[2].0 = range.end;
            let r0 = if range.start > 0 { 0 } else { 1 };
            &buf[r0..]
        } else {
            let set_selection_colors = |c: &mut TextColors| {
                if c.text == common.palette.foreground {
                    c.text = common.palette.selection_foreground;
                }
                c.highlight = Some(common.palette.selection_background);
            };

            vec.reserve(color_tokens.len() + 2);
            let mut i = 0;
            let mut change_index = range.start;
            let mut in_selection = false;
            while i < color_tokens.len() {
                let (start, mut colors) = color_tokens[i];
                if start < change_index {
                    if in_selection {
                        set_selection_colors(&mut colors);
                    }
                } else if start == change_index {
                    in_selection = change_index == range.start;
                    if in_selection {
                        set_selection_colors(&mut colors);
                        change_index = range.end;
                    } else {
                        change_index = u32::MAX;
                    }
                } else {
                    let index = change_index;
                    let mut colors = if i > 0 {
                        color_tokens[i - 1].1
                    } else {
                        Default::default()
                    };
                    in_selection = change_index == range.start;
                    if in_selection {
                        change_index = range.end;
                        set_selection_colors(&mut colors);
                    } else {
                        change_index = u32::MAX;
                    };
                    vec.push((index, colors));
                    continue;
                }
                vec.push((start, colors));
                i += 1;
            }
            let last_colors = if i > 0 {
                color_tokens[i - 1].1
            } else {
                Default::default()
            };
            if change_index == range.start {
                let mut colors = last_colors;
                set_selection_colors(&mut colors);
                vec.push((range.start, colors));
                change_index = range.end;
            }
            if change_index == range.end {
                vec.push((range.end, last_colors));
            }
            &vec
        };
        draw.text(pos, rect, &self.forme, tokens);

        let decorations = self.highlight.decorations();
        if !decorations.is_empty() {
            draw.decorate_text(pos, rect, &self.forme, decorations);
        }

        if let CurrentAction::ImePreedit { part, edit_range } = common.current.clone()
            && part == p
            && !edit_range.is_empty()
        {
            let tokens = [
                Default::default(),
                (edit_range.start, text::Decoration {
                    dec: text::DecorationType::Underline,
                    ..Default::default()
                }),
                (edit_range.end, Default::default()),
            ];
            let r0 = if edit_range.start > 0 { 0 } else { 1 };
            draw.decorate_text(pos, rect, &self.forme, &tokens[r0..]);
        }

        if !common.read_only
            && p == common.cursor.cursor.part
            && draw.ev_state().has_input_focus(&common.id) == Some(true)
        {
            draw.text_cursor(
                pos,
                rect,
                &self.forme,
                common.cursor.cursor.byte(),
                common.palette.cursor,
            );
        }
    }

    /// Replace a section of text
    #[inline]
    fn replace_range(&mut self, range: Range<usize>, replace_with: &str) {
        debug_assert!(range.start <= range.end);
        debug_assert!(range.end <= self.as_str().len());
        Rc::make_mut(&mut self.text).replace_range(range, replace_with);
        self.require_reprepare();
    }

    /// Clean up IME state
    ///
    /// One should also call [`EventCx::cancel_ime_focus`] unless this is
    /// implied.
    #[must_use]
    fn clear_ime(&mut self, common: &mut Common, p: u32) -> Option<ActionPrepare> {
        if common.current.is_ime_enabled() {
            let action = std::mem::replace(&mut common.current, CurrentAction::None);
            if let CurrentAction::ImePreedit { part, edit_range } = action {
                debug_assert_eq!(part, p);

                if !edit_range.is_empty() {
                    let range = edit_range.clone();
                    self.set_cursor(common, p, usize::conv(range.start));
                    self.replace_range(range.cast(), "");
                    return Some(ActionPrepare);
                }
            }
        }

        None
    }

    /// Get surrounding text
    ///
    /// There should be no pre-edit when calling this.
    fn ime_surrounding_text(&self, mut sel: CursorRange<usize>) -> Option<ImeSurroundingText> {
        const MAX_TEXT_BYTES: usize = ImeSurroundingText::MAX_TEXT_BYTES;
        let text = self.as_str();

        let mut start = 0;
        let mut end = text.len();
        if text.len() > MAX_TEXT_BYTES {
            let range_start = sel.cursor.min(sel.anchor);
            if range_start > MAX_TEXT_BYTES / 2 {
                start = text.floor_char_boundary(range_start - MAX_TEXT_BYTES / 4);
                sel.cursor -= start;
                sel.anchor -= start;
            }

            if end - start > MAX_TEXT_BYTES {
                end = text.floor_char_boundary(start + MAX_TEXT_BYTES);
            }
        }

        let text = text[start..end].to_string();
        match ImeSurroundingText::new(text, sel.cursor, sel.anchor) {
            Ok(result) => Some(result),
            Err(err) => {
                debug_assert!(false, "ImeSurroundingText error: {err:?}");
                None
            }
        }
    }

    /// Call to set IME position only while IME is active
    fn set_ime_cursor_area(&self, common: &Common, cx: &mut EventState, range: Range<usize>) {
        if !self.is_ready() {
            return;
        }

        let (m1, m2);
        if range.is_empty() {
            let mut iter = self.forme.text_glyph_pos(range.start);
            m1 = iter.next();
            m2 = iter.next();
        } else {
            m1 = self.forme.text_glyph_pos(range.start).next_back();
            m2 = self.forme.text_glyph_pos(range.end).next();
        }

        let rect = if let Some((c1, c2)) = m1.zip(m2) {
            let left = c1.pos.0.min(c2.pos.0);
            let right = c1.pos.0.max(c2.pos.0);
            let top = (c1.pos.1 - c1.ascent).min(c2.pos.1 - c2.ascent);
            let bottom = (c1.pos.1 - c1.descent).max(c2.pos.1 - c2.ascent);
            let p1 = Vec2(left, top).cast_to(Floor);
            let p2 = Vec2(right, bottom).cast_to(Ceil);
            Rect::from_coords(p1, p2)
        } else if let Some(c) = m1.or(m2) {
            let p1 = Vec2(c.pos.0, c.pos.1 - c.ascent).cast_to(Floor);
            let p2 = Vec2(c.pos.0, c.pos.1 - c.descent).cast_to(Ceil);
            Rect::from_coords(p1, p2)
        } else {
            return;
        };

        cx.set_ime_cursor_area(&common.id, rect + Offset::conv(self.rect.pos));
    }

    /// Handle IME methods on a given `Part`.
    ///
    /// Note: this method never reads the cursor and all variants other than
    /// `Enabled` or `Disabled` set the cursor.
    fn handle_ime(
        &mut self,
        common: &mut Common,
        cx: &mut EventCx,
        p: u32,
        event: Ime,
    ) -> EventAction {
        match event {
            Ime::Enabled => return EventAction::Unused,
            Ime::Disabled => {
                let action = self.clear_ime(common, p);
                return if !common.has_key_focus {
                    EventAction::FocusLost {
                        preedit: action.is_some(),
                    }
                } else if let Some(_) = action {
                    EventAction::Preedit
                } else {
                    EventAction::Used
                };
            }
            _ => (),
        }

        let mut edit_range: Range<usize> = match common.current.clone() {
            CurrentAction::ImePreedit { part, edit_range } => {
                debug_assert_eq!(part, p);
                edit_range.cast()
            }
            _ => {
                log::warn!("Received {event:?} without CurrentAction::ImePreedit");
                return EventAction::Used;
            }
        };

        match event {
            Ime::Enabled | Ime::Disabled => unreachable!(),
            Ime::Preedit { text, cursor } => {
                self.replace_range(edit_range.clone(), text);
                edit_range.end = edit_range.start + text.len();
                let sel = if let Some((start, end)) = cursor {
                    CursorRange {
                        anchor: edit_range.start + start,
                        cursor: edit_range.start + end,
                    }
                } else {
                    CursorRange::from(edit_range.start + text.len())
                };
                self.set_cursor(common, p, sel);

                common.current = CurrentAction::ImePreedit {
                    part: p,
                    edit_range: edit_range.cast(),
                };
                common.edit_x_coord = None;
                EventAction::Preedit
            }
            Ime::Commit { text } => {
                self.replace_range(edit_range.clone(), text);
                let cursor = edit_range.start + text.len();
                self.set_cursor(common, p, cursor);

                common.current = CurrentAction::ImeStart(p);
                common.edit_x_coord = None;
                EventAction::Edit {
                    is_key_input: false,
                    range: TextIndex::new(p, edit_range.start)..TextIndex::new(p, cursor),
                }
            }
            Ime::DeleteSurrounding {
                before_bytes,
                after_bytes,
            } => {
                // Note that the pre-edit is cleared and selection is empty.
                // We assume that an IME calling Ime::DeleteSurrounding which
                // has a pre-edit will call Ime::Preedit afterwards.
                debug_assert!(edit_range.is_empty());

                let start = edit_range.start.saturating_sub(before_bytes);
                let start = self.as_str().floor_char_boundary(start);
                let end = edit_range.end.saturating_add(after_bytes);
                let end = self.as_str().ceil_char_boundary(end);

                self.replace_range(start..end, "");
                self.set_cursor(common, p, start..start);
                common.current = CurrentAction::ImeStart(p);
                common.edit_x_coord = None;

                if let Some(text) = self.ime_surrounding_text((start..start).into()) {
                    cx.update_ime_surrounding_text(&common.id, text);
                }

                EventAction::Edit {
                    is_key_input: false,
                    range: TextIndex::new(p, start)..TextIndex::new(p, start),
                }
            }
        }
    }
}

impl<'a> Extend<&'a Part> for String {
    fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = &'a Part>,
    {
        for part in iter {
            self.push_str(part.as_str());
            self.push_str(part.line_ending().as_str());
        }
    }
}

impl<'a> FromIterator<&'a Part> for String {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = &'a Part>,
    {
        let mut s = String::new();
        s.extend(iter);
        s
    }
}

impl Common {
    fn validate_range(&self, parts: &impl PartList, range: Range<TextIndex>) {
        debug_assert!(range.start <= range.end);
        debug_assert!(range.end.part() < parts.len());
        debug_assert!(range.start.byte() <= parts.get(range.start.part()).as_str().len());
        debug_assert!(range.end.byte() <= parts.get(range.end.part()).as_str().len());
    }

    /// Replace a section of text
    ///
    /// Returns the index of the end of the replacement.
    #[inline]
    fn replace_range(
        &mut self,
        parts: &mut impl PartList,
        range: Range<TextIndex>,
        replacement: &str,
    ) -> TextIndex {
        if !parts.variable_length() {
            debug_assert!(range.start.part == 0 && range.end.part == 0);
            let part = parts.get_mut(0);
            let range = range.start.byte()..range.end.byte();
            part.replace_range(range.clone(), replacement);
            return TextIndex::new(0, range.start + replacement.len());
        }

        let (mut p_end, b_end) = if range.end.part() < parts.len() {
            (range.end.part(), range.end.byte())
        } else {
            debug_assert!(false);
            let p_end = parts.len() - 1;
            let b_end = parts.get(p_end).text.len();
            (p_end, b_end)
        };

        let mut p = range.start.part();
        let mut b_start = range.start.byte();
        debug_assert!(b_start <= parts.get(p).text.len());
        if p > p_end || p == p_end && b_start > b_end {
            debug_assert!(false);
            p = p_end;
            b_start = b_end;
        }

        // Break the input text into lines.
        let mut lines = kas::text::Lines::new(replacement);
        let (mut line, mut lb) = lines.next().unwrap_or(("", LineBreakBytes::NONE));

        // Iterate over all but the last line of the input text:
        for next_line in lines {
            if p < p_end {
                let part = parts.get_mut(p);
                let end = part.text.len();
                part.replace_range(b_start..end, line);
                part.line_break = lb;
            } else {
                // p == p_end: we preserve the last part for now
                let mut part = Part::new(line, lb);
                if b_start > 0 {
                    let first_part = parts.get(p);
                    debug_assert!(b_start <= first_part.text.len());
                    let end = first_part.text.len().min(b_start);
                    part.replace_range(0..0, &first_part.as_str()[..end]);
                }
                parts.insert(p, part);
                p_end += 1;
            }

            p += 1;
            b_start = 0;
            (line, lb) = next_line;
        }

        // The last line should never have a terminating line-break
        debug_assert!(lb.is_none());

        // Handle the last input line slightly differently to the above loop
        let last_line_end = if b_start > 0 {
            // Note that b_start > 0 implies p was not advanced yet
            debug_assert_eq!(p, range.start.part());

            if p == p_end {
                let part = parts.get_mut(p);
                debug_assert!(b_end <= part.text.len());
                let end = b_end.min(part.text.len());

                part.replace_range(b_start..end, line);
                b_start + line.len()
            } else {
                let part = parts.get_mut(p);
                debug_assert!(b_start <= part.text.len());
                let p0_text = part.text.clone();
                let p0_end = part.text.len().min(b_start);

                parts.delete(p..p_end);

                let part = parts.get_mut(p);
                debug_assert!(b_end <= part.text.len());
                let end = b_end.min(part.text.len());
                part.replace_range(0..end, &p0_text[..p0_end]);
                part.replace_range(p0_end..p0_end, line);
                p0_end + line.len()
            }
        } else {
            debug_assert!(p <= p_end && b_start == 0);
            parts.delete(p..p_end);

            let part = parts.get_mut(p);
            debug_assert!(b_end <= part.text.len());
            let end = b_end.min(part.text.len());
            part.replace_range(0..end, line);
            line.len()
        };

        TextIndex::new(p, last_line_end)
    }

    fn copy_selection_to_string(&self, parts: &impl PartList) -> String {
        let range = self.cursor.to_range();
        if range.start.part == range.end.part {
            let p = range.start.part();
            return parts.get(p).as_str()[range.start.byte()..range.end.byte()].to_string();
        }

        let (p_start, p_end) = (range.start.part(), range.end.part());
        let mut c = range.end.byte();
        for p in p_start..p_end {
            c += parts.get(p).as_str().len();
        }
        c -= range.start.byte();

        let mut s = String::with_capacity(c);
        s.push_str(&parts.get(p_start).as_str()[range.start.byte()..]);
        s.push('\n');
        for p in p_start + 1..p_end {
            s.push_str(parts.get(p).as_str());
            s.push('\n');
        }
        if range.end.byte > 0 {
            s.push_str(&parts.get(p_end).as_str()[..range.end.byte()]);
        }

        s
    }

    /// The restriction of the selection to a single part at the cursor
    ///
    /// Returns the `part` index and cursor range within that part.
    fn part_subset_of_selection(&self, parts: &impl PartList) -> (u32, CursorRange<usize>) {
        let p = self.cursor.cursor.part();
        let cursor = self.cursor.cursor.byte();
        let anchor = if self.cursor.cursor.part == self.cursor.anchor.part {
            self.cursor.anchor.byte()
        } else if self.cursor.cursor.part < self.cursor.anchor.part {
            parts.get(p).as_str().len()
        } else {
            0
        };
        (p, CursorRange { cursor, anchor })
    }

    /// Get the [`TextIndex`] nearest to `coord` within `parts`
    fn text_index_nearest(&self, parts: &impl PartList, coord: Coord) -> TextIndex {
        let mut l_bound = 0;
        let mut u_bound = parts.len();
        let mut p = self.cursor.cursor.part();
        let mut best_dist = i32::MAX;
        let mut best_p = p;
        loop {
            let part = parts.get(p);
            debug_assert!(part.is_ready());
            let (y0, y1) = (part.rect.pos.1, part.rect.pos2().1 - 1);

            let dist = y0.saturating_sub(coord.1).max(coord.1.saturating_sub(y1));
            if dist < best_dist {
                best_dist = dist;
                best_p = p;
            }

            if coord.1 < y0 {
                u_bound = p;
            } else if y1 < coord.1 {
                l_bound = p;
            }
            let q = l_bound + (u_bound - l_bound) / 2;
            if p == q {
                break;
            } else {
                p = q;
            }
        }

        let part = parts.get(best_p);
        let rel_pos = (coord - part.rect().pos).cast();
        let byte = part.forme.text_index_nearest(rel_pos);
        debug_assert!(byte <= part.as_str().len());
        let index = TextIndex::new(best_p, byte);
        self.validate_range(parts, index..index);
        index
    }

    /// Get the part used by IME operations
    fn ime_part<'p>(&self, parts: &'p mut impl PartList) -> Option<(u32, &'p mut Part)> {
        if let Some(p) = self.current.ime_part() {
            Some((p, parts.get_mut(p)))
        } else {
            None
        }
    }

    /// Call after `set_rect` to update the IME cursor rect
    pub fn post_set_rect(&self, parts: &impl PartList, cx: &mut EventState) {
        match self.current.clone() {
            CurrentAction::ImeStart(part) => {
                let p = self.cursor.cursor.part();
                debug_assert_eq!(part, p);
                let b = self.cursor.cursor.byte();
                parts.get(p).set_ime_cursor_area(self, cx, b..b);
            }
            CurrentAction::ImePreedit { part, edit_range } => {
                parts
                    .get(part)
                    .set_ime_cursor_area(self, cx, edit_range.cast());
            }
            _ => (),
        }
    }

    /// Handle an event
    ///
    /// If [`EventAction::requires_repreparation`] then the caller **must**
    /// re-prepare and position each part (see e.g.
    /// [`Component::prepare_and_scroll`]). If otherwise
    /// [`EventAction::requires_set_view_offset`] then the caller should call
    /// [`Common::set_view_offset_from_cursor`]. (In both cases, a redraw
    /// should be requested; this may happen as a side-effect of calling one of
    /// the methods mentioned here.)
    //
    // TODO(opt): should we use dyn PartList to reduce code size?
    pub fn handle_event(
        &mut self,
        parts: &mut impl PartList,
        cx: &mut EventCx,
        event: Event,
    ) -> EventAction {
        match event {
            Event::NavFocus(source) if source == FocusSource::Key => {
                self.request_input_focus(parts, cx, source);
                EventAction::Used
            }
            Event::NavFocus(_) => EventAction::Used,
            Event::LostNavFocus => EventAction::Used,
            Event::SelFocus(source) => {
                if source == FocusSource::Pointer {
                    self.set_primary(parts, cx);
                }

                EventAction::Used
            }
            Event::KeyFocus => {
                self.has_key_focus = true;
                EventAction::FocusGained
            }
            Event::LostKeyFocus => {
                self.has_key_focus = false;
                cx.redraw();
                if !self.current.is_ime_enabled() {
                    EventAction::FocusLost { preedit: false }
                } else {
                    EventAction::Used
                }
            }
            Event::LostSelFocus => {
                let action = self.cancel_current_action(parts, cx);

                if !self.cursor.is_empty() {
                    self.save_undo_state(parts, EditOp::Cursor);
                    self.cursor.clear_selection();
                    cx.redraw();
                }

                if action.is_some() {
                    EventAction::Preedit
                } else {
                    EventAction::Used
                }
            }
            Event::DataTransfer { id, value } => {
                if let CurrentAction::Paste { id: id2, source } = &self.current
                    && *id2 == id
                    && value.type_().matches(&TypeHint::Plaintext)
                    && let Ok(value) = value.try_as_string()
                {
                    let source = *source;
                    self.current = CurrentAction::None;

                    let range = {
                        let mut end = value.len();
                        if !self.wrap {
                            // We cut the content short on control characters and
                            // ignore them (preventing line-breaks and ignoring any
                            // actions such as recursive-paste).
                            for (i, c) in value.char_indices() {
                                if c < '\u{20}' || ('\u{7f}'..='\u{9f}').contains(&c) {
                                    end = i;
                                    break;
                                }
                            }
                        }
                        0..end
                    };

                    let selection = self.cursor.to_range();
                    self.save_undo_state(parts, EditOp::Replace);
                    let cursor = self.replace_range(parts, selection.clone(), &value[range]);
                    self.set_cursor_(parts, cursor);

                    self.request_input_focus(parts, cx, source);

                    EventAction::Edit {
                        is_key_input: false,
                        range: selection.start..cursor,
                    }
                } else {
                    log::warn!("Unexpected data transfer");
                    EventAction::Used
                }
            }
            Event::Command(cmd, code) => self
                .cmd_action(parts, cx, cmd, code)
                .unwrap_or(EventAction::Used),
            Event::Key(event, false) if event.state == ElementState::Pressed && !self.read_only => {
                if let Some(text) = &event.text {
                    // Virtual keyboards may hit this case so we should handle it:
                    let update_ime = matches!(&self.current, CurrentAction::ImeStart(_));
                    if !update_ime {
                        // Do not attempt to handle other keyboard/IME interactions
                        let _ = self.cancel_current_action(parts, cx);
                    }

                    let selection = self.cursor.to_range();
                    self.save_undo_state(parts, EditOp::KeyInput);

                    let end = self.replace_range(parts, selection.clone(), text);
                    self.set_cursor_(parts, end);
                    self.edit_x_coord = None;

                    if update_ime {
                        let p = self.cursor.cursor.part();
                        self.current = CurrentAction::ImeStart(p);
                        let b = end.byte();
                        if let Some(text) = parts.get(p).ime_surrounding_text((b..b).into()) {
                            cx.update_ime_surrounding_text(&self.id, text);
                        }
                    }

                    EventAction::Edit {
                        is_key_input: true,
                        range: selection.start..end,
                    }
                } else {
                    let opt_cmd = cx
                        .config()
                        .shortcuts()
                        .try_match_event(cx.modifiers(), event);
                    if let Some(cmd) = opt_cmd {
                        match self.cmd_action(parts, cx, cmd, Some(event.physical_key)) {
                            Ok(action) => action,
                            Err(NotReady) => EventAction::Used,
                        }
                    } else {
                        EventAction::Unused
                    }
                }
            }
            Event::Ime(ime) => {
                let mut p = self.cursor.cursor.part();
                if !self.current.is_ime_enabled() {
                    if self.current == CurrentAction::Selection {
                        cx.cancel_ime_focus(&self.id);
                    } else if ime == Ime::Enabled {
                        let (p, sel) = self.part_subset_of_selection(parts);
                        self.current = CurrentAction::ImeStart(p);
                        parts.get(p).set_ime_cursor_area(self, cx, sel.to_range());
                    }
                    return EventAction::Used;
                }

                let opt_opt_op = match ime {
                    Ime::Enabled | Ime::Disabled => None,
                    Ime::Preedit { text, .. }
                        if text.is_empty()
                            && matches!(&self.current, CurrentAction::ImeStart(_)) =>
                    {
                        // We may receive an empty pre-edit immediately after
                        // activating an IME; in this case the only effect would
                        // be to clear an existing selection.
                        return EventAction::Used;
                    }
                    _ if !self.cursor.is_empty() => Some(Some(EditOp::Replace)),
                    Ime::Preedit { .. } => Some(None),
                    Ime::DeleteSurrounding { .. } => Some(Some(EditOp::Replace)),
                    Ime::Commit { .. } => Some(Some(EditOp::Ime)),
                };

                if let Some(opt_op) = opt_opt_op {
                    if let CurrentAction::ImePreedit { part, edit_range } = &mut self.current {
                        debug_assert_eq!(p, *part);
                        // Clear pre-edit before saving undo state.
                        parts
                            .get_mut(p)
                            .replace_range(edit_range.clone().cast(), "");
                        let b = edit_range.start;
                        *edit_range = b..b;
                        self.set_cursor_(parts, TextIndex::new(p, b));
                    }

                    if let Some(op) = opt_op {
                        self.save_undo_state(parts, op);
                    }

                    if let CurrentAction::ImeStart(part) = &self.current {
                        debug_assert_eq!(p, *part);

                        if !self.cursor.is_empty() {
                            // Remove selection contents before starting IME edit.
                            let cursor = self.replace_range(parts, self.cursor.to_range(), "");
                            p = cursor.part();
                            self.set_cursor_(parts, cursor);
                        }

                        let b = self.cursor.cursor.byte;
                        self.current = CurrentAction::ImePreedit {
                            part: p,
                            edit_range: b..b,
                        };
                    }

                    // This is an active IME event: the result of handle_ime
                    // will have EventAction::requires_repreparation() -> true.
                }

                parts.get_mut(p).handle_ime(self, cx, p, ime)
            }
            Event::PressStart(press) if press.is_tertiary() && !self.read_only => {
                press.grab_click(self.id.clone()).complete(cx).into()
            }
            Event::PressEnd { press, .. } if press.is_tertiary() && !self.read_only => {
                let mut cursor = self.text_index_nearest(parts, press.coord);
                if let CurrentAction::ImePreedit { part, edit_range } = &self.current
                    && *part == cursor.part
                {
                    if cursor.byte >= edit_range.end {
                        cursor.byte -= edit_range.end - edit_range.start;
                    } else if cursor.byte > edit_range.start {
                        cursor.byte = edit_range.start;
                    }
                }
                let preedit = self.cancel_current_action(parts, cx).is_some();

                self.save_undo_state(parts, EditOp::Cursor);
                self.set_cursor_(parts, cursor);
                if let Some(id) = cx.get_primary_plain_text(self.id.clone()) {
                    let source = FocusSource::Pointer;
                    self.current = CurrentAction::Paste { id, source };
                }

                EventAction::Cursor { preedit }
            }
            event => match self.input_handler.handle(cx, self.id.clone(), event) {
                TextInputAction::Used => EventAction::Used,
                TextInputAction::Unused => EventAction::Unused,
                TextInputAction::PressStart {
                    coord,
                    clear,
                    repeats,
                } => {
                    // Get the cursor position now, before clearing the pre-edit:
                    let mut cursor = self.text_index_nearest(parts, coord);

                    let action = if let Some((p, part)) = self.ime_part(parts) {
                        cx.cancel_ime_focus(&self.id);
                        if cursor.part == p
                            && let CurrentAction::ImePreedit { edit_range, .. } =
                                self.current.clone()
                        {
                            // Adjust the cursor now if in/after the pre-edit:
                            if cursor.byte >= edit_range.end {
                                cursor.byte -= edit_range.end.saturating_sub(edit_range.start);
                            } else if cursor.byte > edit_range.start {
                                cursor.byte = edit_range.start;
                            }
                        }
                        part.clear_ime(self, p)
                    } else {
                        None
                    };
                    self.save_undo_state(parts, EditOp::Cursor);
                    self.current = CurrentAction::Selection;

                    let mut anchor = if clear { cursor } else { self.cursor.anchor };

                    if repeats > 1 {
                        if anchor.part == cursor.part {
                            let part = parts.get(cursor.part());
                            let r = TextInput::expand_range(
                                part.text.as_str(),
                                CursorRange::from(anchor.byte()..cursor.byte()),
                                (repeats >= 3)
                                    .then_some(&|index| part.forme.find_line(index).map(|r| r.1)),
                            );
                            anchor.byte = r.anchor.cast();
                            cursor.byte = r.cursor.cast();
                        } else {
                            // TODO: anchor and cursor use different parts; expand separately then recombine
                        }
                    }
                    self.set_cursor_(parts, CursorRange::from(anchor..cursor));

                    // Request only key (not IME) focus:
                    cx.request_key_focus(self.id.clone(), FocusSource::Pointer);

                    EventAction::Cursor {
                        preedit: action.is_some(),
                    }
                }
                TextInputAction::PressMove { coord, repeats } => {
                    if self.current != CurrentAction::Selection {
                        return EventAction::Used;
                    }

                    let mut anchor = self.cursor.anchor;
                    let mut cursor = self.cursor.cursor;
                    let index = self.text_index_nearest(parts, coord);
                    if index.part == anchor.part && index.part == cursor.part {
                        let part = parts.get(index.part());
                        let r = TextInput::adjust_range(
                            part.text.as_str(),
                            CursorRange::from(anchor.byte()..cursor.byte()),
                            index.byte(),
                            repeats,
                            Some(&|index| part.forme.find_line(index).map(|r| r.1)),
                        );
                        anchor.byte = r.anchor.cast();
                        cursor.byte = r.cursor.cast();
                    } else {
                        // TODO
                        cursor = index;
                    }
                    self.set_cursor_(parts, CursorRange::from(anchor..cursor));
                    EventAction::Cursor { preedit: false }
                }
                TextInputAction::PressEnd { coord } => {
                    let mut opt_index = if !self.current.is_selecting() {
                        Some(self.text_index_nearest(parts, coord))
                    } else {
                        None
                    };

                    // Virtual keyboards may hit this case so we should handle it:
                    let update_ime = matches!(&self.current, CurrentAction::ImeStart(_));
                    let action = if !update_ime && let Some((p, part)) = self.ime_part(parts) {
                        cx.cancel_ime_focus(&self.id);
                        if let Some(index) = opt_index.as_mut()
                            && let CurrentAction::ImePreedit { edit_range, .. } = &self.current
                            && index.part == p
                        {
                            if index.byte >= edit_range.end {
                                index.byte -= edit_range.end - edit_range.start;
                            } else if index.byte > edit_range.start {
                                index.byte = edit_range.start;
                            }
                        }
                        part.clear_ime(self, p)
                    } else {
                        None
                    };

                    self.save_undo_state(parts, EditOp::Cursor);
                    if let Some(index) = opt_index {
                        self.set_cursor_(parts, index);
                    } else {
                        self.set_primary(parts, cx);
                    }
                    self.current = CurrentAction::None;

                    if update_ime && let Some(index) = opt_index {
                        self.current = CurrentAction::ImeStart(index.part);
                        let b = index.byte();
                        if let Some(text) =
                            parts.get(index.part).ime_surrounding_text((b..b).into())
                        {
                            cx.update_ime_surrounding_text(&self.id, text);
                        }
                    } else {
                        self.request_input_focus(parts, cx, FocusSource::Pointer);
                    }

                    if action.is_some() {
                        EventAction::Preedit
                    } else {
                        EventAction::Used
                    }
                }
            },
        }
    }

    /// Cancel on-going selection, paste and IME actions
    ///
    /// This should be called to abort the current action. When handling an
    /// event [`Self::request_input_focus`] should be called afterwards.
    #[must_use]
    fn cancel_current_action(
        &mut self,
        parts: &mut impl PartList,
        cx: &mut EventState,
    ) -> Option<ActionPrepare> {
        let mut action = None;
        if self.current == CurrentAction::Selection {
            self.input_handler.stop_selecting();
        } else if let Some((p, part)) = self.ime_part(parts) {
            cx.cancel_ime_focus(&self.id);
            action = part.clear_ime(self, p);
        }

        self.current = CurrentAction::None;
        action
    }

    /// Call before an edit to save the editor's state
    ///
    /// Where `op` is mergeable (see [`EditOp`] docs), the current editor
    /// contents are saved to the undo stack. Note that this doesn't always
    /// create a new node on the undo stack: when the contents that of the
    /// current item on the undo stack, this item is updated (i.e. the new
    /// cursor position is saved) instead of creating a new item. Note also that
    /// stack items are saved as late as possible: cursor motion does not by
    /// itself create a new item on the stack, but does ensure that the next
    /// edit operation is not mergeable with the previous operation.
    ///
    /// The IME pre-edit should be cleared before calling this method.
    fn save_undo_state(&mut self, parts: &impl PartList, op: EditOp) {
        if self.last_is_mergeable && self.last_edit == op && op.is_mergeable() {
            return;
        } else if op == EditOp::Cursor {
            self.last_is_mergeable = false;
            return;
        }

        self.last_edit = op;
        self.last_is_mergeable = true;

        // Update the current snapshot where text contents are equal
        let item = StackItem {
            texts: parts
                .iter()
                .map(|part| (part.clone_text(), part.line_break))
                .collect(),
            cursor: self.cursor,
        };
        if let Some(current) = self.undo_stack.current_mut()
            && current.texts.len() == item.texts.len()
            && current
                .texts
                .iter()
                .zip(&item.texts)
                .all(|((a, al), (b, bl))| al == bl && (Rc::ptr_eq(a, b) || a == b))
        {
            current.cursor = item.cursor;
        } else {
            self.undo_stack.try_push(item);
        }
    }

    /// Apply an undo/redo op and return the range affected
    ///
    /// Note that the range is not tight.
    fn apply_undo_redo(
        &mut self,
        parts: &mut impl PartList,
        redo: bool,
    ) -> Option<Range<TextIndex>> {
        self.save_undo_state(parts, EditOp::Replace);
        self.last_is_mergeable = false;
        let item = self.undo_stack.undo_or_redo(redo)?;

        let current_len = parts.len();
        let target_len: u32 = item.texts.len().cast();
        let matches = |part: &Part, (text, lb): &(Rc<String>, LineBreakBytes)| {
            Rc::ptr_eq(&part.text, text) && part.line_break == *lb
        };
        let mut start = 0;
        while start < current_len.min(target_len)
            && matches(parts.get(start), &item.texts[usize::conv(start)])
        {
            start += 1;
        }
        let mut current_end = current_len;
        let mut target_end = target_len;
        while current_end > start
            && target_end > start
            && matches(
                parts.get(current_end - 1),
                &item.texts[usize::conv(target_end - 1)],
            )
        {
            current_end -= 1;
            target_end -= 1;
        }

        if current_end > target_end {
            parts.delete(target_end..current_end);
            current_end = target_end;
        }
        for p in start..target_end {
            let (text, lb) = &item.texts[usize::conv(p)];
            if p >= current_end {
                parts.insert(p, Part::new_rc(Rc::clone(text), *lb));
            } else {
                let part = parts.get_mut(p);
                if !Rc::ptr_eq(&part.text, text) || part.line_break != *lb {
                    part.text = Rc::clone(text);
                    part.line_break = *lb;
                    part.status = Status::Empty;
                }
            }
        }

        let cursor = item.cursor;
        self.edit_x_coord = None;
        self.set_cursor_(parts, cursor);

        Some(TextIndex::new(start, 0)..TextIndex::new(target_end, 0))
    }

    /// Undo or redo an edit, cancelling any ongoing input action.
    ///
    /// If this returns `Some(action)`, the caller must re-prepare the parts and
    /// request a redraw. This does not call any widget edit handler.
    pub fn undo_or_redo(
        &mut self,
        parts: &mut impl PartList,
        cx: &mut EventState,
        redo: bool,
    ) -> Option<ActionPrepare> {
        let action = self.cancel_current_action(parts, cx);
        self.apply_undo_redo(parts, redo)
            .map(|_| ActionPrepare)
            .or(action)
    }

    /// Request key and IME focus
    fn request_input_focus(
        &self,
        parts: &mut impl PartList,
        cx: &mut EventCx,
        source: FocusSource,
    ) {
        if !self.current.is_ime_enabled() && !self.current.is_selecting() {
            let hint = Default::default();
            let purpose = ImePurpose::Normal;
            cx.request_ime_focus(self.id.clone(), source, hint, purpose, || {
                let (p, sel) = self.part_subset_of_selection(parts);
                parts.get(p).ime_surrounding_text(sel)
            });
        }
    }

    /// Drive action of a [`Command`]
    fn cmd_action(
        &mut self,
        parts: &mut impl PartList,
        cx: &mut EventCx,
        mut cmd: Command,
        code: Option<PhysicalKey>,
    ) -> Result<EventAction, NotReady> {
        // Virtual keyboards may hit this case so we should handle it:
        let mut update_ime = false;
        match &self.current {
            CurrentAction::None | CurrentAction::Paste { .. } => (),
            CurrentAction::ImeStart(_) => update_ime = true,
            CurrentAction::ImePreedit { .. } => {
                return match cmd {
                    Command::Escape | Command::Deselect => {
                        let _ = self.cancel_current_action(parts, cx);
                        Ok(EventAction::Preedit)
                    }
                    _ => Ok(EventAction::Unused),
                };
            }
            CurrentAction::Selection => {
                self.input_handler.stop_selecting();
            }
        }

        let editable = !self.read_only;
        let mut shift = cx.modifiers().shift_key();
        let default_line_break = self.default_line_break;
        let cursor = self.cursor.cursor;
        let c_byte = cursor.byte();
        let c_p = cursor.part();
        let c_part = parts.get(c_p);
        debug_assert!(c_part.is_ready());
        let c_part_len = c_part.as_str().len();
        let num_parts = parts.len();
        let multi_line = self.wrap;
        let selection = self.cursor.to_range();
        let have_sel = selection.end > selection.start;

        // TODO(opt): this doesn't currently impl DoubleEndedIterator; use when this is implemented
        let grapheme_segmenter = GraphemeClusterSegmenter::new();
        let next_grapheme_boundary = |text: &str, index| {
            grapheme_segmenter
                .segment_str(&text[index..])
                .nth(1)
                .map(|i| i + index)
                .unwrap_or(text.len())
        };
        let prev_grapheme_boundary = |text: &str, index| {
            let mut iter = grapheme_segmenter.segment_str(&text[..index]);
            let ab = iter.next().zip(iter.next());
            let Some((mut a, mut b)) = ab else { return 0 };
            for item in iter {
                a = b;
                b = item;
            }
            a
        };

        fn word_iter<'s>(text: &'s str) -> impl Iterator<Item = usize> {
            use props::GeneralCategory as GC;

            struct Iter<'s> {
                text: &'s str,
                iter: GraphemeClusterBreakIterator<'static, 's, Utf8>,
                prev_cat: GC,
            }

            impl<'s> Iterator for Iter<'s> {
                type Item = usize;

                fn next(&mut self) -> Option<usize> {
                    // https://www.unicode.org/versions/Unicode16.0.0/core-spec/chapter-4/#G134153
                    let category = CodePointMapData::<GC>::new();
                    // Spaces and control codes:
                    let is_space_like = |cat| matches!(cat, GC::Zs | GC::Zl | GC::Zp | GC::Cc);
                    // Letters and numbers:
                    let is_letter_like = |cat| {
                        matches!(
                            cat,
                            GC::Lu
                                | GC::Ll
                                | GC::Lt
                                | GC::Lm
                                | GC::Lo
                                | GC::Mn
                                | GC::Mc
                                | GC::Me
                                | GC::Nd
                                | GC::Nl
                                | GC::No
                        )
                    };
                    // Punctuation, operators, dashes, symbols
                    // This excludes Pc (connectors) and Ps, Pe (brackets)
                    let is_punct = |cat| {
                        matches!(
                            cat,
                            GC::Pd | GC::Pi | GC::Pf | GC::Po | GC::Sm | GC::Sc | GC::Sk | GC::So
                        )
                    };

                    while let Some(i) = self.iter.next() {
                        let Some(c) = self.text[i..].chars().next() else {
                            return Some(i);
                        };
                        let cat = category.get(c);
                        let prev = self.prev_cat;
                        self.prev_cat = cat;

                        match (prev, cat) {
                            (a, b) if a == b || is_space_like(b) => continue,
                            (a, _) if is_space_like(a) => (),
                            (a, b) if !is_letter_like(a) && is_letter_like(b) => (),
                            (a, b) if is_letter_like(a) && is_punct(b) => (),
                            (prev, GC::UppercaseLetter | GC::TitlecaseLetter)
                                if prev != GC::UppercaseLetter => {}
                            (GC::Ps, _) => (),
                            (_, GC::Pe) => (),
                            _ => continue,
                        }
                        return Some(i);
                    }

                    None
                }
            }

            Iter {
                text,
                iter: GraphemeClusterSegmenter::new().segment_str(text),
                prev_cat: GC::Unassigned,
            }
        }
        let next_word_boundary = |text: &str, index| -> usize {
            word_iter(&text[index..])
                .find(|i| *i > 0)
                .map(|i| index + i)
                .unwrap_or(text.len())
        };
        let prev_word_boundary = |text: &str, index| {
            word_iter(&text[..index])
                .filter(|i| *i < index)
                .last()
                .unwrap_or(0)
        };

        if c_part.text_is_rtl() {
            match cmd {
                Command::Left => cmd = Command::Right,
                Command::Right => cmd = Command::Left,
                Command::WordLeft => cmd = Command::WordRight,
                Command::WordRight => cmd = Command::WordLeft,
                _ => (),
            };
        }

        enum Action<'a> {
            Deselect,
            Activate,
            // bool in Insert, Delete indices "is key input" (i.e. undo op is mergeable)
            Insert(&'a str, bool),
            Delete(Range<TextIndex>, bool),
            Move(TextIndex, Option<f32>),
            UndoRedo(bool),
            Paste(DataTransferId),
        }

        let action = match cmd {
            Command::Escape | Command::Deselect if !selection.is_empty() => Action::Deselect,
            Command::Activate => Action::Activate,
            Command::Enter if shift || !multi_line => Action::Activate,
            Command::Enter if editable && multi_line => {
                Action::Insert(default_line_break.as_str(), true)
            }
            // NOTE: we might choose to optionally handle Tab in the future,
            // but without some workaround it prevents keyboard navigation.
            // Command::Tab => Action::Insert('\t'.encode_utf8(&mut buf), true),
            Command::Left | Command::Home if !shift && have_sel => {
                Action::Move(selection.start, None)
            }
            Command::Left => {
                if c_byte > 0 {
                    let byte = prev_grapheme_boundary(c_part.as_str(), c_byte);
                    Action::Move(TextIndex::new(c_p, byte), None)
                } else if c_p > 0 {
                    let byte = parts.get(c_p - 1).as_str().len();
                    Action::Move(TextIndex::new(c_p - 1, byte), None)
                } else {
                    return Ok(EventAction::Used);
                }
            }
            Command::Right | Command::End if !shift && have_sel => {
                Action::Move(selection.end, None)
            }
            Command::Right => {
                if c_byte < c_part_len {
                    let byte = next_grapheme_boundary(c_part.as_str(), c_byte);
                    Action::Move(TextIndex::new(c_p, byte), None)
                } else if c_p.checked_add(1).map(|p| p < num_parts).unwrap_or(false) {
                    Action::Move(TextIndex::new(c_p + 1, 0), None)
                } else {
                    return Ok(EventAction::Used);
                }
            }
            Command::WordLeft => {
                if c_byte > 0 {
                    let byte = prev_word_boundary(c_part.as_str(), c_byte);
                    Action::Move(TextIndex::new(c_p, byte), None)
                } else if c_p > 0 {
                    let byte = parts.get(c_p - 1).as_str().len();
                    Action::Move(TextIndex::new(c_p - 1, byte), None)
                } else {
                    return Ok(EventAction::Used);
                }
            }
            Command::WordRight => {
                if c_byte < c_part_len {
                    let byte = next_word_boundary(c_part.as_str(), c_byte);
                    Action::Move(TextIndex::new(c_p, byte), None)
                } else if c_p.checked_add(1).map(|p| p < num_parts).unwrap_or(false) {
                    Action::Move(TextIndex::new(c_p + 1, 0), None)
                } else {
                    return Ok(EventAction::Used);
                }
            }
            Command::Up | Command::Down if multi_line => {
                let x = match self.edit_x_coord {
                    Some(x) => x,
                    None => c_part
                        .forme
                        .text_glyph_pos(c_byte)
                        .next_back()
                        .map(|r| r.pos.0)
                        .unwrap_or(0.0),
                };

                let line = c_part.forme.find_line(c_byte).map(|r| r.0).unwrap_or(0);
                let (p, line) = match cmd {
                    Command::Up if line > 0 => (c_p, line - 1),
                    Command::Up if c_p > 0 => {
                        let p = c_p - 1;
                        (p, parts.get(p).forme.num_lines().saturating_sub(1))
                    }
                    Command::Down if line + 1 < c_part.forme.num_lines() => (c_p, line + 1),
                    Command::Down if c_p + 1 < parts.len() => (c_p + 1, 0),
                    _ => return Ok(EventAction::Used),
                };

                if let Some(index) = parts.get(p).forme.line_index_nearest(line, x) {
                    Action::Move(TextIndex::new(p, index), Some(x))
                } else {
                    debug_assert!(false);
                    return Ok(EventAction::Used);
                }
            }
            Command::Home if c_byte > 0 => {
                let b = LineRanges::new(c_part.as_str())
                    .filter_map(|(range, _)| (range.start <= c_byte).then_some(range.start))
                    .last()
                    .unwrap_or(0);
                Action::Move(TextIndex::new(c_p, b), None)
            }
            Command::End if c_byte < c_part_len => {
                let b = LineRanges::new(c_part.as_str())
                    .filter_map(|(range, _)| (range.end >= c_byte).then_some(range.end))
                    .next()
                    .unwrap_or(c_part_len);
                Action::Move(TextIndex::new(c_p, b), None)
            }
            Command::DocHome if c_p > 0 || c_byte > 0 => Action::Move(TextIndex::new(0, 0), None),
            Command::DocEnd if c_p + 1 < parts.len() || c_byte < c_part_len => {
                let p = parts.len() - 1;
                let len = parts.get(p).as_str().len();
                Action::Move(TextIndex::new(p, len), None)
            }
            // Avoid use of unused navigation keys (e.g. by ScrollComponent):
            Command::Home | Command::End | Command::DocHome | Command::DocEnd => {
                return Ok(EventAction::Used);
            }
            Command::PageUp | Command::PageDown if multi_line => {
                let mut v = c_part
                    .forme
                    .text_glyph_pos(c_byte)
                    .next_back()
                    .map(|r| r.pos.into())
                    .unwrap_or(Vec2::ZERO);
                if let Some(x) = self.edit_x_coord {
                    v.0 = x;
                }

                // TODO: page height should be an input?
                let mut line_height = self.font_size.dpem();
                if let Some(line) = c_part.forme.lines().next() {
                    line_height = line.bottom() - line.top();
                }
                let mut h_dist = line_height * 10.0;
                if cmd == Command::PageUp {
                    h_dist *= -1.0;
                }
                v.1 += h_dist;

                // v is currently relative to c_part's pos
                let pos = c_part.rect.pos + Offset::conv_to(Nearest, v);
                let index = self.text_index_nearest(parts, pos);
                Action::Move(index, Some(v.0))
            }
            Command::Delete | Command::DelBack if editable && have_sel => {
                Action::Delete(selection.clone(), true)
            }
            Command::Delete if editable => {
                let end = if c_byte < c_part_len {
                    let byte = next_grapheme_boundary(c_part.as_str(), c_byte);
                    TextIndex::new(c_p, byte)
                } else if c_p + 1 < parts.len() {
                    TextIndex::new(c_p + 1, 0)
                } else {
                    return Ok(EventAction::Used);
                };
                Action::Delete(self.cursor.cursor..end, true)
            }
            Command::DelBack if editable => {
                let start = if c_byte > 0 {
                    let byte = prev_grapheme_boundary(c_part.as_str(), c_byte);
                    TextIndex::new(c_p, byte)
                } else if c_p > 0 {
                    let p = c_p - 1;
                    let end = parts.get(p).as_str().len();
                    TextIndex::new(p, end)
                } else {
                    return Ok(EventAction::Used);
                };
                Action::Delete(start..self.cursor.cursor, true)
            }
            Command::DelWord if editable => {
                let end = if c_byte < c_part_len {
                    let byte = next_word_boundary(c_part.as_str(), c_byte);
                    TextIndex::new(c_p, byte)
                } else if c_p + 1 < parts.len() {
                    TextIndex::new(c_p + 1, 0)
                } else {
                    return Ok(EventAction::Used);
                };
                Action::Delete(self.cursor.cursor..end, true)
            }
            Command::DelWordBack if editable => {
                let start = if c_byte > 0 {
                    let byte = prev_word_boundary(c_part.as_str(), c_byte);
                    TextIndex::new(c_p, byte)
                } else if c_p > 0 {
                    let p = c_p - 1;
                    let end = parts.get(p).as_str().len();
                    TextIndex::new(p, end)
                } else {
                    return Ok(EventAction::Used);
                };
                Action::Delete(start..self.cursor.cursor, true)
            }
            Command::SelectAll => {
                self.cursor.anchor = TextIndex::new(0, 0);
                shift = true; // hack
                let p = parts.len() - 1;
                let len = parts.get(p).as_str().len();
                Action::Move(TextIndex::new(p, len), None)
            }
            Command::Cut | Command::Copy if have_sel => {
                let text = self.copy_selection_to_string(parts);
                cx.set_clipboard_plain_text(text);
                if cmd == Command::Cut && editable {
                    Action::Delete(selection.clone(), false)
                } else {
                    return Ok(EventAction::Used);
                }
            }
            Command::Paste if editable => {
                if let Some(id) = cx.get_clipboard_plain_text(self.id.clone()) {
                    Action::Paste(id)
                } else {
                    return Ok(EventAction::Used);
                }
            }
            Command::Undo | Command::Redo if editable => Action::UndoRedo(cmd == Command::Redo),
            _ => return Ok(EventAction::Unused),
        };

        self.current = CurrentAction::None;
        let is_deselect = matches!(action, Action::Deselect);

        let edit_op = match action {
            Action::Deselect | Action::Move(_, _) => EditOp::Cursor,
            Action::Activate | Action::UndoRedo(_) => EditOp::Cursor,
            Action::Insert(_, false) => EditOp::Replace,
            Action::Paste(_) => EditOp::Cursor,
            Action::Insert(_, true) => EditOp::KeyInput,
            Action::Delete(_, false) => EditOp::Replace,
            Action::Delete(_, true) => EditOp::KeyDelete,
        };
        self.save_undo_state(parts, edit_op);

        let action = match action {
            Action::Deselect => {
                self.cursor.clear_selection();
                cx.redraw();
                EventAction::Cursor { preedit: false }
            }
            Action::Activate => EventAction::Activate(code),
            Action::Insert(s, is_key_input) => {
                let mut end = self.cursor.cursor;
                let range = if have_sel { selection.clone() } else { end..end };
                end = self.replace_range(parts, range.clone(), s);
                self.set_cursor_(parts, end);
                self.edit_x_coord = None;
                EventAction::Edit {
                    is_key_input,
                    range: range.start..end,
                }
            }
            Action::Delete(sel, is_key_input) => {
                self.replace_range(parts, sel.clone(), "");
                self.set_cursor_(parts, sel.start);
                self.edit_x_coord = None;
                EventAction::Edit {
                    is_key_input,
                    range: sel.start..sel.start,
                }
            }
            Action::Move(index, x_coord) => {
                self.cursor.cursor = index;
                if !shift {
                    self.cursor.clear_selection();
                } else {
                    self.set_primary(parts, cx);
                }
                self.edit_x_coord = x_coord;
                cx.redraw();
                EventAction::Cursor { preedit: false }
            }
            Action::UndoRedo(redo) => {
                if let Some(range) = self.apply_undo_redo(parts, redo) {
                    EventAction::Edit {
                        is_key_input: false,
                        range,
                    }
                } else {
                    EventAction::Used
                }
            }
            Action::Paste(id) => {
                if update_ime {
                    cx.cancel_ime_focus(&self.id);
                    // IME focus should be restored on Event::DataTransfer
                }

                let source = FocusSource::Synthetic;
                self.current = CurrentAction::Paste { id, source };
                return Ok(EventAction::Used);
            }
        };

        if update_ime {
            let (p, sel) = self.part_subset_of_selection(parts);
            self.current = CurrentAction::ImeStart(p);
            let part = parts.get(p);
            if let Some(text) = part.ime_surrounding_text(sel) {
                cx.update_ime_surrounding_text(&self.id, text);
            }
            let b = sel.cursor;
            part.set_ime_cursor_area(self, cx, b..b);
        } else if !is_deselect {
            // We can receive some commands without key focus as a result of
            // selection focus. Request focus on edit actions (like Command::Cut).
            self.request_input_focus(parts, cx, FocusSource::Synthetic);
        }

        Ok(action)
    }

    /// Set primary clipboard (mouse buffer) contents from selection
    fn set_primary(&self, parts: &impl PartList, cx: &mut EventCx) {
        if !self.cursor.is_empty() && cx.has_primary() && cx.has_sel_focus(&self.id) {
            cx.set_primary_plain_text(self.copy_selection_to_string(parts));
        }
    }

    /// Update view_offset after the cursor index changes
    ///
    /// It is assumed that the text has not changed.
    ///
    /// This method additionally requests a redraw.
    pub fn set_view_offset_from_cursor(&self, parts: &impl PartList, cx: &mut EventCx) {
        let cursor = self.cursor.cursor;
        let part = parts.get(cursor.part());
        if part.is_ready()
            && let Some(marker) = part.forme.text_glyph_pos(cursor.byte()).next_back()
        {
            let y0 = (marker.pos.1 - marker.ascent).cast_to(Floor);
            let pos = part.rect.pos + Offset(marker.pos.0.cast_to(Nearest), y0);
            let size = Size(0, i32::conv_to(Ceil, marker.pos.1 - marker.descent) - y0);
            cx.set_scroll(Scroll::Rect(Rect { pos, size }));
        }
        cx.redraw();
    }
}

/// Text editor interface
impl Editor {
    /// Get a reference to the widget's identifier
    #[inline]
    pub fn id_ref(&self) -> &Id {
        &self.common.id
    }

    /// Get the widget's identifier
    #[inline]
    pub fn id(&self) -> Id {
        self.id_ref().clone()
    }

    /// Get text contents
    #[inline]
    pub fn as_str(&self) -> &str {
        self.part.text.as_str()
    }

    /// Get text contents as a reference to the internal [`Rc`]
    #[inline]
    pub fn text(&self) -> &Rc<String> {
        self.part.text()
    }

    /// Clone text contents
    ///
    /// Text is stored using [`Rc`] internally.
    #[inline]
    pub fn clone_text(&self) -> Rc<String> {
        self.part.clone_text()
    }

    /// Get the (horizontal) text direction
    ///
    /// This returns `true` if the text is inferred to have right-to-left;
    /// in other cases (including when the text is empty) it returns `false`.
    #[inline]
    pub fn text_is_rtl(&self) -> bool {
        self.part.text_is_rtl()
    }

    /// Clear text contents and undo history
    #[inline]
    pub fn clear(&mut self, cx: &mut EventState) {
        self.common.last_edit = EditOp::Initial;
        self.common.last_is_mergeable = false;
        self.common.undo_stack.clear();
        let _ = self.common.cancel_current_action(&mut self.part, cx);

        Rc::make_mut(&mut self.part.text).clear();
        self.part.require_reprepare();

        self.common.cursor.set_position(TextIndex::new(0, 0));
        self.common.edit_x_coord = None;
        self.error_state = None;
    }

    /// Set text contents from a `str`
    ///
    /// This method does not call action handlers on the guard.
    ///
    /// Returns `true` if the text contents changed.
    #[inline]
    pub fn set_str(&mut self, cx: &mut EventState, text: &str) -> bool {
        if self.as_str() != text {
            self.set_string(cx, text.to_string());
            true
        } else {
            false
        }
    }

    /// Set text contents from a `String`
    ///
    /// This method does not call action handlers on the guard.
    ///
    /// Returns `true` if the text contents changed.
    #[inline]
    pub fn set_string(&mut self, cx: &mut EventState, text: String) -> bool {
        if self.as_str() != text {
            self.set_text_unchecked(cx, Rc::new(text));
            true
        } else {
            false
        }
    }

    /// Set text contents from an `Rc<String>`
    ///
    /// This method does not call action handlers on the guard.
    ///
    /// Returns `true` if the text contents changed.
    #[inline]
    pub fn set_text(&mut self, cx: &mut EventState, text: Rc<String>) -> bool {
        if self.part.text != text {
            self.set_text_unchecked(cx, text);
            true
        } else {
            false
        }
    }

    fn set_text_unchecked(&mut self, cx: &mut EventState, text: Rc<String>) {
        let _ = self.common.cancel_current_action(&mut self.part, cx);

        self.common.save_undo_state(&self.part, EditOp::Replace);

        self.part.text = text;
        self.part.require_reprepare();

        let text = self.part.as_str();
        let mut cursor = self.cursor_range();
        cursor.fix_for_text(text);
        self.common.set_cursor_(&self.part, CursorRange {
            anchor: TextIndex::new(0, cursor.anchor),
            cursor: TextIndex::new(0, cursor.cursor),
        });
        self.error_state = None;
    }

    /// Replace selected text
    ///
    /// This method does not call action handlers on the guard.
    #[inline]
    pub fn replace_selected_text(&mut self, cx: &mut EventState, text: &str) {
        let _ = self.common.cancel_current_action(&mut self.part, cx);

        self.common.save_undo_state(&self.part, EditOp::Replace);

        let selection = self.common.cursor.to_range();
        let start = selection.start.byte();
        let end = selection.end.byte();
        self.part.replace_range(start..end, text);
        let index = TextIndex::new(0, start + text.len());
        self.common.set_cursor_(&self.part, index);
        self.error_state = None;
    }

    /// Undo or redo an edit, without calling the guard's edit handler.
    ///
    /// If this returns `Some(action)`, the caller must re-prepare the editor
    /// and request a redraw.
    pub fn undo_or_redo(&mut self, cx: &mut EventState, redo: bool) -> Option<ActionPrepare> {
        let action = self.common.undo_or_redo(&mut self.part, cx, redo);
        if action.is_some() {
            self.error_state = None;
        }
        action
    }

    /// Access the cursor index / selection range
    #[inline]
    pub fn cursor_range(&self) -> CursorRange<usize> {
        CursorRange {
            anchor: self.common.cursor.anchor.byte(),
            cursor: self.common.cursor.cursor.byte(),
        }
    }

    /// Set the cursor index (clearing any selection)
    ///
    /// This does not add an undo entry or call action handlers on the guard.
    /// Changing the cursor ends the current group of edits.
    #[inline]
    pub fn set_cursor(&mut self, cx: &mut EventState, index: usize) -> Option<ActionPrepare> {
        self.common
            .set_cursor(&mut self.part, cx, TextIndex::new(0, index))
    }

    /// Set the cursor index / range
    ///
    /// This does not add an undo entry or call action handlers on the guard.
    /// Changing the cursor ends the current group of edits.
    #[inline]
    pub fn set_cursor_range(&mut self, cx: &mut EventState, range: CursorRange<usize>) {
        self.common.set_cursor(&mut self.part, cx, CursorRange {
            anchor: TextIndex::new(0, range.anchor),
            cursor: TextIndex::new(0, range.cursor),
        });
    }

    /// Get whether this text-edit widget is read-only
    #[inline]
    pub fn is_read_only(&self) -> bool {
        self.common.read_only
    }

    /// Set whether this text-edit widget is editable
    #[inline]
    pub fn set_read_only(&mut self, read_only: bool) {
        self.common.read_only = read_only;
    }

    /// True if the editor uses multi-line mode
    #[inline]
    pub fn multi_line(&self) -> bool {
        self.common.wrap
    }

    /// Get whether the widget has input focus
    ///
    /// This is true when the widget is has keyboard or IME focus.
    #[inline]
    pub fn has_input_focus(&self) -> bool {
        self.common.has_key_focus || self.common.current.is_ime_enabled()
    }

    /// Get whether the input state is erroneous
    #[inline]
    pub fn has_error(&self) -> bool {
        self.error_state.is_some()
    }

    /// Get the error message, if any
    #[inline]
    pub fn error_message(&self) -> Option<&str> {
        self.error_state.as_ref().and_then(|state| state.as_deref())
    }

    /// Mark the input as erroneous with an optional message
    ///
    /// This state should be set from [`EditGuard::edit`] when appropriate. The
    /// state is cleared immediately before calling [`EditGuard::edit`] and also
    /// in case a text is directly assigned (e.g. using [`Self::set_string`]).
    ///
    /// When set, the input field's background is drawn red. If a message is
    /// supplied, then a tooltip will be available on mouse-hover.
    pub fn set_error(&mut self, cx: &mut ConfigCx, message: Option<Cow<'static, str>>) {
        self.error_state = Some(message);
        cx.redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(
        common: &mut Common,
        parts: &mut impl PartList,
        range: Range<TextIndex>,
        text: &str,
        op: EditOp,
    ) {
        common.save_undo_state(parts, op);
        let cursor = common.replace_range(parts, range, text);
        common.set_cursor_(parts, cursor);
    }

    #[test]
    fn history_groups_edits_and_preserves_redo_until_new_edit() {
        let mut common = Common::new(false);
        let mut part = Part::new("a", LineBreakBytes::NONE);
        common.cursor.set_position(TextIndex::new(0, 1));
        for (start, text) in [(1, "b"), (2, "c")] {
            edit(
                &mut common,
                &mut part,
                TextIndex::new(0, start)..TextIndex::new(0, start),
                text,
                EditOp::KeyInput,
            );
        }
        common.save_undo_state(&part, EditOp::Cursor);
        common.set_cursor_(&part, TextIndex::new(0, 1));
        edit(
            &mut common,
            &mut part,
            TextIndex::new(0, 1)..TextIndex::new(0, 1),
            "X",
            EditOp::KeyInput,
        );
        assert_eq!(part.as_str(), "aXbc");

        assert!(common.apply_undo_redo(&mut part, false).is_some());
        assert_eq!(part.as_str(), "abc");
        assert_eq!(common.cursor.cursor.byte(), 1);
        assert!(common.apply_undo_redo(&mut part, false).is_some());
        assert_eq!(part.as_str(), "a");
        assert!(!common.apply_undo_redo(&mut part, false).is_some());
        assert!(common.apply_undo_redo(&mut part, true).is_some());
        assert_eq!(part.as_str(), "abc");

        common.save_undo_state(&part, EditOp::Cursor);
        common.set_cursor_(&part, TextIndex::new(0, 0));
        assert!(common.apply_undo_redo(&mut part, true).is_some());
        assert_eq!(part.as_str(), "aXbc");

        assert!(common.apply_undo_redo(&mut part, false).is_some());
        edit(
            &mut common,
            &mut part,
            TextIndex::new(0, 1)..TextIndex::new(0, 1),
            "Y",
            EditOp::Replace,
        );
        assert!(!common.apply_undo_redo(&mut part, true).is_some());
        assert_eq!(part.as_str(), "aYbc");
        assert!(common.apply_undo_redo(&mut part, false).is_some());
        assert_eq!(part.as_str(), "abc");
        assert!(common.apply_undo_redo(&mut part, true).is_some());
        assert_eq!(part.as_str(), "aYbc");
    }

    #[test]
    fn history_restores_multipart_text_line_breaks_and_selection() {
        let mut common = Common::new(true);
        let mut parts = vec![
            Part::new("first", LineBreakBytes::LF),
            Part::new("second", LineBreakBytes::LF),
            Part::new("third", LineBreakBytes::NONE),
        ];
        common.cursor = CursorRange {
            anchor: TextIndex::new(2, 2),
            cursor: TextIndex::new(1, 2),
        };
        let selection = common.cursor.to_range();
        edit(
            &mut common,
            &mut parts,
            selection,
            "X\r\nY\nZ",
            EditOp::Replace,
        );
        let texts = |parts: &[Part]| {
            parts
                .iter()
                .map(|p| (p.as_str().to_string(), p.line_break))
                .collect::<Vec<_>>()
        };
        let edited = texts(&parts);
        assert_eq!(parts.len(), 4);
        assert!(common.apply_undo_redo(&mut parts, false).is_some());
        assert_eq!(texts(&parts), vec![
            ("first".into(), LineBreakBytes::LF),
            ("second".into(), LineBreakBytes::LF),
            ("third".into(), LineBreakBytes::NONE),
        ]);
        assert_eq!(common.cursor.anchor, TextIndex::new(2, 2));
        assert_eq!(common.cursor.cursor, TextIndex::new(1, 2));
        assert!(common.apply_undo_redo(&mut parts, true).is_some());
        assert_eq!(texts(&parts), edited);
    }

    #[test]
    fn history_restores_line_break_when_text_is_shared() {
        let mut common = Common::new(true);
        let mut parts = vec![Part::new("a", LineBreakBytes::LF), Part::empty()];
        common.save_undo_state(&parts, EditOp::Replace);
        parts[0].line_break = LineBreakBytes::CR_LF;
        assert!(common.apply_undo_redo(&mut parts, false).is_some());
        assert_eq!(parts[0].line_break, LineBreakBytes::LF);
        assert!(common.apply_undo_redo(&mut parts, true).is_some());
        assert_eq!(parts[0].line_break, LineBreakBytes::CR_LF);
    }

    #[test]
    fn history_preserves_unchanged_parts_after_insertions_and_deletions() {
        for insert in [true, false] {
            let mut common = Common::new(true);
            let mut parts: Vec<_> = (0..100)
                .map(|i| Part::new(format!("line {i}"), LineBreakBytes::LF))
                .collect();
            parts.last_mut().unwrap().line_break = LineBreakBytes::NONE;
            let original_len = parts.len();
            let range = if insert {
                TextIndex::new(0, 0)..TextIndex::new(0, 0)
            } else {
                TextIndex::new(0, 0)..TextIndex::new(2, 0)
            };
            edit(
                &mut common,
                &mut parts,
                range,
                if insert { "new\n" } else { "" },
                EditOp::Replace,
            );
            let edited_len = parts.len();
            let tail: Vec<_> = parts[edited_len - 90..]
                .iter_mut()
                .map(|part| {
                    part.status = Status::Ready;
                    part.rect.pos = Coord(73, 42);
                    part.clone_text()
                })
                .collect();

            for (redo, expected_len) in [(false, original_len), (true, edited_len)] {
                assert!(common.apply_undo_redo(&mut parts, redo).is_some());
                assert_eq!(parts.len(), expected_len);
                for (part, text) in parts[expected_len - 90..].iter().zip(&tail) {
                    assert!(Rc::ptr_eq(&part.text, text));
                    assert_eq!(part.status, Status::Ready);
                    assert_eq!(part.rect.pos, Coord(73, 42));
                }
            }
        }
    }

    #[test]
    fn history_groups_deletions_and_ignores_noop_edits() {
        let mut common = Common::new(false);
        let mut part = Part::new("abcd", LineBreakBytes::NONE);
        common.cursor.set_position(TextIndex::new(0, 4));
        for start in [3, 2] {
            edit(
                &mut common,
                &mut part,
                TextIndex::new(0, start)..TextIndex::new(0, start + 1),
                "",
                EditOp::KeyDelete,
            );
        }
        assert!(common.apply_undo_redo(&mut part, false).is_some());
        assert_eq!(part.as_str(), "abcd");
        edit(
            &mut common,
            &mut part,
            TextIndex::new(0, 0)..TextIndex::new(0, 0),
            "",
            EditOp::Replace,
        );
        assert!(common.apply_undo_redo(&mut part, true).is_some());
        assert_eq!(part.as_str(), "ab");
        assert!(!common.apply_undo_redo(&mut part, true).is_some());
    }
}
