// SPDX-License-Identifier: MIT
//! The videos (`binkw32.dll`), the two costly parts of its lifted code done here instead: a
//! picture unpacked ([`crate::bink_video`]), and its rows converted into the screen's 16 bits. The
//! library's own tables are read, so the pictures are the same to the bit. On the PlayStation Vita
//! the videos were too slow without; everywhere they take less of the processor.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use rc_runtime::cpu::{Cpu, ESP};
use rc_runtime::dispatch::hook;
use rc_runtime::mem::{Mem, GUEST_TOP};

use crate::bink_video::{plane, Plane, Tables};

/// The conversion, from the library's base: two rows of `n` × 4 pixels (its argument), called
/// through a table.
const TWO_ROWS: u32 = 0x1_6cf0;
/// The rows' pointers: where the pixels go, the brightness, and the two colour differences the
/// rows share, each for two pixels beside each other.
const TO: [u32; 2] = [0x3_f7c0, 0x3_f7c4];
const LUMA: [u32; 2] = [0x3_f7c8, 0x3_f7cc];
const CHROMA: [u32; 2] = [0x3_f7d0, 0x3_f7d4];
/// The tables: a brightness's place in those below; what the first difference adds to red's place
/// and to green's, the second to blue's and to green's; and the three colours' bits, by the sum.
const OF_LUMA: u32 = 0x3_f808;
const RED: u32 = 0x3_fc18;
const GREEN: [u32; 2] = [0x4_0418, 0x4_0018];
const BLUE: u32 = 0x4_0818;
const BITS: [u32; 3] = [0x3_efac, 0x3_d784, 0x3_e398];
static BASE: AtomicU32 = AtomicU32::new(0);

/// Two rows to be converted: their pointers as the library had them, and how many times four
/// pixels.
#[derive(Clone, Copy)]
struct Rows {
    to: [u32; 2],
    luma: [u32; 2],
    chroma: [u32; 2],
    n: usize,
}

/// The library lies at `base`.
pub fn register(base: u32) {
    BASE.store(base, Relaxed);
    hook(base + TWO_ROWS, two_rows);
    hook(base + EXPAND, expand);
    #[cfg(target_os = "vita")]
    vita::register(base);
}

fn two_rows(c: &mut Cpu) {
    let m = c.mem();
    let base = BASE.load(Relaxed);
    let n = m.ld32(c.r[ESP] + 4);
    let at = |g: [u32; 2]| g.map(|g| m.ld32(base + g));
    let rows = Rows {
        to: at(TO),
        luma: at(LUMA),
        chroma: at(CHROMA),
        n: n as usize,
    };
    #[cfg(target_os = "vita")]
    vita::keep(m, rows);
    #[cfg(not(target_os = "vita"))]
    convert(m, &rows);
    let on = |g: [u32; 2], was: [u32; 2], by: u32| {
        for (g, was) in g.into_iter().zip(was) {
            m.st32(base + g, was.wrapping_add(by));
        }
    };
    on(TO, rows.to, 8 * n);
    on(LUMA, rows.luma, 4 * n);
    on(CHROMA, rows.chroma, 2 * n);
    rc_runtime::imports::ret_stdcall(c, 0, 1);
}

/// Two rows converted.
fn convert(m: Mem, rows: &Rows) {
    let base = BASE.load(Relaxed);
    let n = rows.n;
    // Pieces of the guest's memory: planes and tables nothing writes meanwhile, and rows of
    // the screen's that are this one's alone.
    let bytes = |a: u32, n: usize| {
        m.piece(a, n).map(|p| {
            // SAFETY: as said above.
            unsafe { std::slice::from_raw_parts(p.cast_const(), n) }
        })
    };
    let (Some(u), Some(v)) = (bytes(rows.chroma[0], 2 * n), bytes(rows.chroma[1], 2 * n)) else {
        return;
    };
    let (Some(y0), Some(y1), Some(to0), Some(to1)) = (
        bytes(rows.luma[0], 4 * n),
        bytes(rows.luma[1], 4 * n),
        m.piece(rows.to[0], 8 * n),
        m.piece(rows.to[1], 8 * n),
    ) else {
        return;
    };
    // SAFETY: as above.
    let (to0, to1) = unsafe {
        (
            std::slice::from_raw_parts_mut(to0, 8 * n),
            std::slice::from_raw_parts_mut(to1, 8 * n),
        )
    };
    // (Not checked on 32-bit ARM, as the library's code is not there either.)
    #[cfg(target_arch = "arm")]
    // SAFETY: the library's own tables; a place in them is a sum of the library's.
    let word = |a: u32| unsafe { m.unchecked(a).cast::<u32>().read_unaligned() };
    #[cfg(not(target_arch = "arm"))]
    let word = |a: u32| m.ld32(a);
    let entry = |t: u32, i: u8| word(base + t + 4 * u32::from(i));
    let bits = |t: u32, sum: u32| base.wrapping_add(t).wrapping_add(sum.wrapping_mul(4));
    let rows = to0
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(to1.as_chunks_mut::<4>().0)
        .zip(y0.as_chunks::<2>().0.iter().zip(y1.as_chunks::<2>().0))
        .zip(u.iter().zip(v));
    for (((d0, d1), (l0, l1)), (&u, &v)) in rows {
        let red = bits(BITS[0], entry(RED, u));
        let green = bits(BITS[1], entry(GREEN[0], u).wrapping_add(entry(GREEN[1], v)));
        let blue = bits(BITS[2], entry(BLUE, v));
        let pixel = |l: u8| {
            let y = entry(OF_LUMA, l);
            word(red.wrapping_add(y)) | word(green.wrapping_add(y)) | word(blue.wrapping_add(y))
        };
        *d0 = (pixel(l0[0]) | pixel(l0[1]) << 16).to_le_bytes();
        *d1 = (pixel(l1[0]) | pixel(l1[1]) << 16).to_le_bytes();
    }
}

/// The unpacking of a picture (`ExpandBink`), from the library's base, and its tables (`Tables`).
const EXPAND: u32 = 0x2610;
const INTRA: u32 = 0x2_f1ec;
const INTER: u32 = 0x3_11ec;
const ORDERS: u32 = 0x3_31f8;
const CODE_BITS: u32 = 0x3_39d8;
const CODES: u32 = 0x3_6030;

/// `ExpandBink`: where the picture's planes go, the picture's before, (the same of the transparency's,)
/// which blocks change, the size, the pitch, the rows of the brightness's plane, the data, …, the flags.
fn expand(c: &mut Cpu) {
    let m = c.mem();
    let a: [u32; 14] = std::array::from_fn(|i| m.ld32(c.r[ESP] + 4 + 4 * i as u32));
    // Not the transparency, the older revisions, nor pictures without colours: no video here has them.
    const OTHERS: u32 = 0x12_8000;
    let mine = || (a[12] | a[13]) & OTHERS == 0 && unpack(m, &a).is_some();
    #[cfg(target_os = "vita")]
    let mine = || vita::timed(0, mine);
    if !mine() {
        return rc_runtime::dispatch::call_original(c, BASE.load(Relaxed) + EXPAND);
    }
    rc_runtime::imports::ret_stdcall(c, 0, 14);
}

fn unpack(m: Mem, a: &[u32; 14]) -> Option<()> {
    let base = BASE.load(Relaxed);
    let [to, before, _, _, changed, width, height, pitch, rows, data, ..] = *a;
    // Pieces of the guest's memory: the library's constant tables, the data and the picture before,
    // which nothing writes meanwhile, and the new picture's planes, which are this call's.
    let piece = |at: u32, n: usize| {
        m.piece(at, n).map(|p| {
            // SAFETY: as said above.
            unsafe { std::slice::from_raw_parts(p.cast_const(), n) }
        })
    };
    // As above; the three planes and the blocks' marks lie beside each other.
    let own = |at: u32, n: usize| {
        m.piece(at, n).map(|p| {
            // SAFETY: as said above.
            unsafe { std::slice::from_raw_parts_mut(p, n) }
        })
    };
    let factors = |at: u32| {
        piece(base + at, 0x1000)?
            .as_chunks::<4>()
            .0
            .as_chunks::<64>()
            .0
            .try_into()
            .ok()
    };
    let bits: [u8; 16] = piece(base + CODE_BITS, 16)?.try_into().ok()?;
    let mut codes: [&[u8]; 16] = [&[]; 16];
    for (i, code) in codes.iter_mut().enumerate() {
        *code = piece(m.ld32(base + CODES + 4 * i as u32), 1 << bits[i])?;
    }
    let tables = Tables {
        intra: factors(INTRA)?,
        inter: factors(INTER)?,
        orders: piece(base + ORDERS, 0x400)?
            .as_chunks::<64>()
            .0
            .try_into()
            .ok()?,
        codes,
        bits,
    };
    let eights = |n: u32| (n as usize).next_multiple_of(8);
    let (w, h) = (eights(width), eights(height));
    let (cw, ch) = (eights(width.div_ceil(2)), eights(height.div_ceil(2)));
    let (large, small) = (pitch as usize, pitch as usize / 2);
    let (colors, second) = (pitch * rows, pitch / 2 * (rows / 2));
    // The brightness's part of the data begins with its length.
    let first = m.ld32(data);
    let part = |at: u32| piece(at, (GUEST_TOP.checked_sub(at)? as usize).min(1 << 20));
    let (light_data, color_data) = (part(data + 4)?, part(data + first)?);
    let mut light = Plane {
        to: own(to, large * h)?,
        before: piece(before, large * h)?,
        width: w,
        height: h,
        pitch: large,
        changed: own(changed, large / 16 * h.div_ceil(16))?,
        scale: 1,
    };
    let color = |at: u32| Some((own(to + at, small * ch)?, piece(before + at, small * ch)?));
    let planes = [color(colors)?, color(colors + second)?];
    let mut marks = vec![0u8; small / 8 * ch.div_ceil(8)];
    // At once: the brightness is some two thirds of the work.
    rc_hle::raster::join(
        || plane(&mut light, light_data, &tables),
        || {
            let mut at = 0;
            for (to, before) in planes {
                let mut p = Plane {
                    to,
                    before,
                    width: cw,
                    height: ch,
                    pitch: small,
                    changed: &mut marks,
                    scale: 2,
                };
                at += plane(&mut p, &color_data[at..], &tables);
            }
        },
    );
    for (to, from) in light.changed.iter_mut().zip(&marks) {
        *to |= from;
    }
    Some(())
}

/// The PlayStation Vita: the rows converted by another thread, and what a picture takes in the log.
#[cfg(target_os = "vita")]
mod vita {
    use super::{convert, Rows, BASE};
    use rc_runtime::cpu::Cpu;
    use rc_runtime::dispatch::{call_original, hook};
    use rc_runtime::host::Stamp;
    use rc_runtime::mem::Mem;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use std::sync::{Mutex, OnceLock};

    /// `BinkDoFrame`, `BinkNextFrame` and `BinkCopyToBuffer`, from the library's base: measured only.
    const DO_FRAME: u32 = 0x9930;
    const NEXT_FRAME: u32 = 0x9e20;
    const COPY: u32 = 0x7a60;

    /// The rows of the picture being put on the screen. They are converted when it is shown, by the
    /// screen's thread and a helper, while the library decodes the next picture (into other planes
    /// than this one's, which it still refers to).
    static ROWS: Mutex<Vec<Rows>> = Mutex::new(Vec::new());
    static MEM: OnceLock<Mem> = OnceLock::new();

    /// Microseconds since the last line in the log: pictures unpacked; `BinkDoFrame` (with that and
    /// the sound); `BinkNextFrame` (the file read); `BinkCopyToBuffer`; the colours made, by the
    /// screen's thread.
    static TIMES: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];

    pub fn register(base: u32) {
        hook(base + DO_FRAME, do_frame);
        hook(base + NEXT_FRAME, |c| {
            timed(2, || call_original(c, BASE.load(Relaxed) + NEXT_FRAME));
        });
        hook(base + COPY, |c| {
            timed(3, || call_original(c, BASE.load(Relaxed) + COPY));
        });
        let _ = rc_hle::ddraw::LATE.set(late);
    }

    pub fn timed<R>(time: usize, f: impl FnOnce() -> R) -> R {
        let start = Stamp::now();
        let r = f();
        TIMES[time].fetch_add((start.elapsed_ns() / 1000) as u32, Relaxed);
        r
    }

    pub fn keep(m: Mem, rows: Rows) {
        MEM.get_or_init(|| m);
        // The picture before is done with first: its planes are what comes next.
        if ROWS.lock().expect("a video's rows").is_empty() {
            rc_platform::later::settle();
        }
        ROWS.lock().expect("a video's rows").push(rows);
    }

    /// The rows kept, to be converted.
    fn late() -> Option<Box<dyn FnOnce() + Send>> {
        let rows = std::mem::take(&mut *ROWS.lock().expect("a video's rows"));
        let m = MEM.get().copied()?;
        if rows.is_empty() {
            return None;
        }
        Some(Box::new(move || {
            let (a, b) = rows.split_at(rows.len() / 2);
            let all = |rows: &[Rows]| rows.iter().for_each(|r| convert(m, r));
            timed(4, || rc_hle::raster::join(|| all(a), || all(b)));
        }))
    }

    /// The log says for each 100 pictures (the first 1500 of a run) what a picture took.
    fn do_frame(c: &mut Cpu) {
        static PICTURES: AtomicU32 = AtomicU32::new(0);
        static SINCE: Mutex<Option<Stamp>> = Mutex::new(None);
        timed(1, || call_original(c, BASE.load(Relaxed) + DO_FRAME));
        let n = PICTURES.fetch_add(1, Relaxed) + 1;
        if n % 100 == 0 && n <= 1500 {
            let last = SINCE.lock().expect("a video's time").replace(Stamp::now());
            let whole = last.map_or(0, |s| s.elapsed_ns() / 1000) as f32 / 100_000.0;
            let [unpacked, frame, next, copied, colors] =
                std::array::from_fn(|i| TIMES[i].swap(0, Relaxed) as f32 / 100_000.0);
            eprintln!(
                "vita: videos: {n} pictures, one in {whole:.1} ms: unpacked {unpacked:.1}, with \
                 the sound {frame:.1}, read {next:.1}, copied {copied:.1}, colours {colors:.1}"
            );
        }
    }
}
