// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License in the LICENSE-APACHE file or at:
//     https://www.apache.org/licenses/LICENSE-2.0

//! Widget and Events traits

use super::{Tile, Widget};
use crate::ChildIndices;
use crate::event::{ConfigCx, CursorIcon, Event, EventCx, IsUsed, Scroll, Unused, Used};
use crate::{Id, geom::Coord};
#[allow(unused)] use crate::{Layout, event::EventState};
#[allow(unused)] use kas_macros as macros;

/// Widget event-handling
///
/// This trait governs event handling as part of a [`Widget`] implementation.
/// It is used by the [`#widget`] macro to generate hidden [`Widget`] methods.
///
/// # Implementation
///
/// The implementation of this trait may be omitted where no event-handling is
/// required. All methods have a default implementation.
///
/// ## Foreign items
///
/// The [`#widget`] macro permits implementation of the following items within
/// `impl Events`:
///
/// -   `type` [`Widget::Data`]
///
/// ## Call order
///
/// ### Configuration
///
/// It is required that widgets are configured before other methods are called.
/// This is invoked by calling [`ConfigCx::configure`]
/// and involves the following operations:
///
/// 1.  Set the widget [`Id`], as returned by [`Tile::id`]
/// 2.  Call [`Events::configure`]
/// 3.  Call [`Events::update`]
/// 4.  Recurse configuration to children (see [`Events::recurse_indices`])
/// 5.  Call [`Events::post_configure`]
///
/// Note that both [`configure`](Self::configure) and [`update`](Self::update)
/// may be called before child widgets have been configured. This is important
/// to ensure that parent widgets are always updated before their children. Any
/// logic using child identifiers should be placed in
/// [`post_configure`](Self::post_configure).
///
/// Configuration may be repeated at any time.
///
/// ### Update
///
/// Widgets must be updated during configure (see above), since
/// [`Events::update`] must be called before sizing and before other widget
/// methods.
///
/// Widgets must also be updated after their input data (see [`Widget::Data`])
/// changes (unless not visible, in which case the update may be postponed until
/// they become visible). Updates may happen at other times (mostly because
/// data-change-detection has false positives). Note that custom widgets with
/// state must explicitly update affected children when their state changes.
///
/// An update is invoked by calling [`ConfigCx::update`],
/// resulting in the following operations:
///
/// 1.  Call [`Events::update`]
/// 2.  Recurse the update to children (see [`Events::recurse_indices`])
///
/// ### Sizing
///
/// Sizing must happen after initial configuration but is not necessarily
/// repeated after reconfiguration. See [`Layout#sizing`].
///
/// ### Event handling
///
/// See [Event handling model](crate::event#event-handling-model).
///
/// [`#widget`]: macros::widget
pub trait Events: Widget + Sized {
    /// Does this widget have a different appearance on mouse over?
    ///
    /// If `true`, then the mouse moving over and leaving the widget will cause
    /// a redraw. (Note that [`Layout::draw`] can infer the mouse-over state and
    /// start animations.)
    const REDRAW_ON_MOUSE_OVER: bool = false;

    /// The mouse pointer icon to use on mouse over
    ///
    /// Defaults to `None`.
    #[inline]
    fn mouse_over_icon(&self) -> Option<CursorIcon> {
        None
    }

    /// Make an identifier for a child
    ///
    /// This is used to assign children identifiers. It may return
    /// [`Id::default`] in order to avoid configuring the child, but in
    /// this case the widget must configure via another means.
    ///
    /// If this is implemented explicitly then [`Tile::find_child_index`] must
    /// be too.
    ///
    /// Default impl: `self.id_ref().make_child(index)`
    #[inline]
    fn make_child_id(&mut self, index: usize) -> Id {
        self.id_ref().make_child(index)
    }

    /// Probe a coordinate for a widget's [`Id`]
    ///
    /// Returns the [`Id`] of the widget expected to handle clicks and touch
    /// events at the given `coord`. Typically this is the lowest descendant in
    /// the widget tree at the given `coord`, but it is not required to be; e.g.
    /// a `Button` may use an inner widget as a label but return its own [`Id`]
    /// to indicate that the button (not the inner label) handles clicks.
    ///
    /// # Calling
    ///
    /// This method may only be called after the widget is sized.
    ///
    /// Call [`Tile::try_probe`] instead.
    ///
    /// # Implementation
    ///
    /// If the callee has children, it should test whether any child occupies
    /// `coord`, otherwise returning its own [`Id`]:
    /// ```
    /// # use kas_core::{Id, Tile, geom::Coord, widgets::Label};
    /// # struct Thing {
    /// #   first_child: Label,
    /// #   second_child: Label,
    /// # }
    /// # impl Thing {
    /// # fn id(&self) -> Id { Id::default() }
    /// fn probe(&self, coord: Coord) -> Id {
    ///     self
    ///         .first_child
    ///         .try_probe(coord)
    ///         .or_else(|| self.second_child.try_probe(coord))
    ///         .unwrap_or_else(|| self.id())
    /// }
    /// # }
    /// ```
    ///
    /// In case the [`Tile::translation`] is non-zero for any child, then the
    /// coordinate passed to that child must be translated:
    /// `coord + translation`.
    ///
    /// The callee may usually assume that it occupies `coord` and may thus
    /// return its own [`Id`] when no child occupies the input `coord`.
    /// If there are cases where a click within [`self.rect()`](Layout::rect)
    /// should be considered a miss (non-rectangular hit-testing) then
    /// [`Tile::try_probe`] must be implemented instead.
    ///
    /// ## Default implementation
    ///
    /// The default implementation suffices for childless widgets.
    ///
    /// Note: while it would be possible to generate a default implementation
    /// for widgets with children, in practice it appears that most parent
    /// widgets modify hit-testing in some way.
    fn probe(&self, coord: Coord) -> Id {
        let _ = coord;
        self.id()
    }

    /// Configure self
    ///
    /// # Calling
    ///
    /// This method is called as part of [configuration](Self#configuration).
    /// This method is called *before* children are assigned identifiers; see
    /// also [`post_configure`](Self::post_configure).
    ///
    /// Invoke by calling [`ConfigCx::configure`].
    ///
    /// # Implementation
    ///
    /// The window's scale factor (and thus any sizes available through
    /// [`ConfigCx::size_cx`]) may change at run-time; this is common since some
    /// platforms require sizing with scale factor 1 before . Such changes require resizing (calling [`Layout::size_rules`]
    /// again) but do not require reconfiguration.
    ///
    /// The default implementation does nothing.
    fn configure(&mut self, cx: &mut ConfigCx) {
        let _ = cx;
    }

    /// Configure self (post-child-configuration actions)
    ///
    /// # Calling
    ///
    /// This method is called as part of [configuration](Self#configuration).
    ///
    /// The default implementation does nothing.
    fn post_configure(&mut self, cx: &mut ConfigCx) {
        let _ = cx;
    }

    /// Update self using input data
    ///
    /// # Calling
    ///
    /// This method is called as part of [configuration](Self#configuration)
    /// and [update](Self#update).
    ///
    /// Invoke by calling [`ConfigCx::update`].
    ///
    /// # Implementation
    ///
    /// The default implementation does nothing.
    fn update(&mut self, cx: &mut ConfigCx, data: &Self::Data) {
        let _ = (cx, data);
    }

    /// Recursion control
    ///
    /// [Configuration](Self#configuration) and [update](Self#update) normally
    /// recurse to all children listed by [`Tile::child_indices`]; this
    /// recursion is controlled by this method.
    ///
    /// # Calling
    ///
    /// This method is called after [`Self::update`].
    ///
    /// # Implementation
    ///
    /// The default implementation returns the result of [`Tile::child_indices`].
    #[inline]
    fn recurse_indices(&self) -> ChildIndices {
        self.child_indices()
    }

    /// Mouse focus handler
    ///
    /// # Calling
    ///
    /// This method may only be called after the widget is sized.
    ///
    /// Called when mouse moves over or leaves this widget.
    /// (This is a low-level alternative
    /// to [`Self::REDRAW_ON_MOUSE_OVER`] and [`Self::mouse_over_icon`].)
    ///
    /// # Details
    ///
    /// `state` is true when the mouse is over this widget.
    ///
    /// This method should return [`Used`] unless there is reason to believe
    /// that a parent widget will need to handle the same mouse-over event.
    #[inline]
    fn handle_mouse_over(&mut self, cx: &mut EventCx, state: bool) -> IsUsed {
        if Self::REDRAW_ON_MOUSE_OVER {
            cx.redraw();
        }
        if state && let Some(icon) = self.mouse_over_icon() {
            cx.set_mouse_over_icon(icon);
        }
        Used
    }

    /// Notification that a child received navigation focus
    ///
    /// This is received after the child `id` receives [`Event::NavFocus`],
    /// hence [`EventCx::last_child`] should be set.
    ///
    /// # Calling
    ///
    /// This method may only be called after the widget is sized.
    #[inline]
    fn child_nav_focus(&mut self, cx: &mut EventCx, id: Id) {
        let _ = (cx, id);
    }

    /// Handle an [`Event`]
    ///
    /// This is the primary event handler (see [documentation](crate::event)).
    ///
    /// # Calling
    ///
    /// This method may only be called after the widget is sized.
    ///
    /// This method is called on the primary event target. In this case,
    /// [`EventCx::last_child`] returns `None`.
    ///
    /// This method may also be called on ancestors during unwinding (if the
    /// event remains [unused](Unused) and the event
    /// [is reusable](Event::is_reusable)). In this case,
    /// [`EventCx::last_child`] returns `Some(index)` with the index of the
    /// child being unwound from.
    ///
    /// # Implementation
    ///
    /// Default implementation of `handle_event`: do nothing; return
    /// [`Unused`].
    fn handle_event(&mut self, cx: &mut EventCx, data: &Self::Data, event: Event) -> IsUsed {
        let _ = (cx, data, event);
        Unused
    }

    /// Handler for messages from children/descendants
    ///
    /// This is the secondary event handler (see [documentation](crate::event)).
    ///
    /// # Calling
    ///
    /// This method may only be called after the widget is configured. The
    /// widget may or may not be sized.
    ///
    /// # Implementation
    ///
    /// It is implied that the stack contains at least one message.
    /// Use [`EventCx::try_pop`] and/or [`EventCx::try_peek`] to handle known
    /// messages. It is sufficient to handle a single message excepting where a
    /// sender pushes multiple messages at once using [`EventCx::push`]. (Note
    /// that messages sent using [`EventState::send`] are sent individually.)
    ///
    /// [`EventCx::last_child`] may be called to find the message's sender.
    /// This may return [`None`] (if no child was visited, which implies that
    /// the message was sent by `self`).
    ///
    /// The default implementation does nothing.
    #[inline]
    fn handle_messages(&mut self, cx: &mut EventCx, data: &Self::Data) {
        let _ = (cx, data);
    }

    /// Handler for resize requests
    ///
    /// # Calling
    ///
    /// This method may be called when processing an [update](Self#update) or
    /// handling an event ([`Self::handle_event`]) or message
    /// ([`Self::handle_messages`]) when a child widget requires resizing, but
    /// only after the initial sizing of the widget.
    ///
    /// # Implementation
    ///
    /// Some widgets (for example, a scroll region) are able to handle resizes
    /// locally and should implement this method to do so, avoiding the need for
    /// a full-window resize.
    ///
    /// Return `true` if resizing is complete, otherwise return `false` to
    /// indicate that further resizing is required.
    ///
    /// The default implementation simply returns `false`.
    #[inline]
    #[must_use]
    fn handle_resize(&mut self, cx: &mut ConfigCx) -> bool {
        let _ = cx;
        false
    }

    /// Handler for scrolling
    ///
    /// # Calling
    ///
    /// This method may only be called after the widget is sized.
    ///
    /// This method is called during [event handling](crate::event) whenever the
    /// scroll action is not [`Scroll::None`] (see [`EventCx::set_scroll`]).
    ///
    /// # Implementation
    ///
    /// Widgets should implement this if they support scrolling of children,
    /// have [`translation`](Tile::translation) of children or would isolate
    /// parents from the scrolling of a child.
    ///
    /// This method is expected to deal with scrolling only; if the content size
    /// has changed and `cx.resize()` is called by the affected child, then
    /// [`Self::handle_resize`] should be called before this method.
    ///
    /// [`EventCx::last_child`] may be called to find the child responsible,
    /// and should never return [`None`] (when called from this method).
    ///
    /// The default implementation does nothing.
    #[inline]
    fn handle_scroll(&mut self, cx: &mut EventCx, data: &Self::Data, scroll: Scroll) {
        let _ = (cx, data, scroll);
    }
}
