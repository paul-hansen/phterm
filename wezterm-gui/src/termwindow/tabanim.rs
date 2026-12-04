//! Animations for the fancy tab bar.
//!
//! The tab bar is laid out afresh for every frame from the current state
//! of the window's tabs. This keeps track of how the tabs were shown in the
//! previous frames, so that the layout can ease towards the current state
//! rather than jumping straight to it:
//!
//! * a tab that opens grows from nothing and fades in, and one that closes
//!   is kept in the layout as a "ghost" that shrinks and fades out, so that
//!   its neighbors glide into place. The width shared by fixed width tabs
//!   eases to its new value at the same pace, which keeps the strip of tabs
//!   exactly as wide as it was all the way through.
//! * a tab that changes place, by being moved, or when the strip of tabs is
//!   scrolled, or when a tab that was being dragged is let go, slides from
//!   where it was shown to its new place.
//! * the colors of the tabs fade between the active and inactive styles,
//!   and with connect_active_tab_to_pane, the active tab's shape slides
//!   over from the previously active tab.
//! * a tab's hover background fades in and out.
use crate::tabbar::TabEntry;
use mux::tab::TabId;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use window::RectF;

/// The fraction of the way through an animation at `now`
fn progress(start: Instant, now: Instant, duration: Duration) -> f32 {
    if duration.is_zero() {
        return 1.;
    }
    (now.saturating_duration_since(start).as_secs_f32() / duration.as_secs_f32()).clamp(0., 1.)
}

/// Starts quickly and settles gently, which is what makes things look
/// like they respond straight away
fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn lerp_rect(a: RectF, b: RectF, t: f32) -> RectF {
    euclid::rect(
        lerp(a.min_x(), b.min_x(), t),
        lerp(a.min_y(), b.min_y(), t),
        lerp(a.width(), b.width(), t),
        lerp(a.height(), b.height(), t),
    )
}

/// A value that eases towards a target whenever the target changes
#[derive(Clone, Copy, Debug)]
struct Level {
    from: f32,
    to: f32,
    start: Option<Instant>,
}

impl Level {
    fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: None,
        }
    }

    fn value(&self, now: Instant, duration: Duration) -> f32 {
        match self.start {
            Some(start) => lerp(self.from, self.to, ease_out(progress(start, now, duration))),
            None => self.to,
        }
    }

    fn busy(&self, now: Instant, duration: Duration) -> bool {
        matches!(self.start, Some(start) if progress(start, now, duration) < 1.)
    }

    fn set(&mut self, target: f32, now: Instant, duration: Duration) {
        if target != self.to {
            self.from = self.value(now, duration);
            self.to = target;
            self.start = Some(now);
        }
    }

    fn snap(&mut self, value: f32) {
        *self = Self::new(value);
    }
}

struct TabState {
    /// When the tab opened, if it is growing into place
    appear: Option<Instant>,
    /// The horizontal offset from its place in the layout at which the tab
    /// started sliding, and when
    slide: Option<(f32, Instant)>,
    /// Where the tab was shown, and how wide, in the last frame
    shown: Option<(f32, f32)>,
    /// 1 for the active tab and 0 for the others
    active: Level,
    /// 1 when the mouse is over the tab
    hover: Level,
    /// The tab's last title, to show while it closes
    entry: TabEntry,
}

/// A tab that has closed, shrinking away
pub struct Ghost {
    pub tab_id: TabId,
    pub entry: TabEntry,
    start: Instant,
    /// How wide it was when it closed
    pub width: f32,
}

/// Where each tab goes, in order, in the tab bar
pub enum Slot {
    /// An index into the live tabs passed to TabAnimator::order
    Live(usize),
    /// An index into TabAnimator::ghosts
    Ghost(usize),
}

/// How to draw a tab
pub struct TabLook {
    /// How much of its full width it takes up: less than 1 while it grows
    /// in or shrinks away
    pub scale: f32,
    pub opacity: f32,
    /// How active the tab looks, from 0 to 1, while it changes
    pub active: f32,
    pub hover: f32,
}

impl TabLook {
    pub const STILL: Self = Self {
        scale: 1.,
        opacity: 1.,
        active: 0.,
        hover: 0.,
    };
}

#[derive(Default)]
pub struct TabAnimator {
    /// The time of the frame being laid out
    now: Option<Instant>,
    duration: Duration,
    /// Whether the last frame was laid out, so that the tabs that were
    /// already open when the window appeared aren't animated in
    initialized: bool,
    tabs: HashMap<TabId, TabState>,
    pub ghosts: Vec<Ghost>,
    /// The tabs shown in the last frame, in order, including ghosts
    shown_order: Vec<TabId>,
    /// The live tabs shown in the last frame, in order
    shown_live: Vec<TabId>,
    first_visible: usize,
    /// The tab that was being dragged in the last frame
    dragged: Option<TabId>,
    width: Option<Level>,
    /// The window width and cell width that the last frame was laid out
    /// for; when they change, the layout snaps to its new size
    layout_key: (usize, isize),
    /// The active tab's outline in the last frame, and the start of an
    /// animation of it moving to another tab
    bubble: Option<RectF>,
    bubble_from: Option<(RectF, Instant)>,
    active_id: Option<TabId>,
    /// Set while laying out a frame if anything is still moving
    busy: bool,
    /// Where the layout put each live tab (index, left, width), before any
    /// of them are moved by an animation or a drag, for working out where
    /// a dragged tab would go
    pub slots: Vec<(usize, f32, f32)>,
    /// The width given to fixed width tabs in the last frame
    pub tab_width: Option<f32>,
}

impl TabAnimator {
    /// Start laying out a frame. `duration` is None when animations are off.
    pub fn begin(&mut self, duration: Option<Duration>, layout_key: (usize, isize)) {
        let now = Instant::now();
        self.busy = false;
        match duration {
            Some(duration) => {
                self.now = Some(now);
                self.duration = duration;
            }
            None => {
                // Forget anything in flight
                self.now = None;
                self.ghosts.clear();
                self.bubble_from = None;
                self.width = None;
                for tab in self.tabs.values_mut() {
                    tab.appear = None;
                    tab.slide = None;
                    tab.active.snap(tab.active.to);
                    tab.hover.snap(tab.hover.to);
                }
            }
        }
        if layout_key != self.layout_key {
            self.layout_key = layout_key;
            self.width = None;
        }
    }

    pub fn enabled(&self) -> bool {
        self.now.is_some()
    }

    /// Whether something was still moving in the last frame, so that the
    /// tab bar needs to be laid out again for the next
    pub fn is_busy(&self) -> bool {
        self.busy
    }

    fn now(&self) -> Instant {
        self.now.unwrap_or_else(Instant::now)
    }

    /// Take note of the window's tabs, which ones are active and under the
    /// mouse, and start animating those that have opened, closed or changed.
    pub fn update_tabs(
        &mut self,
        entries: &[&TabEntry],
        active: Option<TabId>,
        hovered: Option<TabId>,
    ) {
        let now = self.now();
        let duration = self.duration;
        let enabled = self.enabled();
        let live: HashSet<TabId> = entries.iter().filter_map(|e| e.tab_id).collect();

        // Tabs that have gone become ghosts, if they were in view
        let gone: Vec<TabId> = self
            .tabs
            .keys()
            .filter(|id| !live.contains(id))
            .copied()
            .collect();
        for id in gone {
            let tab = self.tabs.remove(&id).expect("listed above");
            if !enabled || !self.shown_live.contains(&id) {
                continue;
            }
            if let Some((_, width)) = tab.shown {
                self.ghosts.push(Ghost {
                    tab_id: id,
                    entry: tab.entry,
                    start: now,
                    width,
                });
            }
        }
        // A tab that comes back while it's still closing (for instance,
        // when dragging it out of the window is cancelled) grows back in
        self.ghosts.retain(|ghost| !live.contains(&ghost.tab_id));
        self.ghosts
            .retain(|ghost| progress(ghost.start, now, duration) < 1.);

        for entry in entries {
            let Some(id) = entry.tab_id else { continue };
            let is_active = if Some(id) == active { 1. } else { 0. };
            let is_hovered = if Some(id) == hovered { 1. } else { 0. };
            match self.tabs.get_mut(&id) {
                Some(tab) => {
                    tab.entry = (*entry).clone();
                    if enabled {
                        tab.active.set(is_active, now, duration);
                        // Hover fades take half as long: they follow the
                        // mouse, and mustn't lag behind it
                        tab.hover.set(is_hovered, now, duration / 2);
                    } else {
                        tab.active.snap(is_active);
                        tab.hover.snap(is_hovered);
                    }
                }
                None => {
                    let grow = enabled && self.initialized;
                    self.tabs.insert(
                        id,
                        TabState {
                            appear: grow.then_some(now),
                            slide: None,
                            shown: None,
                            active: Level::new(is_active),
                            hover: Level::new(is_hovered),
                            entry: (*entry).clone(),
                        },
                    );
                }
            }
        }
        self.initialized = true;

        if active != self.active_id {
            self.active_id = active;
            // The active tab's shape slides over from where it was
            self.bubble_from = match (enabled, self.bubble) {
                (true, Some(rect)) => Some((rect, now)),
                _ => None,
            };
        }
    }

    /// Ease the width shared by fixed width tabs towards `target`
    pub fn tab_width(&mut self, target: f32) -> f32 {
        let now = self.now();
        let duration = self.duration;
        let width = match (&mut self.width, self.now.is_some()) {
            (Some(level), true) => {
                level.set(target, now, duration);
                if level.busy(now, duration) {
                    self.busy = true;
                }
                level.value(now, duration)
            }
            (width, _) => {
                width.replace(Level::new(target));
                target
            }
        };
        self.tab_width = Some(width);
        width
    }

    /// The order to lay out the tabs in: the live tabs that are in view,
    /// given by their ids, with the ghosts of those that have closed in
    /// the places they were in
    pub fn order(&self, live: &[TabId]) -> Vec<Slot> {
        let ghosts: Vec<TabId> = self.ghosts.iter().map(|ghost| ghost.tab_id).collect();
        merge_order(&self.shown_order, live, &ghosts)
    }

    /// Note the order the tabs were laid out in
    pub fn set_order(&mut self, order: Vec<TabId>) {
        self.shown_order = order;
    }

    /// How to draw a live tab
    pub fn look(&mut self, id: TabId) -> TabLook {
        let now = self.now();
        let duration = self.duration;
        let Some(tab) = self.tabs.get_mut(&id) else {
            return TabLook::STILL;
        };
        let mut busy = tab.active.busy(now, duration) || tab.hover.busy(now, duration / 2);
        let (scale, opacity) = match tab.appear {
            Some(start) => {
                let t = progress(start, now, duration);
                if t >= 1. {
                    tab.appear = None;
                } else {
                    busy = true;
                }
                // The title fades in once there's some room for it
                (ease_out(t), ((t - 0.3) / 0.7).clamp(0., 1.))
            }
            None => (1., 1.),
        };
        self.busy |= busy;
        TabLook {
            scale,
            opacity,
            active: tab.active.value(now, duration),
            hover: tab.hover.value(now, duration / 2),
        }
    }

    /// How to draw a ghost
    pub fn ghost_look(&mut self, ghost_idx: usize) -> TabLook {
        let now = self.now();
        let t = progress(self.ghosts[ghost_idx].start, now, self.duration);
        self.busy = true;
        TabLook {
            scale: 1. - ease_out(t),
            // Fade out quickly, before the title gets squashed
            opacity: (1. - 2. * t).max(0.),
            active: 0.,
            hover: 0.,
        }
    }

    /// Given where the layout put the live tabs in view (id, index, left,
    /// width), work out how far each one should be moved from there, to
    /// slide it from where it was shown before
    pub fn slide_offsets(
        &mut self,
        placed: &[(TabId, usize, f32, f32)],
        first_visible: usize,
        dragged: Option<TabId>,
    ) -> HashMap<TabId, f32> {
        let now = self.now();
        let duration = self.duration;
        self.slots = placed
            .iter()
            .map(|(_, idx, left, width)| (*idx, *left, *width))
            .collect();
        let live: Vec<TabId> = placed.iter().map(|(id, ..)| *id).collect();

        if self.enabled() {
            // The tabs move to new places when they're put in a different
            // order, when the strip of tabs is scrolled, and when a tab
            // that was dragged is let go. Opening and closing tabs move the
            // others smoothly by themselves.
            let common: Vec<TabId> = self
                .shown_live
                .iter()
                .filter(|id| live.contains(id))
                .copied()
                .collect();
            let reordered = !live
                .iter()
                .filter(|id| common.contains(id))
                .eq(common.iter());
            let scrolled = first_visible != self.first_visible;
            let dropped = self.dragged.is_some() && self.dragged != dragged;

            if reordered || scrolled || dropped {
                let mut scroll_shift = None;
                for (id, _, left, _) in placed {
                    let Some(tab) = self.tabs.get_mut(id) else {
                        continue;
                    };
                    if let Some((shown_left, _)) = tab.shown {
                        let offset = shown_left - left;
                        if scroll_shift.is_none() && self.shown_live.contains(id) {
                            scroll_shift = Some(offset);
                        }
                        tab.slide = (offset.abs() >= 0.5).then_some((offset, now));
                    }
                }
                if scrolled {
                    // Tabs scrolled into view come in from the side, along
                    // with the rest
                    for (id, ..) in placed {
                        if self.shown_live.contains(id) {
                            continue;
                        }
                        if let (Some(tab), Some(shift)) = (self.tabs.get_mut(id), scroll_shift) {
                            if tab.appear.is_none() {
                                tab.slide = Some((shift, now));
                            }
                        }
                    }
                }
            }
        }
        self.first_visible = first_visible;
        self.dragged = dragged;
        self.shown_live = live;

        let mut offsets = HashMap::new();
        for (id, ..) in placed {
            let Some(tab) = self.tabs.get_mut(id) else {
                continue;
            };
            if let Some((offset, start)) = tab.slide {
                let t = progress(start, now, duration);
                if t >= 1. {
                    tab.slide = None;
                } else {
                    self.busy = true;
                    offsets.insert(*id, offset * (1. - ease_out(t)));
                }
            }
        }
        offsets
    }

    /// Note where a tab was shown, once everything has moved it
    pub fn shown_at(&mut self, id: TabId, left: f32, width: f32) {
        if let Some(tab) = self.tabs.get_mut(&id) {
            tab.shown = Some((left, width));
        }
    }

    /// Where to draw the active tab's shape, given the outline of the
    /// active tab: on the way over from the previous active tab, while
    /// the active tab changes
    pub fn bubble(&mut self, target: Option<RectF>) -> Option<RectF> {
        let now = self.now();
        let rect = match (target, self.bubble_from) {
            (Some(target), Some((from, start))) => {
                let t = progress(start, now, self.duration);
                if t >= 1. {
                    self.bubble_from = None;
                    Some(target)
                } else {
                    self.busy = true;
                    Some(lerp_rect(from, target, ease_out(t)))
                }
            }
            (target, _) => target,
        };
        self.bubble = rect;
        rect
    }

    /// Whether the active tab's shape is on its way between tabs
    pub fn bubble_moving(&self) -> bool {
        self.bubble_from.is_some()
    }
}

/// Put the `ghosts` of closed tabs among the `live` tabs, in the places
/// they had in `shown_order`, the order of the last frame
fn merge_order(shown_order: &[TabId], live: &[TabId], ghosts: &[TabId]) -> Vec<Slot> {
    let mut order: Vec<(TabId, Slot)> = live
        .iter()
        .enumerate()
        .map(|(idx, id)| (*id, Slot::Live(idx)))
        .collect();
    let mut placed: Vec<(usize, usize)> = ghosts
        .iter()
        .enumerate()
        .filter_map(|(idx, ghost)| {
            let pos = shown_order.iter().position(|id| id == ghost)?;
            Some((pos, idx))
        })
        .collect();
    placed.sort();
    let find =
        |order: &[(TabId, Slot)], id: &TabId| order.iter().position(|(other, _)| other == id);
    for (pos, ghost_idx) in placed {
        // After the nearest tab before it that is still there, or else
        // before the nearest one after it
        let idx = shown_order[..pos]
            .iter()
            .rev()
            .find_map(|id| find(&order, id).map(|idx| idx + 1))
            .or_else(|| {
                shown_order[pos + 1..]
                    .iter()
                    .find_map(|id| find(&order, id))
            })
            .unwrap_or(order.len());
        order.insert(idx, (ghosts[ghost_idx], Slot::Ghost(ghost_idx)));
    }
    order.into_iter().map(|(_, slot)| slot).collect()
}

impl crate::TermWindow {
    /// How long tab bar animations take, or None if they are turned off
    pub(super) fn tab_animation_duration(&self) -> Option<Duration> {
        let ms = self.config.tab_animation_duration_ms;
        // animation_fps = 1 turns off animations generally
        if ms == 0 || self.config.animation_fps <= 1 {
            None
        } else {
            Some(Duration::from_millis(ms))
        }
    }

    /// When to draw the next frame of a tab bar animation
    pub(super) fn next_tab_animation_frame(&self) -> Instant {
        let fps = self.config.max_fps.max(1);
        Instant::now() + Duration::from_micros(1_000_000 / fps)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn level_eases_to_target() {
        let start = Instant::now();
        let duration = Duration::from_millis(100);
        let mut level = Level::new(0.);
        level.set(1., start, duration);
        assert_eq!(level.value(start, duration), 0.);
        let mid = level.value(start + duration / 2, duration);
        assert!(mid > 0.5 && mid < 1., "{mid}");
        assert_eq!(level.value(start + duration, duration), 1.);
        assert!(!level.busy(start + duration, duration));

        // Changing course part way picks up from where it had got to
        level.set(0., start + duration / 2, duration);
        assert_eq!(level.value(start + duration / 2, duration), mid);
    }

    fn describe(slots: &[Slot]) -> Vec<String> {
        slots
            .iter()
            .map(|slot| match slot {
                Slot::Live(idx) => format!("L{idx}"),
                Slot::Ghost(idx) => format!("G{idx}"),
            })
            .collect()
    }

    #[test]
    fn ghosts_keep_their_place() {
        // Tabs 1 2 3 4; 2 and 3 close
        let order = merge_order(&[1, 2, 3, 4], &[1, 4], &[3, 2]);
        assert_eq!(describe(&order), ["L0", "G1", "G0", "L1"]);

        // The first tab closes
        let order = merge_order(&[1, 2, 3], &[2, 3], &[1]);
        assert_eq!(describe(&order), ["G0", "L0", "L1"]);

        // The last remaining tab closes and a new one opens
        let order = merge_order(&[1], &[5], &[1]);
        assert_eq!(describe(&order), ["L0", "G0"]);

        // A ghost that wasn't shown has nowhere to go
        let order = merge_order(&[1, 2], &[1, 2], &[9]);
        assert_eq!(describe(&order), ["L0", "L1"]);
    }

    #[test]
    fn ease_out_bounds() {
        assert_eq!(ease_out(0.), 0.);
        assert_eq!(ease_out(1.), 1.);
        assert!(ease_out(0.5) > 0.5);
    }
}
