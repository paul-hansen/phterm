use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use smithay_client_toolkit::compositor::SurfaceData;
use smithay_client_toolkit::reexports::csd_frame::FrameClick;
use smithay_client_toolkit::seat::pointer::{
    PointerData, PointerDataExt, PointerEvent, PointerEventKind, PointerHandler,
};
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_pointer::{ButtonState, WlPointer};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Proxy, QueueHandle};
use wezterm_input_types::MousePress;

use crate::wayland::SurfaceUserData;

use super::drag_and_drop::DragAndDropSession;
use super::state::WaylandState;
use super::WaylandConnection;

impl PointerHandler for WaylandState {
    fn pointer_frame(
        &mut self,
        conn: &Connection,
        _qh: &QueueHandle<Self>,
        pointer: &WlPointer,
        events: &[PointerEvent],
    ) {
        let mut pstate = pointer
            .data::<PointerUserData>()
            .unwrap()
            .state
            .lock()
            .unwrap();

        // Events that were passed on to a window, rather than its frame
        let mut passed_on = vec![];
        for (idx, evt) in events.iter().enumerate() {
            if let PointerEventKind::Enter { .. } = &evt.kind {
                let surface_id = evt.surface.id();
                self.active_surface_id = RefCell::new(Some(surface_id.clone()));
                pstate.active_surface_id = Some(surface_id);
            }
            if let Some(serial) = event_serial(&evt) {
                *self.last_serial.borrow_mut() = serial;
                if let PointerEventKind::Press { .. } = evt.kind {
                    *self.last_press_serial.borrow_mut() = serial;
                }
                pstate.serial = serial;
            }
            if let Some((pending, events, consumed)) = self.frame_events_for_window(evt) {
                let mut pending = pending.lock().unwrap();
                let mut changed = false;
                for evt in &events {
                    changed |= pending.queue(evt);
                }
                if changed {
                    WaylandConnection::with_window_inner(pending.window_id, move |inner| {
                        inner.dispatch_pending_mouse();
                        Ok(())
                    });
                }
                if consumed {
                    passed_on.push(idx);
                    continue;
                }
            }
            if let Some(pending) = self
                .surface_to_pending
                .get(&self.active_surface_id.borrow().as_ref().unwrap())
            {
                let mut pending = pending.lock().unwrap();
                if pending.queue(evt) {
                    WaylandConnection::with_window_inner(pending.window_id, move |inner| {
                        inner.dispatch_pending_mouse();
                        Ok(())
                    });
                }
            }
        }
        drop(pstate);
        let events: Vec<PointerEvent> = events
            .iter()
            .enumerate()
            .filter(|(idx, _)| !passed_on.contains(idx))
            .map(|(_, evt)| evt.clone())
            .collect();
        self.pointer_window_frame(conn, pointer, &events);
    }
}

pub(super) struct PointerUserData {
    pub(super) pdata: PointerData,
    pub(super) state: Mutex<PointerState>,
}

impl PointerUserData {
    pub(super) fn new(seat: WlSeat) -> Self {
        Self {
            pdata: PointerData::new(seat),
            state: Default::default(),
        }
    }
}

/// Per-pointer state tracked across pointer events.
#[derive(Default)]
pub struct PointerState {
    active_surface_id: Option<ObjectId>,
    serial: u32,
    /// Active drag-and-drop session, if any.
    pub drag_and_drop_session: Option<DragAndDropSession>,
}

impl PointerDataExt for PointerUserData {
    fn pointer_data(&self) -> &PointerData {
        &self.pdata
    }
}

#[derive(Clone, Debug)]
pub struct PendingMouse {
    window_id: usize,
    surface_coords: Option<(f64, f64)>,
    button: Vec<(MousePress, ButtonState)>,
    scroll: Option<(f64, f64)>,
    in_window: bool,
}

impl PendingMouse {
    pub(super) fn create(window_id: usize) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            window_id,
            button: vec![],
            scroll: None,
            surface_coords: None,
            in_window: false,
        }))
    }

    pub(super) fn queue(&mut self, evt: &PointerEvent) -> bool {
        match evt.kind {
            PointerEventKind::Enter { .. } => {
                self.in_window = true;
                false
            }
            PointerEventKind::Leave { .. } => {
                let changed = self.in_window;
                self.surface_coords = None;
                self.in_window = false;
                changed
            }
            PointerEventKind::Motion { .. } => {
                let changed = self.surface_coords.is_none();
                self.surface_coords.replace(evt.position);
                changed
            }
            PointerEventKind::Press { button, .. } | PointerEventKind::Release { button, .. } => {
                fn linux_button(b: u32) -> Option<MousePress> {
                    // See BTN_LEFT and friends in <linux/input-event-codes.h>
                    match b {
                        0x110 => Some(MousePress::Left),
                        0x111 => Some(MousePress::Right),
                        0x112 => Some(MousePress::Middle),
                        _ => None,
                    }
                }
                let button = match linux_button(button) {
                    Some(button) => button,
                    None => return false,
                };
                let changed = self.button.is_empty();
                let button_state = match evt.kind {
                    PointerEventKind::Press { .. } => ButtonState::Pressed,
                    PointerEventKind::Release { .. } => ButtonState::Released,
                    _ => unreachable!(),
                };
                self.button.push((button, button_state));
                changed
            }
            PointerEventKind::Axis {
                horizontal,
                vertical,
                ..
            } => {
                let changed = self.scroll.is_none();
                let (x, y) = self.scroll.take().unwrap_or((0., 0.));
                self.scroll
                    .replace((x + horizontal.absolute, y + vertical.absolute));
                changed
            }
        }
    }

    pub(super) fn next_button(pending: &Arc<Mutex<Self>>) -> Option<(MousePress, ButtonState)> {
        let mut pending = pending.lock().unwrap();
        if pending.button.is_empty() {
            None
        } else {
            Some(pending.button.remove(0))
        }
    }

    pub(super) fn coords(pending: &Arc<Mutex<Self>>) -> Option<(f64, f64)> {
        pending.lock().unwrap().surface_coords.take()
    }

    pub(super) fn scroll(pending: &Arc<Mutex<Self>>) -> Option<(f64, f64)> {
        pending.lock().unwrap().scroll.take()
    }

    pub(super) fn in_window(pending: &Arc<Mutex<Self>>) -> bool {
        pending.lock().unwrap().in_window
    }
}

fn event_serial(event: &PointerEvent) -> Option<u32> {
    Some(match event.kind {
        PointerEventKind::Enter { serial, .. } => serial,
        PointerEventKind::Leave { serial, .. } => serial,
        PointerEventKind::Press { serial, .. } => serial,
        PointerEventKind::Release { serial, .. } => serial,
        _ => return None,
    })
}

impl WaylandState {
    /// After KWin resized a window by its border frame, it keeps sending
    /// pointer events to the frame, as if the button that started it were
    /// still held, until the next click; even once the pointer is over the
    /// window. Such events are passed on to the window, as its own.
    ///
    /// Returns the window's pending mouse state, the events to queue on it,
    /// and whether the frame should ignore `evt`.
    fn frame_events_for_window(
        &self,
        evt: &PointerEvent,
    ) -> Option<(Arc<Mutex<PendingMouse>>, Vec<PointerEvent>, bool)> {
        let parent = evt.surface.data::<SurfaceData>()?.parent_surface()?;
        let window_id = SurfaceUserData::try_from_wl(parent)?.window_id;
        let pending = Arc::clone(self.surface_to_pending.get(&parent.id())?);
        let windows = self.windows.borrow();
        let mut inner = windows.get(&window_id)?.try_borrow_mut().ok()?;

        let as_window = |kind| PointerEvent {
            surface: parent.clone(),
            position: evt.position,
            kind,
        };

        if let PointerEventKind::Leave { serial } = evt.kind {
            if !std::mem::take(&mut inner.pointer_from_frame) {
                return None;
            }
            return Some((
                pending,
                vec![as_window(PointerEventKind::Leave { serial })],
                false,
            ));
        }

        let (x, y) =
            inner
                .window_frame
                .window_coords(&evt.surface.id(), evt.position.0, evt.position.1)?;
        if !inner.contains_surface_point(x, y) {
            if !std::mem::take(&mut inner.pointer_from_frame) {
                return None;
            }
            // Back over the frame
            let leave = as_window(PointerEventKind::Leave { serial: 0 });
            return Some((pending, vec![leave], false));
        }

        let mut events = vec![];
        if !inner.pointer_from_frame {
            inner.pointer_from_frame = true;
            inner.window_frame.click_point_left();
            events.push(as_window(PointerEventKind::Enter { serial: 0 }));
        }
        let kind = match &evt.kind {
            PointerEventKind::Enter { .. } => PointerEventKind::Motion { time: 0 },
            kind => kind.clone(),
        };
        events.push(PointerEvent {
            surface: parent.clone(),
            position: (x, y),
            kind,
        });
        Some((pending, events, true))
    }

    fn pointer_window_frame(
        &mut self,
        conn: &Connection,
        pointer: &WlPointer,
        events: &[PointerEvent],
    ) {
        let windows = self.windows.borrow();

        for evt in events {
            let surface = &evt.surface;
            if surface.id() == self.active_surface_id.borrow().as_ref().unwrap().clone() {
                let (x, y) = evt.position;
                let parent_surface = match evt.surface.data::<SurfaceData>() {
                    Some(data) => match data.parent_surface() {
                        Some(sd) => sd,
                        None => continue,
                    },
                    None => continue,
                };

                let wid = SurfaceUserData::from_wl(parent_surface).window_id;
                let mut inner = windows.get(&wid).unwrap().borrow_mut();

                match evt.kind {
                    PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                        let cursor = inner
                            .window_frame
                            .click_point_moved(&evt.surface.id(), x, y);
                        if let (Some(cursor), Some(themed)) = (cursor, self.pointer.as_ref()) {
                            if let Err(err) = themed.set_cursor(conn, cursor) {
                                log::error!("set_cursor: {err}");
                            }
                        }
                    }
                    PointerEventKind::Leave { .. } => {
                        inner.window_frame.click_point_left();
                    }
                    PointerEventKind::Press { button, serial, .. }
                    | PointerEventKind::Release { button, serial, .. } => {
                        let pressed = if matches!(evt.kind, PointerEventKind::Press { .. }) {
                            true
                        } else {
                            false
                        };
                        let click = match button {
                            0x110 => FrameClick::Normal,
                            0x111 => FrameClick::Alternate,
                            _ => continue,
                        };
                        if let Some(action) = inner.window_frame.on_click(click, pressed) {
                            inner.frame_action(pointer, serial, action);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}
