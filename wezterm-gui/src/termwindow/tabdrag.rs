//! Firefox-style tab interactions: dragging tabs to reorder them,
//! tearing them off into a new window, and the sizing/overflow state
//! that the fancy tab bar uses to lay its tabs out.
use crate::tabbar::TabBarItem;
use crate::termwindow::UIItemType;
use config::{Dimension, GeometryOrigin, GuiPosition};
use mux::tab::TabId;
use mux::Mux;
use std::cell::Cell;
use window::{CursorIcon, MouseEvent, WindowOps};

/// How far the pointer must travel, in pixels, after pressing on a tab
/// before the press turns into a drag.
const DRAG_THRESHOLD: isize = 6;

pub struct TabDrag {
    pub tab_id: TabId,
    /// The pointer position minus the left edge of the tab at the time
    /// of the press, so that the tab keeps its position under the pointer
    pub grab_offset: isize,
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
}

impl crate::TermWindow {
    /// Called when the left button is pressed over a tab
    pub(super) fn tab_press(&mut self, tab_idx: usize, item_x: usize, event: &MouseEvent) {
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
            press: event.clone(),
            started: false,
            cursor_x: event.coords.x,
            detached: false,
            awaiting_layout: false,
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
        let detached = can_tear_off && self.is_outside_tab_bar(event);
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
            self.tear_off_tab(&drag, event);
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

        let tabs: Vec<(usize, f32, f32)> = self
            .ui_items
            .iter()
            .filter_map(|item| match item.item_type {
                UIItemType::TabBar(TabBarItem::Tab { tab_idx, .. }) => {
                    Some((tab_idx, item.x as f32, item.width as f32))
                }
                _ => None,
            })
            .collect();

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

    /// Move the dragged tab out of this window and into a new one
    fn tear_off_tab(&mut self, drag: &TabDrag, event: &MouseEvent) {
        let mux = Mux::get();
        let workspace = match mux.get_window(self.mux_window_id) {
            Some(window) if window.count_tabs() > 1 => window.get_workspace().to_string(),
            _ => return,
        };
        let tab = match mux.get_tab(drag.tab_id) {
            Some(tab) => tab,
            None => return,
        };

        // Tabs in a remote mux domain are owned by the mux server, which
        // has no way to be told that a tab moved window, so leave them be
        for pos in tab.iter_panes_ignoring_zoom() {
            if let Some(domain) = mux.get_domain(pos.pane.domain_id()) {
                if domain.detachable() {
                    log::warn!(
                        "Not moving tab {} to a new window: pane {} is in \
                         the remote domain {}",
                        drag.tab_id,
                        pos.pane.pane_id(),
                        domain.domain_name()
                    );
                    return;
                }
            }
        }

        self.cancel_overlay_for_tab(drag.tab_id, None);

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

        let builder = mux.new_empty_window(Some(workspace), Some(position));
        let new_window_id = *builder;

        {
            let mut window = match mux.get_window_mut(self.mux_window_id) {
                Some(window) => window,
                None => return,
            };
            match window.get_tab_idx_for_id(drag.tab_id) {
                Some(idx) => {
                    window.remove_tab_idx(idx);
                }
                None => return,
            }
        }

        if let Err(err) = mux.add_tab_to_window(&tab, new_window_id) {
            log::error!(
                "Failed to move tab {} to a new window: {err:#}",
                drag.tab_id
            );
        }
        // Dropping the builder tells the GUI to create the new window
        drop(builder);

        self.update_title();
    }

    /// Hold the current tab width until the mouse leaves the tab bar
    pub(super) fn lock_tab_widths(&mut self) {
        if !self.config.use_fancy_tab_bar || !self.config.fixed_width_tabs {
            return;
        }
        let width = self.ui_items.iter().find_map(|item| match item.item_type {
            UIItemType::TabBar(TabBarItem::Tab { .. }) => Some(item.width as f32),
            _ => None,
        });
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
