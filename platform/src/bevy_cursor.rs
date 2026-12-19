// SPDX-License-Identifier: MIT
//! The game's pointer as the window's cursor. The pointer takes a slightly different shape in
//! nearly every frame, and finding the cursor image for a shape (smoothing it, comparing it with
//! the images made so far) takes a while: a thread of its own does it. The window's thread, which
//! draws the game's frames, only hands a new shape on and sets what was found, so the pointer
//! never delays a frame.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Mutex;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::{CursorIcon, CursorOptions, CustomCursor, CustomCursorImage};

use crate::bevy_screen::Screen;

/// The window's side: the cursor images and the thread that finds them.
#[derive(Resource, Default)]
pub(crate) struct HardwareCursor {
    /// What the thread was asked for last: the pointer's generation and the scale of the game's
    /// pixels.
    asked: Option<(u64, u32)>,
    /// The image the window's cursor is made of (in `images`).
    at: Option<usize>,
    /// The cursor images made so far and their hotspots: Bevy keeps a system cursor for each
    /// image to the end, so there are about `CURSOR_IMAGES` of them at most.
    images: Vec<(Handle<Image>, (u16, u16))>,
    finder: Option<Finder>,
}

/// The thread's ends: the scale to find the latest pointer's image at, and what was found.
struct Finder {
    ask: Sender<f32>,
    found: Mutex<Receiver<Found>>,
}

/// The image to show, by its number; a new one comes with its pixels and hotspot.
struct Found {
    at: usize,
    new: Option<(Image, (u16, u16))>,
}

/// The largest cursor the systems take well.
const CURSOR_MAX: u32 = 256;
/// Cursor images made at most; then the most similar one stands in (the pointer turns with the
/// mouse, sways, and is seen from a slightly different side at each place: in a long game it
/// takes thousands of slightly different forms).
const CURSOR_IMAGES: usize = 1024;
/// A pointer that differs from an image made by at most this (`cursor_difference`) shows that
/// image: the turn's smallest steps (about 0.05 to 0.1 apart) and the sway's (0.01) do not each
/// make an image of their own.
const CURSOR_SAME: f32 = 0.05;
/// A pointer that differs from every image made by more than this (one facing another way:
/// 0.2 to 0.3) gets its own even past `CURSOR_IMAGES`, so that no direction is shown by a
/// pointer that points elsewhere.
const CURSOR_FAR: f32 = 0.12;
/// Pointers remembered with the image they show; then forgotten (they are found again).
const CURSOR_INDEX: usize = 8192;

pub(crate) fn hardware_cursor(
    mut commands: Commands,
    mut windows: Query<(Entity, &Window, &mut CursorOptions)>,
    mut images: ResMut<Assets<Image>>,
    screen: Res<Screen>,
    mut hw: ResMut<HardwareCursor>,
) {
    let Ok((entity, win, mut options)) = windows.single_mut() else {
        return;
    };
    let hw = &mut *hw;
    let shown = crate::cursor::shown();
    if let Some(generation) = shown {
        // As big as the game's pointer in the scaled frame (window pixels).
        let (gw, gh) = (screen.game.0 as f32, screen.game.1 as f32);
        let fit = (win.width() / gw).min(win.height() / gh) * win.scale_factor();
        let ask = (generation, fit.to_bits());
        if hw.asked != Some(ask) {
            hw.asked = Some(ask);
            let _ = hw.finder.get_or_insert_with(finder).ask.send(fit);
        }
    }
    // What was found since: the images in the order of their numbers, the last one shown.
    let mut at = hw.at;
    if let Some(f) = &mut hw.finder {
        for found in f.found.get_mut().expect("cursor finder").try_iter() {
            if let Some((image, hotspot)) = found.new {
                hw.images.push((images.add(image), hotspot));
            }
            at = Some(found.at);
        }
    }
    // The system is told only of another image (the pointer sways in steps too small to show).
    if hw.at != at {
        hw.at = at;
        if let Some((handle, hotspot)) = at.and_then(|at| hw.images.get(at)).cloned() {
            commands
                .entity(entity)
                .insert(CursorIcon::Custom(CustomCursor::Image(CustomCursorImage {
                    handle,
                    texture_atlas: None,
                    flip_x: false,
                    flip_y: false,
                    rect: None,
                    hotspot,
                })));
        }
    }
    let visible = shown.is_some() && hw.at.is_some();
    if options.visible != visible {
        options.visible = visible;
    }
}

/// Start the thread that finds the pointers' images. It always takes the latest pointer: shapes
/// that came while it was busy are left out.
fn finder() -> Finder {
    let (ask, asked) = std::sync::mpsc::channel::<f32>();
    let (tell, found) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("cursor".into())
        .spawn(move || {
            let mut made = Made::default();
            while let Ok(fit) = asked.recv() {
                let fit = asked.try_iter().last().unwrap_or(fit);
                let Some(p) = crate::cursor::image() else {
                    continue;
                };
                if tell.send(made.find(&p, fit)).is_err() {
                    return;
                }
            }
        })
        .expect("the cursor's thread");
    Finder {
        ask,
        found: Mutex::new(found),
    }
}

/// The thread's side: how the images made so far look.
#[derive(Default)]
struct Made {
    looks: Vec<CursorEntry>,
    /// The image each pointer shows, by a hash of its content and the scale.
    index: HashMap<(u64, u32), usize>,
}

/// A cursor image made: the game's pointer and the scale it was made at.
struct CursorEntry {
    look: CursorLook,
    scale: u32,
}

impl Made {
    /// The image for pointer `p` in a window that shows the game's pixels `fit` times as large.
    fn find(&mut self, p: &crate::cursor::Image, fit: f32) -> Found {
        // An enlarged image's pixels are a part of the game's.
        let own = p.scale.max(1) as f32;
        let largest = (CURSOR_MAX as f32 / p.width.max(p.height).max(1) as f32).max(1.0);
        let scale = (fit / own).clamp(1.0 / own, largest);
        let hash = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            p.hash(&mut h);
            (h.finish(), scale.to_bits())
        };
        if let Some(&at) = self.index.get(&hash) {
            return Found { at, new: None };
        }
        // An image made at this scale that looks the same, else a new one; when there are as many
        // as can be, the most similar one unless it looks quite different.
        let look = CursorLook::new(p);
        let limit = if self.looks.len() >= CURSOR_IMAGES {
            CURSOR_FAR
        } else {
            CURSOR_SAME
        };
        let near = nearest_cursor(&self.looks, &look, scale.to_bits(), limit);
        let new = near.is_none().then(|| {
            let scaled = scale_cursor(p, scale);
            let hotspot = (scaled.hotspot.0 as u16, scaled.hotspot.1 as u16);
            (cursor_image(scaled), hotspot)
        });
        let at = near.unwrap_or(self.looks.len());
        if new.is_some() {
            self.looks.push(CursorEntry {
                look,
                scale: scale.to_bits(),
            });
            if std::env::var("RC_TRACE").is_ok_and(|v| v.contains("cursor")) {
                eprintln!("[cursor] {} cursor images", self.looks.len());
            }
        }
        if self.index.len() >= CURSOR_INDEX {
            self.index.clear();
        }
        self.index.insert(hash, at);
        Found { at, new }
    }
}

/// A pointer, scaled for the window, as Bevy's image.
fn cursor_image(scaled: crate::cursor::Image) -> Image {
    Image::new(
        Extent3d {
            width: scaled.width,
            height: scaled.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        scaled.rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD,
    )
}

/// A pointer as it is compared with others: its pixels' channels, the colour as far as it is
/// seen (times the alpha), and their sums over squares of `CURSOR_CELL` pixels, counted from the
/// hotspot.
struct CursorLook {
    width: i32,
    height: i32,
    hotspot: (i32, i32),
    seen: Vec<u8>,
    /// In the order of their places (a square without anything seen is left out).
    cells: Vec<((i32, i32), [u32; 4])>,
}

const CURSOR_CELL: i32 = 16;

impl CursorLook {
    fn new(c: &crate::cursor::Image) -> Self {
        let (width, height) = (c.width as i32, c.height as i32);
        let hotspot = (c.hotspot.0 as i32, c.hotspot.1 as i32);
        let mut seen = Vec::with_capacity(c.rgba.len());
        let mut cells = std::collections::BTreeMap::<(i32, i32), [u32; 4]>::new();
        for (i, p) in c.rgba.as_chunks::<4>().0.iter().enumerate() {
            let a = u32::from(p[3]);
            let v = [0, 1, 2, 3].map(|k| if k < 3 { u32::from(p[k]) * a / 255 } else { a });
            seen.extend(v.map(|v| v as u8));
            if a == 0 {
                continue;
            }
            let (x, y) = (i as i32 % width - hotspot.0, i as i32 / width - hotspot.1);
            let at = (x.div_euclid(CURSOR_CELL), y.div_euclid(CURSOR_CELL));
            let sum = cells.entry(at).or_default();
            for k in 0..4 {
                sum[k] += v[k];
            }
        }
        Self {
            width,
            height,
            hotspot,
            seen,
            cells: cells.into_iter().collect(),
        }
    }

    /// Row `y` from the hotspot, channels (empty outside the picture).
    fn row(&self, y: i32) -> &[u8] {
        let y = y + self.hotspot.1;
        if y < 0 || y >= self.height {
            return &[];
        }
        let w = 4 * self.width as usize;
        &self.seen[y as usize * w..][..w]
    }
}

/// How different two pointers look, aligned at their hotspots: the mean difference of their
/// pixels' channels over both their areas, 0 (the same) to 1; None if it is more than `limit`.
/// Some hundred images are compared with each new pointer between two frames of the window, so
/// most are to be ruled out early: by the squares' sums (they differ by no more than their pixels
/// do), then as soon as the rows so far differ by too much.
fn cursor_difference(a: &CursorLook, b: &CursorLook, limit: f32) -> Option<f32> {
    let x0 = -(a.hotspot.0.max(b.hotspot.0));
    let y0 = -(a.hotspot.1.max(b.hotspot.1));
    let x1 = (a.width - a.hotspot.0).max(b.width - b.hotspot.0);
    let y1 = (a.height - a.hotspot.1).max(b.height - b.hotspot.1);
    let all = ((x1 - x0) * (y1 - y0)).max(1) as f32 * 4.0 * 255.0;
    let within = |d: u64| d as f32 / all <= limit;
    let (mut p, mut q) = (a.cells.iter().peekable(), b.cells.iter().peekable());
    let mut least = 0u64;
    while let Some(at) = p.peek().into_iter().chain(q.peek()).map(|c| c.0).min() {
        let [p, q] = [&mut p, &mut q].map(|c| c.next_if(|c| c.0 == at).map_or([0; 4], |c| c.1));
        least += (0..4).map(|k| u64::from(p[k].abs_diff(q[k]))).sum::<u64>();
    }
    if !within(least) {
        return None;
    }
    let sum = |v: &[u8]| v.iter().map(|&v| u64::from(v)).sum::<u64>();
    let mut d = 0u64;
    for y in y0..y1 {
        let (p, q) = (a.row(y), b.row(y));
        // Where the rows overlap; beside that only one of them has pixels.
        let skip = 4 * (a.hotspot.0 - b.hotspot.0);
        let (p0, p) = p.split_at(p.len().min(skip.max(0) as usize));
        let (q0, q) = q.split_at(q.len().min((-skip).max(0) as usize));
        let n = p.len().min(q.len());
        let both: u64 = p[..n]
            .iter()
            .zip(&q[..n])
            .map(|(&p, &q)| u64::from(p.abs_diff(q)))
            .sum();
        d += both + sum(p0) + sum(q0) + sum(&p[n..]) + sum(&q[n..]);
        if !within(d) {
            return None;
        }
    }
    Some(d as f32 / all)
}

/// The image of `images` made at scale `scale` most like `c`, if one differs by `limit` at most.
fn nearest_cursor(images: &[CursorEntry], c: &CursorLook, scale: u32, limit: f32) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, e) in images.iter().enumerate().filter(|(_, e)| e.scale == scale) {
        let limit = best.map_or(limit, |b| b.1);
        // As different as the best so far: the earlier one stays.
        let d = cursor_difference(c, &e.look, limit);
        best = match (best, d) {
            (Some(b), Some(d)) if d >= b.1 => Some(b),
            (_, Some(d)) => Some((i, d)),
            (b, None) => b,
        };
    }
    best.map(|b| b.0)
}

/// `c` enlarged by `scale` with nearest neighbours; made smaller (an enlarged, smoothed image
/// on a small window) by averaging the pixels each covers.
fn scale_cursor(c: &crate::cursor::Image, scale: f32) -> crate::cursor::Image {
    let w = ((c.width as f32 * scale).round() as u32).max(1);
    let h = ((c.height as f32 * scale).round() as u32).max(1);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let sy = ((y as f32 / scale) as u32).min(c.height - 1);
        let ey = (((y + 1) as f32 / scale).ceil() as u32).clamp(sy + 1, c.height);
        for x in 0..w {
            let sx = ((x as f32 / scale) as u32).min(c.width - 1);
            if scale >= 1.0 {
                let i = 4 * (sy * c.width + sx) as usize;
                rgba.extend_from_slice(&c.rgba[i..i + 4]);
                continue;
            }
            // Premultiplied, so transparent pixels add no colour.
            let ex = (((x + 1) as f32 / scale).ceil() as u32).clamp(sx + 1, c.width);
            let mut sum = [0u32; 4];
            for yy in sy..ey {
                for xx in sx..ex {
                    let i = 4 * (yy * c.width + xx) as usize;
                    let a = u32::from(c.rgba[i + 3]);
                    for k in 0..3 {
                        sum[k] += u32::from(c.rgba[i + k]) * a;
                    }
                    sum[3] += a;
                }
            }
            let n = (ey - sy) * (ex - sx);
            let a = sum[3];
            let ch = |k: usize| sum[k].checked_div(a).map_or(0, |v| v.min(255) as u8);
            rgba.extend_from_slice(&[ch(0), ch(1), ch(2), (a / n.max(1)) as u8]);
        }
    }
    let hot = |v: u32, n: u32| ((v as f32 * scale) as u32).min(n - 1);
    crate::cursor::Image {
        width: w,
        height: h,
        hotspot: (hot(c.hotspot.0, w), hot(c.hotspot.1, h)),
        rgba,
        scale: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stone of `side` pixels turned by `turn`, pointing with its hotspot.
    fn pointer(side: u32, turn: f32) -> crate::cursor::Image {
        let mut rgba = Vec::new();
        let hot = (side / 2 + (turn.cos() * 4.0) as u32, side / 3);
        for y in 0..side {
            for x in 0..side {
                let (dx, dy) = (x as f32 - hot.0 as f32, y as f32 - hot.1 as f32);
                let along = dx * turn.cos() + dy * turn.sin();
                let across = dy * turn.cos() - dx * turn.sin();
                let on = along > 0.0 && across.abs() < along / 2.0;
                let v = (along.abs() * 5.0) as u8;
                rgba.extend([v, v / 2, 255 - v, if on { 255 - (x % 60) as u8 } else { 0 }]);
            }
        }
        crate::cursor::Image {
            width: side,
            height: side,
            hotspot: hot,
            rgba,
            scale: 1,
        }
    }

    /// The difference pixel by pixel, as it is meant.
    fn plain(a: &crate::cursor::Image, b: &crate::cursor::Image) -> f32 {
        let px = |i: &crate::cursor::Image, x: i32, y: i32| -> [u32; 4] {
            let (x, y) = (x + i.hotspot.0 as i32, y + i.hotspot.1 as i32);
            if x < 0 || y < 0 || x >= i.width as i32 || y >= i.height as i32 {
                return [0; 4];
            }
            let k = 4 * (y as u32 * i.width + x as u32) as usize;
            let a = u32::from(i.rgba[k + 3]);
            let c = |n: usize| u32::from(i.rgba[k + n]) * a / 255;
            [c(0), c(1), c(2), a]
        };
        let x0 = -(a.hotspot.0.max(b.hotspot.0) as i32);
        let y0 = -(a.hotspot.1.max(b.hotspot.1) as i32);
        let x1 = (a.width - a.hotspot.0).max(b.width - b.hotspot.0) as i32;
        let y1 = (a.height - a.hotspot.1).max(b.height - b.hotspot.1) as i32;
        let mut d = 0u64;
        for y in y0..y1 {
            for x in x0..x1 {
                let (p, q) = (px(a, x, y), px(b, x, y));
                d += (0..4).map(|k| u64::from(p[k].abs_diff(q[k]))).sum::<u64>();
            }
        }
        d as f32 / (((x1 - x0) * (y1 - y0)) as f32 * 4.0 * 255.0)
    }

    #[test]
    fn a_pointer_seen_before_takes_the_same_image() {
        let mut made = Made::default();
        let (a, b) = (pointer(30, 0.0), pointer(30, 1.5));
        let first = made.find(&a, 2.0);
        assert_eq!((first.at, first.new.is_some()), (0, true));
        let other = made.find(&b, 2.0);
        assert_eq!((other.at, other.new.is_some()), (1, true));
        let again = made.find(&a, 2.0);
        assert_eq!((again.at, again.new.is_some()), (0, false));
        // Another size of the window: an image of its own.
        let larger = made.find(&a, 3.0);
        assert_eq!((larger.at, larger.new.is_some()), (2, true));
    }

    #[test]
    fn pointers_ruled_out_early_are_the_different_ones() {
        let all: Vec<_> = (0..40)
            .map(|i| pointer(30 + 7 * (i % 5), i as f32 * 0.16))
            .collect();
        let looks: Vec<_> = all.iter().map(CursorLook::new).collect();
        let mut near = 0;
        for (a, la) in all.iter().zip(&looks) {
            for (b, lb) in all.iter().zip(&looks) {
                let d = plain(a, b);
                for limit in [CURSOR_SAME, CURSOR_FAR, 1.0] {
                    let want = (d <= limit).then_some(d);
                    assert_eq!(cursor_difference(la, lb, limit), want);
                    near += usize::from(limit < 1.0 && d > 0.0 && d <= limit);
                }
            }
        }
        assert!(near > 0, "some pointers alike, not the same");
    }
}
