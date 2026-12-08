//! Slime rendering. In kitty/Ghostty it is animated (mochi-style squash and stretch): each frame is
//! re-sent with the same id over the kitty graphics protocol, which replaces it in place.
//! Elsewhere: a still image drawn with colored blocks (viuer).

use base64::Engine;
use image::{DynamicImage, ImageFormat, RgbaImage, imageops};
use std::f32::consts::PI;
use std::io::{self, Cursor, Write};
use std::path::Path;
use std::{env, process, thread, time::Duration};

#[derive(Clone, Copy)]
pub enum Anim {
    /// jumps, then squashes on landing
    Bounce,
    /// wobbles like jelly
    Jelly,
    /// shakes with anger
    Shake,
}

/// Slime width in columns: big enough to be recognizable, small enough to leave room for the text.
pub const COLS: u32 = 18;
const FRAMES: u32 = 14;
const FRAME_TIME: Duration = Duration::from_millis(38);
/// Room around the slime so it can stretch, jump and move without being clipped.
const ROOM_W: f32 = 1.3;

/// Vertical room: only the jump needs much space above.
fn room_h(anim: Anim) -> f32 {
    if matches!(anim, Anim::Bounce) { 1.4 } else { 1.12 }
}

/// Terminals that speak the kitty graphics protocol.
pub fn supported() -> bool {
    env::var("TERM").is_ok_and(|t| t.contains("kitty"))
        || env::var_os("KITTY_WINDOW_ID").is_some()
        || env::var("TERM_PROGRAM").is_ok_and(|p| p.eq_ignore_ascii_case("ghostty"))
}

/// (x scale, y scale, x offset, y offset) as a fraction of the slime size, t in [0, 1].
/// At t = 1 the slime is always at rest.
pub(crate) fn pose(anim: Anim, t: f32) -> (f32, f32, f32, f32) {
    match anim {
        Anim::Bounce if t < 0.6 => {
            let s = (PI * t / 0.6).sin();
            (1.0 - 0.08 * s, 1.0 + 0.12 * s, 0.0, -0.28 * s)
        }
        Anim::Bounce => {
            let s = (PI * (t - 0.6) / 0.4).sin();
            (1.0 + 0.14 * s, 1.0 - 0.18 * s, 0.0, 0.0)
        }
        Anim::Jelly => {
            let s = (4.0 * PI * t).sin() * (1.0 - t);
            (1.0 - 0.07 * s, 1.0 + 0.10 * s, 0.0, 0.0)
        }
        Anim::Shake => {
            let s = (10.0 * PI * t).sin() * (1.0 - t);
            (1.0 + 0.04 * s.abs(), 1.0 - 0.06 * s.abs(), 0.08 * s, 0.0)
        }
    }
}

/// The slime at the bottom center of a transparent canvas, deformed by the pose.
fn frame(src: &RgbaImage, room_h: f32, (sx, sy, dx, dy): (f32, f32, f32, f32)) -> RgbaImage {
    let (w, h) = (src.width() as f32, src.height() as f32);
    let (cw, ch) = ((w * ROOM_W) as u32, (h * room_h) as u32);
    let (nw, nh) = ((w * sx).round() as u32, (h * sy).round() as u32);
    let scaled = imageops::resize(src, nw.max(1), nh.max(1), imageops::FilterType::Triangle);
    let mut canvas = RgbaImage::new(cw, ch);
    let x = (cw as f32 - nw as f32) / 2.0 + dx * w;
    let y = ch as f32 - nh as f32 + dy * h;
    imageops::overlay(&mut canvas, &scaled, x.round() as i64, y.round() as i64);
    canvas
}

/// Ready-to-play animation: kitty-encoded frames + height in rows.
pub struct Animation {
    frames: Vec<String>,
    pub rows: u32,
}

pub fn prepare(path: &Path, anim: Anim) -> io::Result<Animation> {
    let mut src = image::open(path).map_err(io::Error::other)?.into_rgba8();
    if src.width() > 240 {
        // no point animating at full resolution: the slime is only COLS columns wide
        let h = src.height() * 240 / src.width();
        src = imageops::resize(&src, 240, h.max(1), imageops::FilterType::Triangle);
    }
    let frames = (0..FRAMES)
        .map(|i| {
            let img = frame(&src, room_h(anim), pose(anim, i as f32 / (FRAMES - 1) as f32));
            let mut png = Vec::new();
            DynamicImage::ImageRgba8(img)
                .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
                .map_err(io::Error::other)?;
            Ok(base64::engine::general_purpose::STANDARD.encode(png))
        })
        .collect::<io::Result<_>>()?;
    let ratio = (src.height() as f32 * room_h(anim)) / (src.width() as f32 * ROOM_W);
    let rows = ((COLS as f32 * ratio * cell_ratio()).round() as u32).max(1);
    Ok(Animation { frames, rows })
}

/// Plays the animation at the cursor position, without moving the cursor (C=1).
pub fn play(a: &Animation) -> io::Result<()> {
    let id = process::id().max(1); // unique per invocation: previous slimes stay on screen
    let mut out = io::stdout().lock();
    for data in &a.frames {
        let chunks: Vec<&str> = data.as_bytes().chunks(4096).map(|c| std::str::from_utf8(c).unwrap()).collect();
        for (n, chunk) in chunks.iter().enumerate() {
            let more = u8::from(n + 1 < chunks.len());
            if n == 0 {
                // a=T: transmit and display; same id = replace the previous frame
                write!(out, "\x1b_Ga=T,f=100,i={id},c={COLS},r={},C=1,q=2,m={more};{chunk}\x1b\\", a.rows)?;
            } else {
                write!(out, "\x1b_Gm={more};{chunk}\x1b\\")?;
            }
        }
        out.flush()?;
        thread::sleep(FRAME_TIME);
    }
    Ok(())
}

/// Height in rows of viuer's still image (▀ blocks: 2 pixels per row).
pub fn block_rows(path: &Path) -> Option<u32> {
    let (w, h) = image::image_dimensions(path).ok()?;
    Some((COLS * h).div_ceil(w * 2).max(1))
}

/// Terminal cell width / height (≈ 0.5 if the terminal does not report its pixel size).
fn cell_ratio() -> f32 {
    match crossterm::terminal::window_size() {
        Ok(s) if s.width > 0 && s.height > 0 && s.columns > 0 && s.rows > 0 => {
            (s.width as f32 / s.columns as f32) / (s.height as f32 / s.rows as f32)
        }
        _ => 0.5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pose_fits_in_canvas_and_ends_at_rest() {
        for anim in [Anim::Bounce, Anim::Jelly, Anim::Shake] {
            for i in 0..=100 {
                let (sx, sy, dx, dy) = pose(anim, i as f32 / 100.0);
                assert!(sx + 2.0 * dx.abs() <= ROOM_W && sy - dy <= room_h(anim), "pose outside canvas");
            }
            let (sx, sy, dx, dy) = pose(anim, 1.0);
            assert!((sx - 1.0).abs() < 1e-3 && (sy - 1.0).abs() < 1e-3 && dx.abs() < 1e-3 && dy.abs() < 1e-3);
        }
    }
}
