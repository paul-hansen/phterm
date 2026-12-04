//! Firefox-style tab interactions: dragging tabs to reorder them,
//! tearing them off into a new window, and the sizing/overflow state
//! that the fancy tab bar uses to lay its tabs out.
use crate::customglyph::BlockKey;
use crate::tabbar::TabBarItem;
use crate::termwindow::{TermWindowNotif, UIItemType};
use crate::utilsprites::RenderMetrics;
use config::{Dimension, GeometryOrigin, GuiPosition};
use mux::tab::{Tab, TabId};
use mux::window::WindowId as MuxWindowId;
use mux::Mux;
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use wezterm_term::color::SrgbaTuple;
use wezterm_term::TerminalConfiguration;
use window::{CursorIcon, Image, MouseEvent, Point, Window, WindowOps};

/// A tab being dragged between windows by the system's drag and drop,
/// once it has been pulled out of its tab bar. All of our windows are in
/// this process, so rather than passing the tab through the system, the
/// window that receives the drop looks it up here.
struct OsTabDrag {
    tab_id: TabId,
    source_window: MuxWindowId,
    /// Set if the tab was moved into a new window of its own as soon as it
    /// was pulled out, and the system is moving that window along with the
    /// drag: the tab's index in source_window, to put it back if the drag
    /// is cancelled
    torn_off_from: Option<usize>,
}

thread_local! {
    static OS_TAB_DRAG: RefCell<Option<OsTabDrag>> = RefCell::new(None);
}

/// How far the pointer must travel, in pixels, after pressing on a tab
/// before the press turns into a drag.
const DRAG_THRESHOLD: isize = 6;

pub struct TabDrag {
    pub tab_id: TabId,
    /// The pointer position minus the left edge of the tab at the time
    /// of the press, so that the tab keeps its position under the pointer
    pub grab_offset: isize,
    /// As grab_offset, but vertically, relative to the top of the tab
    pub grab_offset_y: isize,
    pub press: MouseEvent,
    /// False until the pointer moves far enough to count as a drag
    pub started: bool,
    /// Current pointer x position in window coordinates
    pub cursor_x: isize,
    /// True while the pointer is far enough outside the tab bar that
    /// releasing it would move the tab into a new window
    pub detached: bool,
    /// Set after reordering, until the next paint has recomputed the
    /// positions of the tabs; prevents reordering against stale positions
    pub awaiting_layout: bool,
    /// Set if the system refused to start a drag and drop for this tab,
    /// so that we don't keep asking
    pub os_drag_unavailable: bool,
}

#[derive(Default)]
pub struct TabStripState {
    /// When there are more tabs than fit, the index of the first tab shown
    pub first_visible: Cell<usize>,
    /// The active tab index at the time of the last layout; used to
    /// scroll the active tab into view only when it changes
    pub last_active: Cell<Option<usize>>,
    /// After closing a tab with the mouse, the tab width is held here
    /// until the pointer leaves the tab bar, so that the next tab's close
    /// button slides under the pointer, as in Firefox
    pub width_lock: Option<f32>,
    /// The tab under the mouse pointer, used to reveal its close button
    /// when tabs are too narrow to show one on every inactive tab
    pub hovered_tab: Option<usize>,
    /// While a tab from any window is dragged over this window's tab bar,
    /// the index at which it would be inserted if dropped
    pub drop_index: Option<usize>,
}

impl crate::TermWindow {
    /// Called when the left button is pressed over a tab
    pub(super) fn tab_press(
        &mut self,
        tab_idx: usize,
        item_x: usize,
        item_y: usize,
        event: &MouseEvent,
    ) {
        if !self.config.enable_tab_drag_and_drop {
            return;
        }
        let mux = Mux::get();
        let tab_id = match mux
            .get_window(self.mux_window_id)
            .and_then(|w| w.get_tab_at_idx(tab_idx).map(|t| t.tab_id()))
        {
            Some(id) => id,
            None => return,
        };
        self.tab_drag.replace(TabDrag {
            tab_id,
            grab_offset: event.coords.x - item_x as isize,
            grab_offset_y: event.coords.y - item_y as isize,
            press: event.clone(),
            started: false,
            cursor_x: event.coords.x,
            detached: false,
            awaiting_layout: false,
            os_drag_unavailable: false,
        });
    }

    /// Handles pointer motion while a tab press is in progress.
    /// Returns true if the event was consumed by a drag.
    pub(super) fn tab_drag_motion(&mut self, event: &MouseEvent, context: &dyn WindowOps) -> bool {
        // A window's last tab has nowhere to be torn off to
        let can_tear_off = Mux::get()
            .get_window(self.mux_window_id)
            .map(|w| w.count_tabs() > 1)
            .unwrap_or(false);
        let outside = self.is_outside_tab_bar(event);
        let detached = can_tear_off && outside;
        let drag = match self.tab_drag.as_mut() {
            Some(drag) => drag,
            None => return false,
        };

        if !drag.started {
            let dx = (event.coords.x - drag.press.coords.x).abs();
            let dy = (event.coords.y - drag.press.coords.y).abs();
            if dx < DRAG_THRESHOLD && dy < DRAG_THRESHOLD {
                return false;
            }
            drag.started = true;
        }

        // Once the tab is pulled out of the tab bar, hand it over to the
        // system's drag and drop, which shows a preview under the pointer
        // and lets it be dropped onto any of our windows
        if outside && !drag.os_drag_unavailable {
            if self.start_os_tab_drag(context) {
                return true;
            }
            if let Some(drag) = self.tab_drag.as_mut() {
                drag.os_drag_unavailable = true;
            }
        }
        let drag = match self.tab_drag.as_mut() {
            Some(drag) => drag,
            None => return false,
        };

        drag.cursor_x = event.coords.x;
        drag.detached = detached;
        let awaiting_layout = drag.awaiting_layout;

        context.set_cursor(Some(if detached {
            CursorIcon::Move
        } else {
            CursorIcon::Grabbing
        }));

        if !detached && !awaiting_layout {
            self.reorder_dragged_tab();
        }

        self.invalidate_fancy_tab_bar();
        context.invalidate();
        true
    }

    /// Called when the left button is released. Returns true if a drag
    /// was in progress and the release has been consumed by it.
    pub(super) fn tab_drag_release(&mut self, event: &MouseEvent, context: &dyn WindowOps) -> bool {
        let drag = match self.tab_drag.take() {
            Some(drag) => drag,
            None => return false,
        };
        if !drag.started {
            return false;
        }

        if drag.detached && self.is_outside_tab_bar(event) {
            // Place the new window so that its first tab sits under the
            // pointer. Some environments (eg: Wayland) ignore this.
            let tab_bar_height = self.tab_bar_pixel_height().unwrap_or(0.);
            let position = GuiPosition {
                x: Dimension::Pixels(
                    (event.screen_coords.x - drag.grab_offset) as f32
                        - self.render_metrics.cell_size.width as f32,
                ),
                y: Dimension::Pixels(event.screen_coords.y as f32 - tab_bar_height / 2.),
                origin: GeometryOrigin::ScreenCoordinateSystem,
            };
            self.tear_off_tab(drag.tab_id, Some(position));
        }

        self.invalidate_fancy_tab_bar();
        context.set_cursor(Some(CursorIcon::Default));
        context.invalidate();
        true
    }

    /// Returns the dragged tab's index and its pointer-tracking left edge
    /// while a reordering drag is in progress, for rendering
    pub(super) fn dragged_tab_position(&self) -> Option<(usize, f32)> {
        let drag = self.tab_drag.as_ref()?;
        if !drag.started {
            return None;
        }
        let mux = Mux::get();
        let idx = mux
            .get_window(self.mux_window_id)?
            .get_tab_idx_for_id(drag.tab_id)?;
        Some((idx, (drag.cursor_x - drag.grab_offset) as f32))
    }

    /// Called after a paint has recomputed the tab positions
    pub(super) fn tab_layout_updated(&mut self) {
        if let Some(drag) = self.tab_drag.as_mut() {
            drag.awaiting_layout = false;
        }
    }

    fn is_outside_tab_bar(&self, event: &MouseEvent) -> bool {
        if !self.show_tab_bar {
            return false;
        }
        let tab_bar_height = self.tab_bar_pixel_height().unwrap_or(0.);
        let border = self.get_os_border();
        let top = if self.config.tab_bar_at_bottom {
            self.dimensions.pixel_height as f32 - (tab_bar_height + border.bottom.get() as f32)
        } else {
            border.top.get() as f32
        };
        let bottom = top + tab_bar_height;
        // Allow some slop so that a drag which wanders a little out of
        // the tab bar still reorders rather than tearing off
        let slop = tab_bar_height * 0.75;
        let x = event.coords.x as f32;
        let y = event.coords.y as f32;
        y < top - slop || y > bottom + slop || x < 0. || x > self.dimensions.pixel_width as f32
    }

    /// Swap the dragged tab with its neighbours as its center passes theirs
    fn reorder_dragged_tab(&mut self) {
        let (cur, left) = match self.dragged_tab_position() {
            Some(p) => p,
            None => return,
        };

        let tabs = self.tab_slots();

        let width = match tabs.iter().find(|(idx, _, _)| *idx == cur) {
            Some((_, _, w)) => *w,
            None => return,
        };
        let center = left + width / 2.;

        let mut target = cur;
        for &(idx, x, w) in &tabs {
            let other_center = x + w / 2.;
            if idx > cur && center > other_center {
                target = target.max(idx);
            } else if idx < cur && center < other_center {
                target = target.min(idx);
            }
        }

        if target == cur {
            return;
        }

        let mux = Mux::get();
        let is_active = mux
            .get_window(self.mux_window_id)
            .map(|w| w.get_active_tab_idx() == cur)
            .unwrap_or(false);
        if !is_active {
            // Pressing a tab activates it, so this only happens if the
            // activation was refused; don't move some other tab instead
            return;
        }
        if self.move_tab(target).is_ok() {
            if let Some(drag) = self.tab_drag.as_mut() {
                drag.awaiting_layout = true;
            }
        }
    }

    /// Where the tabs are laid out in the tab bar: (index, left, width)
    fn tab_slots(&self) -> Vec<(usize, f32, f32)> {
        if self.config.use_fancy_tab_bar {
            // Where the layout put them, rather than where they are shown:
            // a neighbor that is still sliding out of the way of a dragged
            // tab mustn't be swapped straight back
            return self.tab_anim.borrow().slots.clone();
        }
        self.ui_items
            .iter()
            .filter_map(|item| match item.item_type {
                UIItemType::TabBar(TabBarItem::Tab { tab_idx, .. }) => {
                    Some((tab_idx, item.x as f32, item.width as f32))
                }
                _ => None,
            })
            .collect()
    }

    /// Move a tab of this window into a new window of its own
    fn tear_off_tab(&mut self, tab_id: TabId, position: Option<GuiPosition>) {
        let mux = Mux::get();
        let workspace = match mux.get_window(self.mux_window_id) {
            Some(window) if window.count_tabs() > 1 => window.get_workspace().to_string(),
            _ => return,
        };
        let tab = match mux.get_tab(tab_id) {
            Some(tab) => tab,
            None => return,
        };
        if !can_move_between_windows(&tab) {
            return;
        }

        self.cancel_overlay_for_tab(tab_id, None);

        let builder = mux.new_empty_window(Some(workspace), position);
        let new_window_id = *builder;

        {
            let mut window = match mux.get_window_mut(self.mux_window_id) {
                Some(window) => window,
                None => return,
            };
            match window.get_tab_idx_for_id(tab_id) {
                Some(idx) => {
                    window.remove_tab_idx(idx);
                }
                None => return,
            }
        }

        if let Err(err) = mux.add_tab_to_window(&tab, new_window_id) {
            log::error!("Failed to move tab {tab_id} to a new window: {err:#}");
        }
        // Dropping the builder tells the GUI to create the new window
        drop(builder);

        self.update_title();
    }

    /// Start dragging the pressed tab with the system's drag and drop.
    /// Returns false if the system doesn't support it.
    fn start_os_tab_drag(&mut self, context: &dyn WindowOps) -> bool {
        let window = match self.window.clone() {
            Some(window) => window,
            None => return false,
        };
        let (tab_id, preview, hotspot) = match self.tab_drag_preview() {
            Some(p) => p,
            None => return false,
        };
        let attach_offset = self.torn_off_window_grab_point();
        if !window.start_internal_drag(preview, hotspot) {
            return false;
        }

        // Where the system can carry a window along with the drag, give the
        // tab its own window straight away, as browsers do, so that it can
        // be put down wherever the pointer is released
        let torn_off_from = self.tear_off_into_dragged_window(tab_id, attach_offset, &window);

        OS_TAB_DRAG.with(|d| {
            d.borrow_mut().replace(OsTabDrag {
                tab_id,
                source_window: self.mux_window_id,
                torn_off_from,
            })
        });

        // The system now owns the pointer until the drop, and we won't see
        // the button being released
        self.tab_drag.take();
        self.current_mouse_capture = None;
        self.current_mouse_buttons.clear();
        self.invalidate_fancy_tab_bar();
        context.set_cursor(Some(CursorIcon::Default));
        context.invalidate();
        true
    }

    /// The point in a window holding only the dragged tab, in pixels, that
    /// corresponds to where the pointer is holding the tab: the same point
    /// in the first tab of the tab bar, so that the new window's tab ends up
    /// under the pointer just as it was picked up.
    fn torn_off_window_grab_point(&self) -> Option<Point> {
        let drag = self.tab_drag.as_ref()?;
        let first_tab = self
            .ui_items
            .iter()
            .filter(|item| matches!(item.item_type, UIItemType::TabBar(TabBarItem::Tab { .. })))
            .min_by_key(|item| item.x)?;
        Some(Point::new(
            first_tab.x as isize + drag.grab_offset,
            first_tab.y as isize + drag.grab_offset_y,
        ))
    }

    /// Move the dragged tab into a new window that the system moves along
    /// with the drag. Returns the index the tab had in this window, or None
    /// if it was left where it is, because it can't be moved or the system
    /// can't carry a window with the drag; it will then be torn off when it
    /// is dropped, if it is dropped outside of our windows.
    fn tear_off_into_dragged_window(
        &mut self,
        tab_id: TabId,
        grab_point: Option<Point>,
        window: &Window,
    ) -> Option<usize> {
        let grab_point = grab_point?;
        let mux = Mux::get();
        let index = {
            let mux_window = mux.get_window(self.mux_window_id)?;
            if mux_window.count_tabs() < 2 {
                return None;
            }
            mux_window.get_tab_idx_for_id(tab_id)?
        };
        if !can_move_between_windows(&mux.get_tab(tab_id)?) {
            return None;
        }
        if !window.attach_next_window_to_internal_drag(grab_point) {
            return None;
        }
        self.tear_off_tab(tab_id, None);
        // It wasn't torn off if it's still here
        let still_here = mux
            .get_window(self.mux_window_id)
            .map(|w| w.get_tab_idx_for_id(tab_id).is_some())
            .unwrap_or(false);
        if still_here {
            None
        } else {
            Some(index)
        }
    }

    /// Render an image of the pressed tab to show under the pointer while
    /// it is dragged, and the point in it that the pointer is holding
    fn tab_drag_preview(&self) -> Option<(TabId, Image, Point)> {
        let drag = self.tab_drag.as_ref()?;
        let mux = Mux::get();
        let tab_idx = mux
            .get_window(self.mux_window_id)?
            .get_tab_idx_for_id(drag.tab_id)?;
        let item = self.ui_items.iter().find(|item| {
            matches!(item.item_type,
                UIItemType::TabBar(TabBarItem::Tab { tab_idx: idx, .. }) if idx == tab_idx)
        })?;
        let title = self
            .tab_bar
            .items()
            .iter()
            .find_map(|entry| match entry.item {
                TabBarItem::Tab { tab_idx: idx, .. } if idx == tab_idx => {
                    Some(entry.title.as_str().trim().to_string())
                }
                _ => None,
            })?;

        let width = item.width.max(1);
        let height = item.height.max(1);
        let image = match self.render_tab_preview(&title, width, height) {
            Ok(image) => image,
            Err(err) => {
                log::error!("Failed to render tab drag preview: {err:#}");
                return None;
            }
        };
        let hotspot = Point::new(
            drag.grab_offset.clamp(0, width as isize - 1),
            drag.grab_offset_y.clamp(0, height as isize - 1),
        );
        Some((drag.tab_id, image, hotspot))
    }

    /// Draw a tab with the given title, in the active tab's colors
    fn render_tab_preview(
        &self,
        title: &str,
        width: usize,
        height: usize,
    ) -> anyhow::Result<Image> {
        let font = self.fonts.title_font()?;
        let metrics = RenderMetrics::with_font_metrics(&font.metrics());
        // Match how the active tab is drawn in the tab bar
        let palette = self
            .palette
            .clone()
            .unwrap_or_else(|| config::TermConfig::new().color_palette());
        let colors = self.fancy_tab_bar_colors(&palette).tabs.active_tab();
        let bg: SrgbaTuple = if self.config.connect_active_tab_to_pane {
            palette.background
        } else {
            colors.bg_color.into()
        };
        let fg: SrgbaTuple = colors.fg_color.into();

        let mut canvas = Canvas::new(width, height);

        // A slightly translucent rounded tab, with a faint outline so that
        // it stands out against backgrounds of the same color
        let radius = metrics.cell_size.height as f32 * 0.35;
        canvas.rounded_rect(radius, [fg.0, fg.1, fg.2], 0.35, 0.92);
        canvas.rounded_rect_inset(1., radius - 1., [bg.0, bg.1, bg.2], 0.92);

        let window = self.window.clone();
        let infos = font.shape(
            title,
            move || {
                if let Some(window) = window {
                    window.notify(TermWindowNotif::InvalidateShapeCache)
                }
            },
            BlockKey::filter_out_synthetic,
            None,
            wezterm_bidi::Direction::LeftToRight,
            None,
            None,
        )?;

        let cell_width = metrics.cell_size.width as f32;
        let cell_height = metrics.cell_size.height as f32;
        let left = (cell_width * 0.5).floor() + 1.;
        let right = width as f32 - left;
        // Fade the title out, rather than cutting it off, if it is too long
        let fade = cell_width * 1.5;
        let text_top = ((height as f32 - cell_height) / 2.).floor();
        let baseline = text_top + cell_height + metrics.descender.get() as f32;

        let mut pen = left;
        for info in infos {
            if pen >= right {
                break;
            }
            let glyph = font.rasterize_glyph(info.glyph_pos, info.font_idx)?;
            let x = (pen + (info.x_offset.get() + glyph.bearing_x.get()) as f32).round() as isize;
            let y =
                (baseline - (info.y_offset.get() + glyph.bearing_y.get()) as f32).round() as isize;
            canvas.draw_glyph(&glyph, x, y, [fg.0, fg.1, fg.2], right - fade, right);
            pen += info.x_advance.get() as f32;
        }

        Ok(canvas.into_image())
    }

    /// The index at which a tab dropped at `coords` would be inserted into
    /// this window's tab bar, or None if `coords` isn't over the tab bar
    fn drop_index_at(&self, coords: Point) -> Option<usize> {
        if !self.show_tab_bar {
            return None;
        }
        let tab_bar_height = self.tab_bar_pixel_height().unwrap_or(0.);
        let border = self.get_os_border();
        let top = if self.config.tab_bar_at_bottom {
            self.dimensions.pixel_height as f32 - (tab_bar_height + border.bottom.get() as f32)
        } else {
            border.top.get() as f32
        };
        let y = coords.y as f32;
        if y < top || y > top + tab_bar_height {
            return None;
        }

        let mut tabs: Vec<(usize, f32)> = self
            .tab_slots()
            .into_iter()
            .map(|(tab_idx, x, width)| (tab_idx, x + width / 2.))
            .collect();
        tabs.sort_by_key(|(idx, _)| *idx);

        let x = coords.x as f32;
        match tabs.iter().find(|(_, center)| x < *center) {
            Some((idx, _)) => Some(*idx),
            None => Some(tabs.last().map(|(idx, _)| idx + 1).unwrap_or(0)),
        }
    }

    /// When this window's tab bar is hidden (with hide_tab_bar_if_only_one_tab),
    /// the index at which a tab dropped at `coords` would be added if the
    /// drop is where the tab bar would be
    fn hidden_tab_bar_drop_index(&self, coords: Point) -> Option<usize> {
        if self.show_tab_bar || !self.config.use_fancy_tab_bar {
            return None;
        }
        let tab_bar_height = self.tab_bar_pixel_height().unwrap_or(0.);
        let border = self.get_os_border();
        let y = coords.y as f32;
        let in_strip = if self.config.tab_bar_at_bottom {
            y >= self.dimensions.pixel_height as f32 - (tab_bar_height + border.bottom.get() as f32)
        } else {
            y <= border.top.get() as f32 + tab_bar_height
        };
        if !in_strip {
            return None;
        }
        Mux::get()
            .get_window(self.mux_window_id)
            .map(|w| w.count_tabs())
    }

    /// A system drag and drop moved over (or, with None, left) this window
    pub(super) fn tab_drag_over(&mut self, coords: Option<Point>, window: &Window) {
        if !OS_TAB_DRAG.with(|d| d.borrow().is_some()) {
            return;
        }
        let drop_index = coords.and_then(|coords| self.drop_index_at(coords));
        if drop_index != self.tab_strip.drop_index {
            self.tab_strip.drop_index = drop_index;
            self.invalidate_fancy_tab_bar();
            window.invalidate();
        }
    }

    /// A tab was dropped onto this window by the system's drag and drop
    pub(super) fn tab_dropped(&mut self, coords: Point, window: &Window) {
        self.tab_drag_over(None, window);
        let drag = match OS_TAB_DRAG.with(|d| d.borrow_mut().take()) {
            Some(drag) => drag,
            None => return,
        };
        let index = self.drop_index_at(coords);

        if drag.torn_off_from.is_some() {
            // The tab already has a window of its own, which the system has
            // just put down here. Only dropping it onto a tab bar puts it
            // into another window: anywhere else, it stays put.
            let index = index.or_else(|| self.hidden_tab_bar_drop_index(coords));
            if index.is_some() {
                self.move_tab_into_window(drag.tab_id, index);
                window.focus();
            } else {
                focus_window_holding_tab(drag.tab_id);
            }
            return;
        }

        if drag.source_window == self.mux_window_id && index.is_none() {
            // Dropped onto its own window, but not onto the tab bar: as
            // with a drop outside of our windows, tear it off
            self.tear_off_tab(drag.tab_id, None);
        } else {
            // Dropped anywhere else onto a window. (That doesn't need to be
            // its tab bar, which is hidden for single-tab windows when
            // hide_tab_bar_if_only_one_tab is set.)
            self.move_tab_into_window(drag.tab_id, index);
            window.focus();
        }
    }

    /// The system drag and drop that this window started has ended
    pub(super) fn tab_drag_ended(&mut self, dropped: bool, cancelled: bool, window: &Window) {
        self.tab_drag_over(None, window);
        let drag = match OS_TAB_DRAG.with(|d| d.borrow_mut().take()) {
            Some(drag) => drag,
            // Already handled by the window it was dropped on
            None => return,
        };
        if let Some(index) = drag.torn_off_from {
            if cancelled {
                // Put it back where it came from, which closes the window
                // that was made for it
                self.move_tab_into_window(drag.tab_id, Some(index));
            } else {
                // Put down outside of our windows; it keeps its new window
                focus_window_holding_tab(drag.tab_id);
            }
            self.invalidate_fancy_tab_bar();
            window.invalidate();
            return;
        }
        if !dropped {
            // Dropped outside of all of our windows
            self.tear_off_tab(drag.tab_id, None);
        }
        self.invalidate_fancy_tab_bar();
        window.invalidate();
    }

    /// Move a tab, from this or another window, into this window at
    /// `index`, or at the end if None
    fn move_tab_into_window(&mut self, tab_id: TabId, index: Option<usize>) {
        let mux = Mux::get();
        let source_window = match mux.window_containing_tab(tab_id) {
            Some(id) => id,
            None => return,
        };
        let tab = match mux.get_tab(tab_id) {
            Some(tab) => tab,
            None => return,
        };

        if source_window == self.mux_window_id {
            let new_idx = {
                let mut window = match mux.get_window_mut(self.mux_window_id) {
                    Some(window) => window,
                    None => return,
                };
                let cur = match window.get_tab_idx_for_id(tab_id) {
                    Some(idx) => idx,
                    None => return,
                };
                let mut to = index.unwrap_or(window.count_tabs());
                // Account for the tab no longer being where it was
                if to > cur {
                    to -= 1;
                }
                if to != cur {
                    let tab = window.remove_tab_idx(cur);
                    window.insert_tab_at_idx(to, &tab);
                }
                to
            };
            self.activate_tab(new_idx as isize).ok();
            return;
        }

        if !can_move_between_windows(&tab) {
            return;
        }

        {
            let mut window = match mux.get_window_mut(source_window) {
                Some(window) => window,
                None => return,
            };
            match window.get_tab_idx_for_id(tab_id) {
                Some(idx) => {
                    window.remove_tab_idx(idx);
                }
                None => return,
            }
        }
        let new_idx = {
            let mut window = match mux.get_window_mut(self.mux_window_id) {
                Some(window) => window,
                None => return,
            };
            let idx = index.unwrap_or(usize::MAX).min(window.count_tabs());
            window.insert_tab_at_idx(idx, &tab);
            idx
        };
        tab.resize(self.terminal_size);
        // Close the source window if that was its last tab
        mux.prune_dead_windows();

        self.activate_tab(new_idx as isize).ok();
        self.update_title();
    }

    /// Hold the current tab width until the mouse leaves the tab bar
    pub(super) fn lock_tab_widths(&mut self) {
        if !self.config.use_fancy_tab_bar || !self.config.fixed_width_tabs {
            return;
        }
        // The width the tabs are shown at, which a tab that is opening or
        // closing doesn't have
        let width = self.tab_anim.borrow().tab_width;
        if let Some(width) = width {
            self.tab_strip.width_lock.replace(width);
        }
    }

    /// Update the hovered-tab and width-lock state for the UI item now
    /// under the mouse
    pub(super) fn update_tab_hover(
        &mut self,
        item_type: Option<&UIItemType>,
        context: &dyn WindowOps,
    ) {
        let hovered = match item_type {
            Some(UIItemType::TabBar(TabBarItem::Tab { tab_idx, .. }))
            | Some(UIItemType::CloseTab(tab_idx)) => Some(*tab_idx),
            _ => None,
        };
        let in_tab_bar = matches!(
            item_type,
            Some(UIItemType::TabBar(_)) | Some(UIItemType::CloseTab(_))
        );

        let mut changed = false;
        if !in_tab_bar && self.tab_strip.width_lock.take().is_some() {
            changed = true;
        }
        if hovered != self.tab_strip.hovered_tab {
            self.tab_strip.hovered_tab = hovered;
            changed = true;
        }
        if changed {
            self.invalidate_fancy_tab_bar();
            context.invalidate();
        }
    }

    /// Scroll the overflowing tab strip by `delta` tabs
    pub(super) fn scroll_tab_strip(&mut self, delta: isize, context: &dyn WindowOps) {
        let first = self.tab_strip.first_visible.get() as isize + delta;
        // The upper bound is applied when the tab bar is laid out
        self.tab_strip.first_visible.set(first.max(0) as usize);
        self.invalidate_fancy_tab_bar();
        context.invalidate();
    }
}

/// Focus the GUI window that holds `tab_id`
fn focus_window_holding_tab(tab_id: TabId) {
    let Some(mux_window_id) = Mux::get().window_containing_tab(tab_id) else {
        return;
    };
    let Some(fe) = crate::frontend::try_front_end() else {
        return;
    };
    if let Some(gui) = fe
        .gui_windows()
        .into_iter()
        .find(|gui| gui.mux_window_id == mux_window_id)
    {
        gui.window.focus();
    }
}

/// Tabs in a remote mux domain are owned by the mux server, which has no
/// way to be told that a tab moved window, so they have to stay put
fn can_move_between_windows(tab: &Arc<Tab>) -> bool {
    let mux = Mux::get();
    for pos in tab.iter_panes_ignoring_zoom() {
        if let Some(domain) = mux.get_domain(pos.pane.domain_id()) {
            if domain.detachable() {
                log::warn!(
                    "Not moving tab {} to another window: pane {} is in the \
                     remote domain {}",
                    tab.tab_id(),
                    pos.pane.pane_id(),
                    domain.domain_name()
                );
                return false;
            }
        }
    }
    true
}

/// A small RGBA drawing surface for the drag preview, holding
/// premultiplied colors until it is converted into an image
struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![[0.; 4]; width * height],
        }
    }

    /// Composite `color` with `alpha` coverage over the pixel at x, y
    fn blend(&mut self, x: usize, y: usize, color: [f32; 3], alpha: f32) {
        if x >= self.width || y >= self.height || alpha <= 0. {
            return;
        }
        let alpha = alpha.min(1.);
        let dest = &mut self.pixels[y * self.width + x];
        for i in 0..3 {
            dest[i] = color[i] * alpha + dest[i] * (1. - alpha);
        }
        dest[3] = alpha + dest[3] * (1. - alpha);
    }

    /// Fill a rounded rectangle covering the canvas, inset by `inset`
    /// pixels, with antialiased corners
    fn rounded_rect_inset(&mut self, inset: f32, radius: f32, color: [f32; 3], alpha: f32) {
        let radius = radius.max(0.);
        let min_x = inset;
        let min_y = inset;
        let max_x = self.width as f32 - inset;
        let max_y = self.height as f32 - inset;
        for y in 0..self.height {
            for x in 0..self.width {
                // Distance from the pixel center to the rounded rect edge
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let cx = px.clamp(min_x + radius, max_x - radius);
                let cy = py.clamp(min_y + radius, max_y - radius);
                let dist = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - radius;
                let edge_x = (px - min_x).min(max_x - px);
                let edge_y = (py - min_y).min(max_y - py);
                let coverage = (0.5 - dist).clamp(0., 1.)
                    * (edge_x + 0.5).clamp(0., 1.)
                    * (edge_y + 0.5).clamp(0., 1.);
                self.blend(x, y, color, coverage * alpha);
            }
        }
    }

    fn rounded_rect(&mut self, radius: f32, color: [f32; 3], strength: f32, alpha: f32) {
        self.rounded_rect_inset(0., radius, color, strength * alpha);
    }

    /// Draw a rasterized glyph with its top left at x, y, fading it out
    /// between fade_start and fade_end horizontally
    fn draw_glyph(
        &mut self,
        glyph: &wezterm_font::rasterizer::RasterizedGlyph,
        x: isize,
        y: isize,
        color: [f32; 3],
        fade_start: f32,
        fade_end: f32,
    ) {
        for gy in 0..glyph.height {
            for gx in 0..glyph.width {
                let dx = x + gx as isize;
                let dy = y + gy as isize;
                if dx < 0 || dy < 0 {
                    continue;
                }
                let fade = if (dx as f32) < fade_start {
                    1.
                } else {
                    ((fade_end - dx as f32) / (fade_end - fade_start)).clamp(0., 1.)
                };
                let src = &glyph.data[(gy * glyph.width + gx) * 4..][..4];
                let coverage = src[3] as f32 / 255.;
                if glyph.has_color {
                    // Premultiplied color glyph, such as an emoji
                    let alpha = coverage * fade;
                    if alpha > 0. {
                        let c = [
                            src[0] as f32 / 255. / coverage,
                            src[1] as f32 / 255. / coverage,
                            src[2] as f32 / 255. / coverage,
                        ];
                        self.blend(dx as usize, dy as usize, c, alpha);
                    }
                } else {
                    self.blend(dx as usize, dy as usize, color, coverage * fade);
                }
            }
        }
    }

    /// Convert to an image with straight (not premultiplied) RGBA pixels
    fn into_image(self) -> Image {
        let mut data = Vec::with_capacity(self.width * self.height * 4);
        for [r, g, b, a] in self.pixels {
            if a > 0. {
                data.push(((r / a).min(1.) * 255.) as u8);
                data.push(((g / a).min(1.) * 255.) as u8);
                data.push(((b / a).min(1.) * 255.) as u8);
            } else {
                data.extend_from_slice(&[0, 0, 0]);
            }
            data.push((a * 255.) as u8);
        }
        Image::from_raw(self.width, self.height, data)
    }
}
