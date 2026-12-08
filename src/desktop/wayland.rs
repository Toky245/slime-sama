//! Wayland backend: a transparent full-screen layer-shell surface (the "Top" layer: above windows,
//! below full-screen apps). Only the slime's area receives pointer input (input region).
//! Hyprland, KDE Plasma, Sway... GNOME has no layer-shell, so X11 is used there instead.

use super::{Button, Cursor, Pet, draw::Rect};
use smithay_client_toolkit::reexports::client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region},
    delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        pointer::{CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec, ThemedPointer},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
    },
    shm::{
        Shm, ShmHandler,
        slot::{Buffer, SlotPool},
    },
};
use std::time::Instant;

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

pub fn run() -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).map_err(|e| e.to_string())?;
    let layer_shell = LayerShell::bind(&globals, &qh).map_err(|_| "no layer-shell (GNOME?)".to_string())?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| e.to_string())?;

    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Top, Some("slime-sama"), None);
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    layer.set_size(0, 0); // 0 = all available space (above bars like waybar)
    // nothing is clickable until the slime is drawn
    let empty = Region::new(&compositor).map_err(|e| e.to_string())?;
    layer.wl_surface().set_input_region(Some(empty.wl_region()));
    layer.commit();

    let pool = SlotPool::new(4096, &shm).map_err(|e| e.to_string())?;
    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        compositor,
        shm,
        pool,
        layer,
        buffers: Vec::new(),
        drawn: [Rect::default(); 2],
        size: (0, 0),
        pointer: None,
        pet: Pet::new().with_senses(),
        last: Instant::now(),
        hitbox: Rect::default(),
        closed: false,
    };
    while !app.pet.quit && !app.closed {
        queue.blocking_dispatch(&mut app).map_err(|e| e.to_string())?;
    }
    Ok(())
}

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    compositor: CompositorState,
    shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    /// two full-screen buffers: we draw into whichever one the compositor has released
    buffers: Vec<Buffer>,
    /// what was last drawn in each buffer (to clear when it is reused)
    drawn: [Rect; 2],
    size: (u32, u32),
    pointer: Option<ThemedPointer>,
    pet: Pet,
    last: Instant,
    hitbox: Rect,
    closed: bool,
}

impl App {
    fn draw(&mut self, qh: &QueueHandle<Self>) {
        let now = Instant::now();
        self.pet.tick((now - self.last).as_secs_f32());
        self.last = now;

        let surface = self.layer.wl_surface().clone();
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        let Some(i) = (0..self.buffers.len()).find(|&i| self.buffers[i].canvas(&mut self.pool).is_some()) else {
            surface.frame(qh, FrameCallbackData(surface.clone())); // both buffers are busy: wait
            surface.commit();
            return;
        };
        let (region, scene) = self.pet.render(self.drawn[i]);
        let canvas = self.buffers[i].canvas(&mut self.pool).unwrap();
        let r = region.rect;
        for row in 0..r.h {
            let start = (((r.y + row) * w + r.x) * 4) as usize;
            let src = &region.px[(row * r.w) as usize..((row + 1) * r.w) as usize];
            for (dst, px) in canvas[start..start + r.w as usize * 4].as_chunks_mut::<4>().0.iter_mut().zip(src) {
                dst.copy_from_slice(&px.to_le_bytes());
            }
        }
        self.drawn[i] = scene;

        // clickable area = the slime; full screen while dragging so it is not "dropped"
        let hit = if self.pet.is_dragged() {
            Rect::new(0, 0, w, h)
        } else {
            self.pet.hitbox()
        };
        if hit != self.hitbox
            && let Ok(reg) = Region::new(&self.compositor)
        {
            reg.add(hit.x, hit.y, hit.w, hit.h);
            surface.set_input_region(Some(reg.wl_region()));
            self.hitbox = hit;
        }

        surface.damage_buffer(r.x, r.y, r.w, r.h);
        surface.frame(qh, FrameCallbackData(surface.clone()));
        self.buffers[i].attach_to(&surface).expect("attach");
        self.layer.commit();
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        self.draw(qh);
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.closed = true;
    }

    fn configure(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &LayerSurface, cfg: LayerSurfaceConfigure, _: u32) {
        let (w, h) = cfg.new_size;
        if w == 0 || h == 0 || (w, h) == self.size {
            return;
        }
        let first = self.size == (0, 0);
        self.size = (w, h);
        self.pet.resize(w, h);
        // new buffers at the right size (cleared to transparent)
        self.buffers = (0..2)
            .filter_map(|_| {
                self.pool
                    .create_buffer(w as i32, h as i32, w as i32 * 4, wl_shm::Format::Argb8888)
                    .ok()
                    .map(|(b, c)| {
                        c.fill(0);
                        b
                    })
            })
            .collect();
        self.drawn = [Rect::default(); 2];
        if first {
            self.last = Instant::now();
            self.draw(qh);
        }
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Pointer && self.pointer.is_none() {
            let cursor_surface = self.compositor.create_surface(qh);
            self.pointer = self
                .seat_state
                .get_pointer_with_theme::<_, ()>(qh, &seat, self.shm.wl_shm(), cursor_surface, ThemeSpec::default())
                .ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Pointer
            && let Some(p) = self.pointer.take()
        {
            p.pointer().release();
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, conn: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            if &e.surface != self.layer.wl_surface() {
                continue;
            }
            let (x, y) = (e.position.0 as f32, e.position.1 as f32); // full-screen surface = screen coordinates
            match e.kind {
                PointerEventKind::Enter { .. } => self.pet.pointer_enter(),
                PointerEventKind::Motion { .. } => self.pet.pointer_move(x, y),
                PointerEventKind::Press { button: BTN_LEFT, .. } => self.pet.pointer_down(Button::Left, x, y),
                PointerEventKind::Press { button: BTN_RIGHT, .. } => self.pet.pointer_down(Button::Right, x, y),
                PointerEventKind::Release { button: BTN_LEFT, .. } => self.pet.pointer_up(),
                _ => {}
            }
            // open hand on hover, closed hand while dragging
            if let Some(p) = &self.pointer {
                let icon = if self.pet.cursor() == Cursor::Grabbing {
                    CursorIcon::Grabbing
                } else {
                    CursorIcon::Grab
                };
                let _ = p.set_cursor(conn, icon);
            }
        }
    }
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_registry!(App);

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_dispatch2!(App);
