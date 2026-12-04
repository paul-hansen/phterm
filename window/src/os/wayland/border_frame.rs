//! A window frame with no title bar, like the border that KWin's Breeze
//! decoration draws: a thin outline and a soft shadow, drawn outside the
//! window, whose inner part resizes the window.
//!
//! It is used for windows that have `RESIZE` but not `TITLE` in
//! `window_decorations`, where neither the compositor nor the fallback frame
//! would otherwise draw anything to resize the window by.

use std::num::NonZeroU32;
use std::sync::Arc;

use smithay_client_toolkit::compositor::{CompositorState, Region, SurfaceData};
use smithay_client_toolkit::error::GlobalError;
use smithay_client_toolkit::globals::ProvidesBoundGlobal;
use smithay_client_toolkit::reexports::csd_frame::{
    FrameAction, FrameClick, ResizeEdge, WindowState,
};
use smithay_client_toolkit::seat::pointer::CursorIcon;
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::subcompositor::{SubcompositorState, SubsurfaceData};
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_shm;
use wayland_client::protocol::wl_subsurface::WlSubsurface;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Dispatch, Proxy, QueueHandle};

/// How far the shadow reaches out from the window, in surface units
const EXTENT: u32 = 24;
/// How far out from the window the frame resizes it
const GRIP: u32 = 8;
/// How far along a side, from a corner, resizes in both directions
const CORNER: f64 = 20.;
/// How far the shadow is moved down, so that it is mostly below the window
const SHADOW_OFFSET: f64 = 4.;
/// The shadow's opacity next to the window
const SHADOW_ACTIVE: f32 = 0.45;
const SHADOW_INACTIVE: f32 = 0.25;
/// The outline is gray, so that it contrasts with both light and dark
/// windows, like Breeze's
const OUTLINE_GRAY: f32 = 0.5;
const OUTLINE_ACTIVE: f32 = 0.45;
const OUTLINE_INACTIVE: f32 = 0.3;

const TOP: usize = 0;
const BOTTOM: usize = 1;
const LEFT: usize = 2;

/// Lets a `WlCompositor` make regions
struct BoundCompositor(WlCompositor);

impl ProvidesBoundGlobal<WlCompositor, { CompositorState::API_VERSION_MAX }> for BoundCompositor {
    fn bound_global(&self) -> Result<WlCompositor, GlobalError> {
        Ok(self.0.clone())
    }
}

#[derive(Debug)]
struct Part {
    subsurface: WlSubsurface,
    surface: WlSurface,
}

impl Drop for Part {
    fn drop(&mut self) {
        self.subsurface.destroy();
        self.surface.destroy();
    }
}

pub struct BorderFrame {
    parts: [Part; 4],
    compositor: BoundCompositor,
    pool: SlotPool,
    state: WindowState,
    resizable: bool,
    /// The size of the window, in surface units
    width: u32,
    height: u32,
    scale: i32,
    /// The radius of the window's rounded corners, in surface units
    radius: f32,
    dirty: bool,
    /// The edge under the pointer
    edge: Option<ResizeEdge>,
}

impl BorderFrame {
    pub fn new<State>(
        parent: &WlSurface,
        shm: &Shm,
        compositor: &CompositorState,
        subcompositor: &Arc<SubcompositorState>,
        queue_handle: &QueueHandle<State>,
    ) -> anyhow::Result<Self>
    where
        State: Dispatch<WlSurface, SurfaceData> + Dispatch<WlSubsurface, SubsurfaceData> + 'static,
    {
        let part = || {
            let (subsurface, surface) =
                subcompositor.create_subsurface(parent.clone(), queue_handle);
            // Drawn below the window, which covers any overlap
            subsurface.place_below(parent);
            Part {
                subsurface,
                surface,
            }
        };
        Ok(Self {
            parts: [part(), part(), part(), part()],
            compositor: BoundCompositor(compositor.wl_compositor().clone()),
            pool: SlotPool::new(1, shm)?,
            state: WindowState::empty(),
            resizable: true,
            width: 1,
            height: 1,
            scale: 1,
            radius: 0.,
            dirty: true,
            edge: None,
        })
    }

    /// The position of each part relative to the window, and its size, in
    /// surface units
    ///
    /// The top and bottom parts reach into the window as far as its corners
    /// are rounded, to draw around them.
    fn geometry(&self, idx: usize) -> (i32, i32, u32, u32) {
        let e = EXTENT as i32;
        let (w, h) = (self.width, self.height);
        let c = self.corner_inset();
        match idx {
            TOP => (-e, -e, w + 2 * EXTENT, EXTENT + c),
            BOTTOM => (-e, (h - c) as i32, w + 2 * EXTENT, EXTENT + c),
            LEFT => (-e, c as i32, EXTENT, h - 2 * c),
            _ => (w as i32, c as i32, EXTENT, h - 2 * c),
        }
    }

    /// The radius of the window's rounded corners, in surface units
    fn radius(&self) -> f64 {
        let max = (self.width.min(self.height) / 2) as f64;
        (self.radius as f64).clamp(0., max)
    }

    /// How far the window's rounded corners reach along its sides
    fn corner_inset(&self) -> u32 {
        self.radius().ceil() as u32
    }

    /// The part of each part that resizes the window, in the part's own
    /// coordinates
    fn grip(&self, idx: usize) -> (i32, i32, i32, i32) {
        let (e, g) = (EXTENT as i32, GRIP as i32);
        let (w, h) = (self.width as i32, self.height as i32);
        let c = self.corner_inset() as i32;
        match idx {
            TOP => (e - g, e - g, w + 2 * g, g),
            BOTTOM => (e - g, c, w + 2 * g, g),
            LEFT => (e - g, 0, g, h - 2 * c),
            _ => (0, 0, g, h - 2 * c),
        }
    }

    /// Whether the part is shown: not when the window fills the screen,
    /// nor on a side that is tiled against something else
    fn shows(&self, idx: usize) -> bool {
        if self
            .state
            .intersects(WindowState::MAXIMIZED | WindowState::FULLSCREEN)
        {
            return false;
        }
        let tiled = match idx {
            TOP => WindowState::TILED_TOP,
            BOTTOM => WindowState::TILED_BOTTOM,
            LEFT => WindowState::TILED_LEFT,
            _ => WindowState::TILED_RIGHT,
        };
        !self.state.contains(tiled)
    }

    pub fn set_scale(&mut self, scale: i32) {
        let scale = scale.max(1);
        if scale != self.scale {
            self.scale = scale;
            self.dirty = true;
        }
    }

    pub fn update_state(&mut self, state: WindowState) {
        let changed = self.state.symmetric_difference(state);
        self.state = state;
        self.dirty |= changed.intersects(
            WindowState::ACTIVATED
                | WindowState::MAXIMIZED
                | WindowState::FULLSCREEN
                | WindowState::TILED,
        );
    }

    pub fn set_resizable(&mut self, resizable: bool) {
        self.resizable = resizable;
    }

    pub fn resize(&mut self, width: NonZeroU32, height: NonZeroU32) {
        if (width.get(), height.get()) != (self.width, self.height) {
            self.width = width.get();
            self.height = height.get();
            self.dirty = true;
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn draw(&mut self) {
        self.dirty = false;
        self.radius = config::configuration().window_corner_radius;
        let scale = self.scale;
        let active = self.state.contains(WindowState::ACTIVATED);
        let (shadow, outline) = if active {
            (SHADOW_ACTIVE, OUTLINE_ACTIVE)
        } else {
            (SHADOW_INACTIVE, OUTLINE_INACTIVE)
        };
        // The width of a device pixel, in surface units, to antialias
        let px = 1. / scale as f64;
        let rect = (self.width as f64, self.height as f64, self.radius());

        for idx in 0..self.parts.len() {
            let part = &self.parts[idx];
            if !self.shows(idx) {
                part.surface.attach(None, 0, 0);
                part.surface.commit();
                continue;
            }
            let (x0, y0, pw, ph) = self.geometry(idx);
            let (bw, bh) = (pw as i32 * scale, ph as i32 * scale);
            let Ok((buffer, canvas)) =
                self.pool
                    .create_buffer(bw, bh, bw * 4, wl_shm::Format::Argb8888)
            else {
                continue;
            };

            for (i, pixel) in canvas.chunks_exact_mut(4).enumerate() {
                let (bx, by) = ((i as i32 % bw) as f64, (i as i32 / bw) as f64);
                // The middle of the pixel, relative to the window
                let x = x0 as f64 + (bx + 0.5) / scale as f64;
                let y = y0 as f64 + (by + 0.5) / scale as f64;

                // How much of the pixel is outside the window, which
                // covers the rest of it
                let d = rounded_rect_distance(rect, x, y, 0.);
                let outside = ((d + px / 2.) / px).clamp(0., 1.) as f32;

                // The shadow fades out with the distance to the window,
                // moved down a little
                let t = (rounded_rect_distance(rect, x, y, SHADOW_OFFSET).max(0.) / EXTENT as f64)
                    .min(1.) as f32;
                let shadow_alpha = shadow * (1. - t).powi(3) * outside;

                // The outline is the first surface unit around the window
                let within = ((1. - d + px / 2.) / px).clamp(0., 1.) as f32;
                let outline_alpha = outline * outside.min(within);

                // Premultiplied outline over the black shadow
                let alpha = outline_alpha + shadow_alpha * (1. - outline_alpha);
                let gray = ((OUTLINE_GRAY * outline_alpha) * 255.).round() as u8;
                // Argb8888 is little endian: b, g, r, a
                pixel.copy_from_slice(&[gray, gray, gray, (alpha * 255.).round() as u8]);
            }

            part.surface.set_buffer_scale(scale);
            part.subsurface.set_position(x0, y0);
            if let Ok(region) = Region::new(&self.compositor) {
                let (gx, gy, gw, gh) = self.grip(idx);
                if self.resizable {
                    region.add(gx, gy, gw, gh);
                }
                part.surface.set_input_region(Some(region.wl_region()));
            }
            if buffer.attach_to(&part.surface).is_err() {
                continue;
            }
            if part.surface.version() >= 4 {
                part.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
            } else {
                part.surface.damage(0, 0, i32::MAX, i32::MAX);
            }
            part.surface.commit();
        }
    }

    /// The point `x`,`y` on the part `surface_id`, relative to the window
    pub fn window_coords(&self, surface_id: &ObjectId, x: f64, y: f64) -> Option<(f64, f64)> {
        let idx = self
            .parts
            .iter()
            .position(|part| &part.surface.id() == surface_id)?;
        let (x0, y0, _, _) = self.geometry(idx);
        Some((x0 as f64 + x, y0 as f64 + y))
    }

    /// The pointer moved to `x`,`y` on the surface `surface_id`; returns
    /// the cursor to show, if the surface is part of the frame
    pub fn click_point_moved(
        &mut self,
        surface_id: &ObjectId,
        x: f64,
        y: f64,
    ) -> Option<CursorIcon> {
        let idx = self
            .parts
            .iter()
            .position(|part| &part.surface.id() == surface_id)?;
        let (x0, y0, _, _) = self.geometry(idx);
        // Relative to the window
        let (x, y) = (x0 as f64 + x, y0 as f64 + y);
        let (w, h) = (self.width as f64, self.height as f64);

        let (left, right, top, bottom) = (x < 0., x >= w, y < 0., y >= h);
        let (near_left, near_right) = (x < CORNER, x >= w - CORNER);
        let (near_top, near_bottom) = (y < CORNER, y >= h - CORNER);

        let (edge, cursor) = if (top && near_left) || (left && near_top) {
            (ResizeEdge::TopLeft, CursorIcon::NwResize)
        } else if (top && near_right) || (right && near_top) {
            (ResizeEdge::TopRight, CursorIcon::NeResize)
        } else if (bottom && near_left) || (left && near_bottom) {
            (ResizeEdge::BottomLeft, CursorIcon::SwResize)
        } else if (bottom && near_right) || (right && near_bottom) {
            (ResizeEdge::BottomRight, CursorIcon::SeResize)
        } else if top {
            (ResizeEdge::Top, CursorIcon::NResize)
        } else if bottom {
            (ResizeEdge::Bottom, CursorIcon::SResize)
        } else if left {
            (ResizeEdge::Left, CursorIcon::WResize)
        } else {
            (ResizeEdge::Right, CursorIcon::EResize)
        };
        self.edge = Some(edge);
        Some(cursor)
    }

    pub fn click_point_left(&mut self) {
        self.edge = None;
    }

    pub fn on_click(&mut self, click: FrameClick, pressed: bool) -> Option<FrameAction> {
        match (click, self.edge) {
            (FrameClick::Normal, Some(edge)) if pressed && self.resizable => {
                Some(FrameAction::Resize(edge))
            }
            _ => None,
        }
    }
}

/// The signed distance from `x`,`y` to a `(width, height, radius)` rounded
/// rectangle at the origin, moved down by `offset`: negative inside it
fn rounded_rect_distance(rect: (f64, f64, f64), x: f64, y: f64, offset: f64) -> f64 {
    let (width, height, r) = rect;
    let (hw, hh) = (width / 2., height / 2.);
    let qx = (x - hw).abs() - (hw - r);
    let qy = (y - offset - hh).abs() - (hh - r);
    let outside = (qx.max(0.).powi(2) + qy.max(0.).powi(2)).sqrt();
    outside + qx.max(qy).min(0.) - r
}
