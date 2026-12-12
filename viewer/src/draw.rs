// SPDX-License-Identifier: MIT
//! The picture: the pages over a dark ground, the buttons, the scroll bar, the page's number.

use crate::pages::{Pages, Raster};
use crate::view::{Button, View, BUTTONS};

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The colours: a warm black, the paper before its page is drawn, the buttons' gold.
const GROUND: [u8; 4] = [22, 19, 16, 255];
pub(crate) const PAPER: [u8; 4] = [232, 230, 226, 255];
const GOLD: [f32; 3] = [216.0, 176.0, 96.0];
const GOLD_BRIGHT: [f32; 3] = [255.0, 224.0, 144.0];
const DARK: [f32; 3] = [16.0, 12.0, 8.0];
const DARK_HELD: [f32; 3] = [80.0, 64.0, 32.0];

impl Frame {
    pub fn new(width: u32, height: u32) -> Frame {
        Frame {
            width,
            height,
            rgba: GROUND.repeat((width * height) as usize),
        }
    }

    /// Mix `c` over a pixel, covering it by `a`.
    fn over(&mut self, x: i32, y: i32, c: [f32; 3], a: f32) {
        if a <= 0.0 || x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let at = 4 * (y as usize * self.width as usize + x as usize);
        for (p, c) in self.rgba[at..at + 3].iter_mut().zip(c) {
            *p = (f32::from(*p) * (1.0 - a) + c * a).round() as u8;
        }
    }
}

/// The page's picture (or empty paper) over the frame, its left top at (`x`, `y`), `w` × `h`.
fn page(f: &mut Frame, raster: Option<&Raster>, (x, y, w, h): (i32, i32, i32, i32)) {
    let (fw, fh) = (f.width as i32, f.height as i32);
    let (x0, x1) = (x.clamp(0, fw), (x + w).clamp(0, fw));
    let (y0, y1) = (y.clamp(0, fh), (y + h).clamp(0, fh));
    if x0 >= x1 || y0 >= y1 || w <= 0 || h <= 0 {
        return;
    }
    let cells = (x1 - x0) as usize;
    let same = raster.is_some_and(|r| (r.width as i32, r.height as i32) == (w, h));
    for (row, out) in f
        .rgba
        .chunks_exact_mut(4 * fw as usize)
        .enumerate()
        .take(y1 as usize)
        .skip(y0 as usize)
    {
        let out = &mut out[4 * x0 as usize..4 * x1 as usize];
        let down = row as i32 - y;
        let Some(r) = raster else {
            for p in out.as_chunks_mut::<4>().0 {
                *p = PAPER;
            }
            continue;
        };
        let wide = r.width as usize;
        if same {
            let at = 4 * (down as usize * wide + (x0 - x) as usize);
            out.copy_from_slice(&r.rgba[at..at + 4 * cells]);
            continue;
        }
        // Another size than it was made in (the zoom is on its way): between the four nearest, in
        // 256ths.
        let place = |i: i32, n: i32, of: u32| {
            let p = ((f64::from(i) + 0.5) * f64::from(of) / f64::from(n) - 0.5).max(0.0);
            let a = (p as usize).min(of as usize - 1);
            (
                a,
                (a + 1).min(of as usize - 1),
                ((p - a as f64) * 256.0) as u32,
            )
        };
        let (ya, yb, yt) = place(down, h, r.height);
        let line = |y: usize| &r.rgba[4 * y * wide..4 * (y + 1) * wide];
        let (top, bottom) = (line(ya), line(yb));
        let step = u64::from(r.width) * 65536 / w as u64;
        let mut at = ((x0 - x) as u64 * step + step / 2).saturating_sub(32768);
        for p in out.as_chunks_mut::<4>().0 {
            let a = ((at >> 16) as usize).min(wide - 1);
            let b = (a + 1).min(wide - 1);
            let t = (at >> 8 & 255) as u32;
            for i in 0..3 {
                let mix =
                    |l: &[u8]| u32::from(l[4 * a + i]) * (256 - t) + u32::from(l[4 * b + i]) * t;
                p[i] = ((mix(top) * (256 - yt) + mix(bottom) * yt) >> 16) as u8;
            }
            p[3] = 255;
            at += step;
        }
    }
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (dx, dy) = (x.abs() - w + r, y.abs() - h + r);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

/// A rectangle (left, top, width, height) with round corners, covering by `a`; with `rim` only a
/// line of that width along its edge.
fn fill(
    f: &mut Frame,
    (x, y, w, h): (f32, f32, f32, f32),
    (r, rim): (f32, Option<f32>),
    c: [f32; 3],
    a: f32,
) {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    for py in y.floor() as i32..=(y + h).ceil() as i32 {
        for px in x.floor() as i32..=(x + w).ceil() as i32 {
            let (u, v) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
            let d = rounded(u, v, w / 2.0, h / 2.0, r);
            let d = rim.map_or(d, |rim| (d + rim / 2.0).abs() - rim / 2.0);
            f.over(px, py, c, (0.5 - d).clamp(0.0, 1.0) * a);
        }
    }
}

/// A stroke's distance (its middle line from `a` to `b`).
fn stroke(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - a.0 - t * dx).hypot(y - a.1 - t * dy)
}

/// A button as the game's on-screen buttons look: dark, with a gold rim and sign.
fn button(f: &mut Frame, b: Button, (x, y, side): (f32, f32, f32), held: bool) {
    let half = side / 2.0;
    let (cx, cy) = (x + half, y + half);
    let cover = |d: f32| (0.5 - d * half).clamp(0.0, 1.0);
    let (fill, line) = if held {
        (DARK_HELD, GOLD_BRIGHT)
    } else {
        (DARK, GOLD)
    };
    for py in y.floor() as i32..=(y + side).ceil() as i32 {
        for px in x.floor() as i32..=(x + side).ceil() as i32 {
            let (u, v) = ((px as f32 + 0.5 - cx) / half, (py as f32 + 0.5 - cy) / half);
            let edge = rounded(u, v, 0.95, 0.95, 0.25);
            let across = stroke(u, v, (-0.45, 0.0), (0.45, 0.0));
            let sign = match b {
                Button::ZoomOut => across,
                Button::ZoomIn => across.min(stroke(u, v, (0.0, -0.45), (0.0, 0.45))),
                Button::Close => stroke(u, v, (-0.36, -0.36), (0.36, 0.36)).min(stroke(
                    u,
                    v,
                    (-0.36, 0.36),
                    (0.36, -0.36),
                )),
            };
            f.over(px, py, fill, cover(edge) * 0.78);
            f.over(px, py, line, cover(edge.abs() - 0.05));
            f.over(px, py, line, cover(sign - 0.08));
        }
    }
}

/// The scroll bar, as the buttons it lies between: a dark rail with a gold rim, a gold thumb.
fn bar(f: &mut Frame, v: &View) {
    let Some(b) = v.bar() else {
        return;
    };
    let (body, line) = if v.bar_held() {
        (DARK_HELD, GOLD_BRIGHT)
    } else {
        (DARK, GOLD)
    };
    let rail = (b.x, b.top, b.width, b.length);
    let rim = (b.width * 0.15).max(1.0);
    fill(f, rail, (b.width / 2.0, None), body, 0.78);
    fill(f, rail, (b.width / 2.0, Some(rim)), line, 1.0);
    let w = b.width - 4.0 * rim;
    let thumb = (
        b.x + 2.0 * rim,
        b.thumb + 2.0 * rim,
        w,
        b.thumb_length - 4.0 * rim,
    );
    fill(f, thumb, (w / 2.0, None), line, 1.0);
}

/// The page's number and how many there are, at the bottom right.
fn number(f: &mut Frame, v: &View, font: &[u8]) {
    use ab_glyph::{Font, ScaleFont};
    let Ok(font) = ab_glyph::FontRef::try_from_slice(font) else {
        return;
    };
    let text = format!("{} / {}", v.number() + 1, v.pages());
    let high = v.label();
    let font = font.as_scaled(high * 0.8);
    let width: f32 = text.chars().map(|c| font.h_advance(font.glyph_id(c))).sum();
    let pad = high * 0.4;
    // As far from the corner as the buttons above it.
    let edge = f.width.min(f.height) as f32 * 0.025;
    let (w, h) = (width + 2.0 * pad, high);
    let (x, y) = (f.width as f32 - edge - w, f.height as f32 - edge - h);
    fill(f, (x, y, w, h), (h * 0.25, None), DARK, 0.78);
    let base = y + (h + font.ascent() + font.descent()) / 2.0;
    let mut at = x + pad;
    for c in text.chars() {
        let id = font.glyph_id(c);
        let glyph = id.with_scale_and_position(high * 0.8, ab_glyph::point(at, base));
        if let Some(o) = font.outline_glyph(glyph) {
            let b = o.px_bounds();
            o.draw(|gx, gy, a| {
                f.over(
                    b.min.x as i32 + gx as i32,
                    b.min.y as i32 + gy as i32,
                    GOLD_BRIGHT,
                    a,
                );
            });
        }
        at += font.h_advance(id);
    }
}

/// What the view shows, as a picture of the screen's size.
pub fn frame(v: &View, pages: &Pages, (width, height): (u32, u32), font: &[u8]) -> Frame {
    let mut f = Frame::new(width, height);
    for i in v.visible() {
        let p = v.on_screen(i);
        let at = (
            p.x.round() as i32,
            p.y.round() as i32,
            p.w.round() as i32,
            p.h.round() as i32,
        );
        page(&mut f, pages.get(i), at);
    }
    for b in BUTTONS {
        button(&mut f, b, v.button(b), v.held(b));
    }
    bar(&mut f, v);
    number(&mut f, v, font);
    f
}

/// The mouse's pointer over the document: an arrow, pixels of the picture `size` high.
pub fn pointer(size: u32) -> rc_platform::cursor::Image {
    let n = size.max(16);
    // The arrow's outline, in its height.
    const ARROW: [(f32, f32); 7] = [
        (0.03, 0.02),
        (0.03, 0.80),
        (0.21, 0.63),
        (0.33, 0.93),
        (0.45, 0.88),
        (0.33, 0.59),
        (0.57, 0.59),
    ];
    let mut rgba = vec![0u8; (4 * n * n) as usize];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
            let mut inside = false;
            let mut near = f32::MAX;
            for i in 0..ARROW.len() {
                let (a, b) = (ARROW[i], ARROW[(i + 1) % ARROW.len()]);
                near = near.min(stroke(u, v, a, b));
                if (a.1 > v) != (b.1 > v) && u < (b.0 - a.0) * (v - a.1) / (b.1 - a.1) + a.0 {
                    inside = !inside;
                }
            }
            let d = if inside { -near } else { near } * n as f32;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            let rim = (d + 0.06 * n as f32).clamp(0.0, 1.0);
            let at = (4 * (y * n + x)) as usize;
            for (i, (body, line)) in GOLD_BRIGHT.into_iter().zip(DARK).enumerate() {
                rgba[at + i] = (body * (1.0 - rim) + line * rim) as u8;
            }
            rgba[at + 3] = (cover * 255.0) as u8;
        }
    }
    rc_platform::cursor::Image {
        width: n,
        height: n,
        hotspot: (0, 0),
        rgba,
        scale: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checks(width: u32, height: u32) -> Raster {
        let rgba = (0..width * height)
            .flat_map(|i| {
                let v = if (i % width / 8 + i / width / 8).is_multiple_of(2) {
                    250
                } else {
                    10
                };
                [v, v / 2, 5, 255]
            })
            .collect();
        Raster {
            width,
            height,
            rgba,
        }
    }

    #[test]
    fn a_page_is_copied_in_its_size_and_scaled_in_another() {
        let r = checks(64, 48);
        for (x, y) in [(10, 5), (-20, -30), (80, 70)] {
            let mut f = Frame::new(100, 80);
            page(&mut f, Some(&r), (x, y, 64, 48));
            for py in 0..80i32 {
                for px in 0..100i32 {
                    let at = 4 * (py * 100 + px) as usize;
                    let (u, v) = (px - x, py - y);
                    let want = if (0..64).contains(&u) && (0..48).contains(&v) {
                        let s = 4 * (v * 64 + u) as usize;
                        &r.rgba[s..s + 4]
                    } else {
                        &GROUND[..]
                    };
                    assert_eq!(&f.rgba[at..at + 4], want, "{px},{py}");
                }
            }
        }
        // Twice as large: the fields' middles keep their colours, nothing beyond is touched.
        let mut f = Frame::new(200, 120);
        page(&mut f, Some(&r), (30, 10, 128, 96));
        let at = |x: usize, y: usize| f.rgba[4 * (y * 200 + x)];
        assert_eq!((at(38, 18), at(54, 18), at(38, 34)), (250, 10, 10));
        assert_eq!((at(29, 18), at(158, 18)), (GROUND[0], GROUND[0]));
    }

    #[test]
    fn the_pointer_points_with_its_corner() {
        let p = pointer(32);
        let alpha = |x: u32, y: u32| p.rgba[(4 * (y * p.width + x) + 3) as usize];
        assert!(alpha(2, 4) > 200 && alpha(30, 2) == 0 && alpha(30, 30) == 0);
    }
}
