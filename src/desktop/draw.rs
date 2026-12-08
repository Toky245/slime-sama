//! Tiny software renderer: a region of premultiplied ARGB pixels (the native format of wl_shm
//! ARGB8888 and 32-bit X11 windows), plus images, rounded bubbles and text.

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use image::RgbaImage;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect {
            x,
            y,
            w: w.max(0),
            h: h.max(0),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }
    pub fn union(self, o: Rect) -> Rect {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return self;
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect::new(x, y, (self.x + self.w).max(o.x + o.w) - x, (self.y + self.h).max(o.y + o.h) - y)
    }
    pub fn clip(self, w: i32, h: i32) -> Rect {
        let (x0, y0) = (self.x.max(0), self.y.max(0));
        let (x1, y1) = ((self.x + self.w).min(w), (self.y + self.h).min(h));
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
}

/// Pixels of a screen area, in screen coordinates.
pub struct Region {
    pub rect: Rect,
    pub px: Vec<u32>,
}

/// Straight (non-premultiplied) color → premultiplied ARGB.
fn premul([r, g, b, a]: [u8; 4], cov: f32) -> u32 {
    let a = a as f32 / 255.0 * cov.clamp(0.0, 1.0);
    let c = |v: u8| (v as f32 * a).round() as u32;
    ((a * 255.0).round() as u32) << 24 | c(r) << 16 | c(g) << 8 | c(b)
}

impl Region {
    pub fn new(rect: Rect) -> Region {
        Region {
            rect,
            px: vec![0; (rect.w * rect.h) as usize],
        }
    }

    /// Composites premultiplied `src` over the screen pixel (x, y).
    fn over(&mut self, x: i32, y: i32, src: u32) {
        let (lx, ly) = (x - self.rect.x, y - self.rect.y);
        if lx < 0 || ly < 0 || lx >= self.rect.w || ly >= self.rect.h || src >> 24 == 0 {
            return;
        }
        let d = &mut self.px[(ly * self.rect.w + lx) as usize];
        let inv = 255 - (src >> 24);
        let ch = |s: u32, d: u32, sh: u32| {
            let v = ((s >> sh) & 0xff) + (((d >> sh) & 0xff) * inv + 127) / 255;
            v.min(255) << sh
        };
        *d = ch(src, *d, 24) | ch(src, *d, 16) | ch(src, *d, 8) | ch(src, *d, 0);
    }

    pub fn image(&mut self, img: &RgbaImage, ox: i32, oy: i32) {
        for (x, y, p) in img.enumerate_pixels() {
            self.over(ox + x as i32, oy + y as i32, premul(p.0, 1.0));
        }
    }

    /// Anti-aliased rounded rectangle with a border.
    pub fn bubble(&mut self, r: Rect, radius: f32, fill: [u8; 4], border: [u8; 4], border_w: f32) {
        let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
        let (hw, hh) = (r.w as f32 / 2.0, r.h as f32 / 2.0);
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                // signed distance to the rounded rectangle (negative = inside)
                let qx = (x as f32 + 0.5 - cx).abs() - (hw - radius);
                let qy = (y as f32 + 0.5 - cy).abs() - (hh - radius);
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
                let d = outside + qx.max(qy).min(0.0) - radius;
                let shape = (0.5 - d).clamp(0.0, 1.0);
                if shape <= 0.0 {
                    continue;
                }
                let inner = (0.5 - (d + border_w)).clamp(0.0, 1.0);
                self.over(x, y, premul(border, shape - inner));
                self.over(x, y, premul(fill, inner));
            }
        }
    }

    /// Small downward-pointing bubble tail (filled triangle).
    pub fn tail(&mut self, tip_x: i32, top_y: i32, size: i32, fill: [u8; 4], border: [u8; 4]) {
        for dy in 0..size {
            let half = size - dy;
            for dx in -half..=half {
                let edge = dx.abs() >= half - 1;
                self.over(tip_x + dx, top_y + dy, premul(if edge { border } else { fill }, 1.0));
            }
        }
    }

    pub fn text(&mut self, font: &FontVec, size: f32, x: f32, baseline: f32, s: &str, color: [u8; 4]) {
        let scaled = font.as_scaled(PxScale::from(size));
        let mut caret = x;
        let mut prev = None;
        for c in s.chars() {
            let id = scaled.glyph_id(c);
            if let Some(p) = prev {
                caret += scaled.kern(p, id);
            }
            prev = Some(id);
            let glyph = id.with_scale_and_position(size, point(caret, baseline));
            caret += scaled.h_advance(id);
            if let Some(outlined) = font.outline_glyph(glyph) {
                let b = outlined.px_bounds();
                outlined.draw(|gx, gy, cov| {
                    self.over(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, premul(color, cov));
                });
            }
        }
    }
}

pub fn text_width(font: &FontVec, size: f32, s: &str) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size));
    s.chars().map(|c| scaled.h_advance(scaled.glyph_id(c))).sum()
}

/// A system font with Japanese glyphs (via fontconfig); without one, bubbles show no text.
pub fn japanese_font() -> Option<FontVec> {
    let out = std::process::Command::new("fc-match")
        .args(["-f", "%{file}", "sans:lang=ja"])
        .output()
        .ok()?;
    let path = String::from_utf8(out.stdout).ok()?;
    let data = std::fs::read(path.trim()).ok()?;
    FontVec::try_from_vec_and_index(data, 0).ok() // .ttc: take the first face (JP for Noto CJK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_union_and_clip() {
        let a = Rect::new(10, 10, 20, 20);
        let b = Rect::new(25, 5, 10, 10);
        assert_eq!(a.union(b), Rect::new(10, 5, 25, 25));
        assert_eq!(Rect::default().union(a), a);
        assert_eq!(Rect::new(-5, -5, 20, 20).clip(10, 10), Rect::new(0, 0, 10, 10));
    }

    #[test]
    fn blending_is_premultiplied_over() {
        let mut r = Region::new(Rect::new(0, 0, 1, 1));
        r.over(0, 0, premul([255, 0, 0, 255], 1.0));
        r.over(0, 0, premul([0, 0, 255, 255], 0.5)); // half-transparent blue over opaque red
        let p = r.px[0];
        assert_eq!(p >> 24, 255);
        assert!(((p >> 16) & 0xff).abs_diff(127) <= 1 && (p & 0xff).abs_diff(128) <= 1);
    }
}
