use smithay_client_toolkit::data_device_manager::data_device::DataDeviceHandler;
use smithay_client_toolkit::data_device_manager::data_offer::DataOfferHandler;
use smithay_client_toolkit::data_device_manager::data_source::DataSourceHandler;
use smithay_client_toolkit::data_device_manager::WritePipe;
use smithay_client_toolkit::reexports::client::protocol::wl_data_device::WlDataDevice;
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::Proxy;

use crate::wayland::pointer::PointerUserData;
use crate::wayland::{SurfaceUserData, WaylandConnection};
use crate::WindowEvent;
use wayland_client::protocol::wl_data_source::WlDataSource;

use super::copy_and_paste::write_selection_to_pipe;
use super::drag_and_drop::{DragAndDropSession, WindowAndPipe};
use super::state::WaylandState;

pub(super) const TEXT_MIME_TYPE: &str = "text/plain;charset=utf-8";
pub(super) const URI_MIME_TYPE: &str = "text/uri-list";
/// Offered by drags started with `start_internal_drag`. The data itself
/// is never transferred: only our own windows understand this type, and
/// they share the drag state in-process.
pub(super) const INTERNAL_DRAG_MIME_TYPE: &str = "application/x-wezterm-internal-drag";

/// Tell `window_id` about the pointer position during an internal drag
fn dispatch_internal_drag(window_id: usize, x: f64, y: f64, dropped: bool) {
    WaylandConnection::with_window_inner(window_id, move |inner| {
        let coords = inner.surface_point_to_pixels(x, y);
        inner.dispatch_event(if dropped {
            WindowEvent::InternalDragDrop { coords }
        } else {
            WindowEvent::InternalDragMotion { coords }
        });
        Ok(())
    });
}

impl WaylandState {
    /// If `source` is our internal drag, finish it and tell the window
    /// that started it how it ended. Returns false if it isn't ours.
    fn end_internal_drag(&mut self, source: &WlDataSource, finished: bool) -> bool {
        match &self.internal_drag {
            Some(drag) if drag.source.inner() == source => {}
            _ => return false,
        }
        let drag = self.internal_drag.take().unwrap();
        let dropped = finished || drag.dropped;
        // Released over something that didn't take it, as opposed to the
        // drag being called off without a drop
        let cancelled = !dropped && !drag.drop_performed;
        // Not attached to a window created after the drag ended
        self.pending_drag_attach.take();
        // Destroyed before the source, which it would otherwise outlive
        if let Some(toplevel_drag) = drag.toplevel_drag {
            toplevel_drag.destroy();
        }
        drag.icon.destroy();
        source.destroy();
        let window_id = drag.window_id;
        log::trace!(
            "internal drag ended for window {window_id}, dropped={dropped} cancelled={cancelled}"
        );
        WaylandConnection::with_window_inner(window_id, move |inner| {
            inner.dispatch_event(WindowEvent::InternalDragEnded { dropped, cancelled });
            Ok(())
        });
        true
    }
}

impl DataDeviceHandler for WaylandState {
    fn enter(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        data_device: &WlDataDevice,
        x: f64,
        y: f64,
        _surface: &WlSurface,
    ) {
        let data = match self.data_device {
            Some(ref dv) if dv.inner() == data_device => dv.data(),
            _ => {
                log::warn!("No existing device manager for {:?}", data_device);
                return;
            }
        };

        let drag_offer = data.drag_offer().unwrap();

        log::trace!("Data offer entered: {:?}", drag_offer);

        // Skip the event if not for a top-level surface (no associated top-level user data)
        let window_id = match SurfaceUserData::try_from_wl(&drag_offer.surface) {
            Some(userdata) => userdata.window_id,
            None => return,
        };

        let internal = drag_offer.with_mime_types(|mime_types| {
            log::trace!("Data offer mime_types: {:?}", mime_types);
            mime_types.iter().any(|s| s == INTERNAL_DRAG_MIME_TYPE)
        });

        if internal {
            drag_offer.accept_mime_type(
                *self.last_serial.borrow(),
                Some(INTERNAL_DRAG_MIME_TYPE.to_string()),
            );
            drag_offer.set_actions(DndAction::Move, DndAction::Move);
            dispatch_internal_drag(window_id, x, y, false);
        } else {
            drag_offer.with_mime_types(|mime_types| {
                if let Some(mime) = mime_types.iter().find(|s| *s == URI_MIME_TYPE) {
                    drag_offer.accept_mime_type(*self.last_serial.borrow(), Some(mime.clone()));
                }
            });

            drag_offer.set_actions(DndAction::None | DndAction::Copy, DndAction::None);
        }

        let pointer = self.pointer.as_mut().unwrap();
        let mut pstate = pointer
            .pointer()
            .data::<PointerUserData>()
            .unwrap()
            .state
            .lock()
            .unwrap();

        pstate.drag_and_drop_session = Some(DragAndDropSession {
            window_id,
            drag_offer,
            internal,
            x,
            y,
        });
        log::trace!("DnD: session started for window_id={}", window_id);
    }

    fn leave(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        _data_device: &WlDataDevice,
    ) {
        let pointer = self.pointer.as_mut().unwrap();
        let mut pstate = pointer
            .pointer()
            .data::<PointerUserData>()
            .unwrap()
            .state
            .lock()
            .unwrap();
        if let Some(session) = pstate.drag_and_drop_session.take() {
            if session.internal {
                let window_id = session.window_id;
                WaylandConnection::with_window_inner(window_id, move |inner| {
                    inner.dispatch_event(WindowEvent::InternalDragLeave);
                    Ok(())
                });
            }
            session.drag_offer.destroy();
            log::trace!("DnD: session ended for window_id={}", session.window_id);
        }
    }

    fn motion(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        _data_device: &WlDataDevice,
        x: f64,
        y: f64,
    ) {
        let pointer = self.pointer.as_mut().unwrap();
        let mut pstate = pointer
            .pointer()
            .data::<PointerUserData>()
            .unwrap()
            .state
            .lock()
            .unwrap();
        if let Some(session) = pstate.drag_and_drop_session.as_mut() {
            session.x = x;
            session.y = y;
            if session.internal {
                dispatch_internal_drag(session.window_id, x, y, false);
            }
        }
    }

    fn selection(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        data_device: &WlDataDevice,
    ) {
        let offer = match self.data_device {
            Some(ref dv) if dv.inner() == data_device => dv.data().selection_offer(),
            _ => {
                return;
            }
        };
        if let Some(offer) = offer {
            if !offer.with_mime_types(|mime_types| mime_types.iter().any(|s| s == TEXT_MIME_TYPE)) {
                return;
            }
            // The compositor sends the selection event once per client.
            // ref: https://github.com/wezterm/wezterm/issues/6685
            self.copy_paste_offer
                .lock()
                .unwrap()
                .confirm_selection(offer);
        }
    }

    fn drop_performed(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        _data_device: &WlDataDevice,
    ) {
        let pointer = self.pointer.as_mut().unwrap();
        let mut pstate = pointer
            .pointer()
            .data::<PointerUserData>()
            .unwrap()
            .state
            .lock()
            .unwrap();
        let Some(mut dnd_session) = pstate.drag_and_drop_session.take() else {
            log::warn!("DnD: in drop_performed but no session active");
            return;
        };
        drop(pstate);
        if dnd_session.internal {
            dispatch_internal_drag(dnd_session.window_id, dnd_session.x, dnd_session.y, true);
            if let Some(drag) = self.internal_drag.as_mut() {
                drag.dropped = true;
            }
            dnd_session.drag_offer.finish();
            dnd_session.drag_offer.destroy();
            return;
        }
        if let Some(WindowAndPipe { window_id, read }) = dnd_session.create_pipe_for_drop() {
            std::thread::spawn(move || {
                if let Some(paths) = DragAndDropSession::read_paths_from_pipe(read) {
                    DragAndDropSession::dispatch_dropped_files(window_id, paths);
                }
            });
        }
    }
}

impl DataOfferHandler for WaylandState {
    // Ignore drag and drop events
    fn source_actions(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        _offer: &mut smithay_client_toolkit::data_device_manager::data_offer::DragOffer,
        _actions: wayland_client::protocol::wl_data_device_manager::DndAction,
    ) {
    }

    fn selected_action(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        _offer: &mut smithay_client_toolkit::data_device_manager::data_offer::DragOffer,
        _actions: wayland_client::protocol::wl_data_device_manager::DndAction,
    ) {
    }
}

// We seem to ignore all events other than sending_request and cancelled
impl DataSourceHandler for WaylandState {
    fn accept_mime(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        _source: &wayland_client::protocol::wl_data_source::WlDataSource,
        _mime: Option<String>,
    ) {
    }

    fn send_request(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        source: &wayland_client::protocol::wl_data_source::WlDataSource,
        mime: String,
        fd: WritePipe,
    ) {
        if mime != TEXT_MIME_TYPE {
            return;
        }

        if let Some((cp_source, data)) = &self.copy_paste_source {
            if cp_source.inner() != source {
                return;
            }
            write_selection_to_pipe(fd, data);
        }
    }

    fn cancelled(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        source: &wayland_client::protocol::wl_data_source::WlDataSource,
    ) {
        if self.end_internal_drag(source, false) {
            return;
        }
        self.copy_paste_source.take();
        source.destroy();
    }

    fn dnd_dropped(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        source: &wayland_client::protocol::wl_data_source::WlDataSource,
    ) {
        if let Some(drag) = self.internal_drag.as_mut() {
            if drag.source.inner() == source {
                drag.drop_performed = true;
            }
        }
    }

    fn dnd_finished(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        source: &wayland_client::protocol::wl_data_source::WlDataSource,
    ) {
        self.end_internal_drag(source, true);
    }

    fn action(
        &mut self,
        _conn: &wayland_client::Connection,
        _qh: &wayland_client::QueueHandle<Self>,
        _source: &wayland_client::protocol::wl_data_source::WlDataSource,
        _action: wayland_client::protocol::wl_data_device_manager::DndAction,
    ) {
    }
}
