//! X11 backend: a transparent 32-bit full-screen override-redirect window (no decorations,
//! above other windows). The input shape (Shape extension) limits clicks to the slime's area.
//! Used on GNOME (through XWayland, since GNOME has no layer-shell) and in X11 sessions.

use super::{Button, Cursor, Pet, draw::Rect};
use std::error::Error;
use std::thread;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;

const FRAME: Duration = Duration::from_millis(16);

pub fn run() -> Result<(), String> {
    run_inner().map_err(|e| e.to_string())
}

fn run_inner() -> Result<(), Box<dyn Error>> {
    let (conn, screen_num) = RustConnection::connect(None)?;
    let screen = &conn.setup().roots[screen_num];
    let (w, h) = (screen.width_in_pixels, screen.height_in_pixels);
    let visual = screen
        .allowed_depths
        .iter()
        .filter(|d| d.depth == 32)
        .flat_map(|d| d.visuals.iter())
        .find(|v| v.class == VisualClass::TRUE_COLOR)
        .ok_or("no 32-bit visual: transparency unavailable")?
        .visual_id;

    let colormap = conn.generate_id()?;
    conn.create_colormap(ColormapAlloc::NONE, colormap, screen.root, visual)?;
    let win = conn.generate_id()?;
    let events =
        EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::ENTER_WINDOW | EventMask::EXPOSURE;
    let aux = CreateWindowAux::new()
        .background_pixel(0)
        .border_pixel(0)
        .colormap(colormap)
        .override_redirect(1)
        .event_mask(events);
    conn.create_window(32, win, screen.root, 0, 0, w, h, 0, WindowClass::INPUT_OUTPUT, visual, &aux)?;
    set_input(&conn, win, Rect::default())?; // nothing clickable before the first draw
    conn.map_window(win)?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, win, &CreateGCAux::new())?;
    // themed cursors: open hand on hover, closed while dragging (X11 cursor font as fallback)
    let db = x11rb::resource_manager::new_from_default(&conn)?;
    let cursors = x11rb::cursor::Handle::new(&conn, screen_num, &db)?.reply()?;
    let grab = cursors
        .load_cursor(&conn, "grab")
        .or_else(|_| cursors.load_cursor(&conn, "hand1"))?;
    let grabbing = cursors
        .load_cursor(&conn, "grabbing")
        .or_else(|_| cursors.load_cursor(&conn, "fleur"))?;
    let mut cursor = Cursor::Grab;
    conn.change_window_attributes(win, &ChangeWindowAttributesAux::new().cursor(grab))?;
    conn.flush()?;

    let mut pet = Pet::new().with_senses();
    pet.resize(w as u32, h as u32);
    let mut drawn = Rect::default();
    let mut hitbox = Rect::default();
    let mut last = Instant::now();
    let mut last_raise = Instant::now();

    while !pet.quit {
        let frame_start = Instant::now();
        while let Some(ev) = conn.poll_for_event()? {
            match ev {
                Event::ButtonPress(e) if e.detail == 1 => pet.pointer_down(Button::Left, e.event_x as f32, e.event_y as f32),
                Event::ButtonPress(e) if e.detail == 3 => pet.pointer_down(Button::Right, e.event_x as f32, e.event_y as f32),
                Event::ButtonRelease(e) if e.detail == 1 => pet.pointer_up(),
                Event::MotionNotify(e) => pet.pointer_move(e.event_x as f32, e.event_y as f32),
                Event::EnterNotify(_) => pet.pointer_enter(),
                Event::Expose(_) => drawn = Rect::new(0, 0, w as i32, h as i32), // redraw everything
                _ => {}
            }
        }
        let now = Instant::now();
        pet.tick((now - last).as_secs_f32());
        last = now;

        let (region, scene) = pet.render(drawn);
        drawn = scene;
        let r = region.rect;
        // in row strips: X11 requests have a maximum size
        let rows_per_chunk = (60_000 / r.w.max(1)).max(1);
        for y0 in (0..r.h).step_by(rows_per_chunk as usize) {
            let rows = rows_per_chunk.min(r.h - y0);
            let data: Vec<u8> = region.px[(y0 * r.w) as usize..((y0 + rows) * r.w) as usize]
                .iter()
                .flat_map(|p| p.to_le_bytes())
                .collect();
            conn.put_image(
                ImageFormat::Z_PIXMAP,
                win,
                gc,
                r.w as u16,
                rows as u16,
                r.x as i16,
                (r.y + y0) as i16,
                0,
                32,
                &data,
            )?;
        }

        let hit = if pet.is_dragged() {
            Rect::new(0, 0, w as i32, h as i32)
        } else {
            pet.hitbox()
        };
        if hit != hitbox {
            set_input(&conn, win, hit)?;
            hitbox = hit;
        }
        if pet.cursor() != cursor {
            cursor = pet.cursor();
            let c = if cursor == Cursor::Grabbing { grabbing } else { grab };
            conn.change_window_attributes(win, &ChangeWindowAttributesAux::new().cursor(c))?;
        }
        if last_raise.elapsed() > Duration::from_secs(1) {
            // an override-redirect window does not rise above new windows on its own
            conn.configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))?;
            last_raise = Instant::now();
        }
        conn.flush()?;
        thread::sleep(FRAME.saturating_sub(frame_start.elapsed()));
    }
    Ok(())
}

fn set_input(conn: &RustConnection, win: Window, r: Rect) -> Result<(), Box<dyn Error>> {
    let rects: Vec<Rectangle> = if r.is_empty() {
        vec![]
    } else {
        vec![Rectangle {
            x: r.x as i16,
            y: r.y as i16,
            width: r.w as u16,
            height: r.h as u16,
        }]
    };
    conn.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, win, 0, 0, &rects)?;
    Ok(())
}
