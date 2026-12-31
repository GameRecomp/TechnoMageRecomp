// SPDX-License-Identifier: MIT
//! The videos on the PlayStation Vita. The library unpacks a picture (`BinkDoFrame`), makes its
//! sound, and converts it into the screen's memory (`BinkCopyToBuffer`), one after the other. Here the
//! unpacking goes on two threads beside the game's, from when the picture's data is read
//! (`BinkNextFrame`): while the picture before is still to be seen and the sound is made. The game's
//! thread waits before anything that touches the picture; and the GPU makes the colours and enlarges the picture. With
//! the processor doing that too, it was half of a picture's work (docs/RESEARCH.md, "The videos on the
//! Vita"). It still does when the GPU cannot, or with `RC_VIDEO=cpu`.

use super::{convert, mark, parts, Rows, BASE};
use rc_runtime::cpu::{Cpu, ESP};
use rc_runtime::dispatch::{call_original, hook};
use rc_runtime::host::Stamp;
use rc_runtime::mem::Mem;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, OnceLock};

/// `BinkDoFrame`, `BinkNextFrame`, `BinkCopyToBuffer` and `BinkClose`, from the library's base.
const DO_FRAME: u32 = 0x9930;
const NEXT_FRAME: u32 = 0x9e20;
const COPY: u32 = 0x8e60;
const CLOSE: u32 = 0xa040;

pub fn register(base: u32) {
    // What the library does with a picture, or with the data it is made from, waits for it.
    hook(base + DO_FRAME, do_frame);
    hook(base + NEXT_FRAME, |c| {
        settle();
        let (m, video) = (c.mem(), c.arg(0));
        timed(Time::Read, || original(c, NEXT_FRAME));
        begin_next(m, video);
    });
    hook(base + COPY, copy);
    hook(base + CLOSE, |c| {
        settle();
        SHOWN.settle();
        *PLAYING.lock().expect("a video") = None;
        original(c, CLOSE);
    });
    let _ = rc_hle::ddraw::LATE.set(late);
    let _ = rc_hle::ddraw::VIDEO.set(video);
}

fn original(c: &mut Cpu, function: u32) {
    call_original(c, BASE.load(Relaxed) + function);
}

// --- What a picture takes ------------------------------------------------------------------------

/// What is measured: the brightness unpacked and the colours, each on its thread; the game's thread in
/// `BinkDoFrame` (the sound, now), waiting for the unpacking, in `BinkNextFrame` (the file) and in
/// `BinkCopyToBuffer`; the planes handed to the GPU, or the colours made without it.
#[derive(Clone, Copy)]
enum Time {
    Light,
    Colors,
    Frame,
    Waited,
    Read,
    Copied,
    Shown,
}

/// Microseconds since the last line in the log.
static TIMES: [AtomicU32; 7] = [const { AtomicU32::new(0) }; 7];

fn timed<R>(time: Time, f: impl FnOnce() -> R) -> R {
    let start = Stamp::now();
    let r = f();
    TIMES[time as usize].fetch_add((start.elapsed_ns() / 1000) as u32, Relaxed);
    r
}

/// The log says for each 100 pictures (the first 1500 of a run) what a picture took.
fn do_frame(c: &mut Cpu) {
    static PICTURES: AtomicU32 = AtomicU32::new(0);
    static SINCE: Mutex<Option<Stamp>> = Mutex::new(None);
    timed(Time::Frame, || original(c, DO_FRAME));
    let n = PICTURES.fetch_add(1, Relaxed) + 1;
    if n % 100 == 0 && n <= 1500 {
        let last = SINCE.lock().expect("a video's time").replace(Stamp::now());
        let whole = last.map_or(0, |s| s.elapsed_ns() / 1000) as f32 / 100_000.0;
        let [light, colors, frame, waited, read, copied, shown] =
            std::array::from_fn(|i| TIMES[i].swap(0, Relaxed) as f32 / 100_000.0);
        let by = if ON_GPU.load(Relaxed) {
            "GPU"
        } else {
            "processor"
        };
        eprintln!(
            "vita: videos ({by}): {n} pictures, one in {whole:.1} ms: unpacked {light:.1} and \
             {colors:.1}, waited for {waited:.1}, sound {frame:.1}, read {read:.1}, copied \
             {copied:.1}, shown {shown:.1}"
        );
    }
}

// --- Work beside the game's thread ---------------------------------------------------------------

type Work = Box<dyn FnOnce() + Send>;

/// A thread that does one thing at a time. (Not rayon's: its threads look for work with `sched_yield`,
/// which sleeps a millisecond here.)
struct Helper {
    state: Mutex<State>,
    came: Condvar,
    done: Condvar,
}

struct State {
    work: Option<Work>,
    busy: bool,
    failed: bool,
    started: bool,
}

impl Helper {
    const fn new() -> Helper {
        Helper {
            state: Mutex::new(State {
                work: None,
                busy: false,
                failed: false,
                started: false,
            }),
            came: Condvar::new(),
            done: Condvar::new(),
        }
    }

    fn start(&'static self, name: &str, work: Work) {
        self.settle();
        let mut s = self.state.lock().expect("a helper");
        s.work = Some(work);
        s.busy = true;
        if !s.started {
            s.started = true;
            rc_platform::vita::helper(name, || self.run());
        }
        self.came.notify_one();
    }

    fn run(&self) {
        let mut s = self.state.lock().expect("a helper");
        loop {
            let Some(work) = s.work.take() else {
                s = self.came.wait(s).expect("a helper");
                continue;
            };
            drop(s);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
            s = self.state.lock().expect("a helper");
            s.busy = false;
            s.failed |= r.is_err();
            self.done.notify_all();
        }
    }

    fn settle(&self) {
        let mut s = self.state.lock().expect("a helper");
        while s.busy {
            s = self.done.wait(s).expect("a helper");
        }
        assert!(!s.failed, "a video's picture not unpacked");
    }
}

static LIGHT: Helper = Helper::new();
static COLORS: Helper = Helper::new();
/// The blocks that change, as the two found them.
static MARKS: [Mutex<Vec<u8>>; 2] = [const { Mutex::new(Vec::new()) }; 2];

/// The picture on the helpers: what `ExpandBink` is given for it, and whether the library has asked
/// for it by now (it has cleared its list of the blocks that change before).
struct Begun {
    a: [u32; 14],
    asked: Option<Mem>,
}
static BEGUN: Mutex<Option<Begun>> = Mutex::new(None);
/// The planes of the picture unpacked last: where, the brightness's pitch and rows.
static PLANES: Mutex<[u32; 3]> = Mutex::new([0; 3]);

/// Unpack a picture on the helpers.
fn begin(m: Mem, a: [u32; 14]) -> Option<()> {
    let p = parts(m, &a)?;
    let mut begun = BEGUN.lock().expect("a picture");
    LIGHT.start(
        "light",
        Box::new(move || {
            // It goes where the picture before the last is: the GPU has that by now.
            SHOWN.settle();
            *MARKS[0].lock().expect("marks") = timed(Time::Light, p.light);
        }),
    );
    COLORS.start(
        "colors",
        Box::new(move || {
            SHOWN.settle();
            *MARKS[1].lock().expect("marks") = timed(Time::Colors, p.colors);
        }),
    );
    *begun = Some(Begun { a, asked: None });
    Some(())
}

/// The next picture's data is read: unpack it, with what `BinkDoFrame` is going to give `ExpandBink`,
/// from the library's record of the video. ([`unpack`] sees whether it was that.)
fn begin_next(m: Mem, video: u32) {
    if video == 0 {
        return;
    }
    let at = |field: u32| m.ld32(video + field);
    // The data: the sound tracks first, each with its length before it.
    let mut data = at(0x104);
    let tracks = at(0xf0);
    if data == 0 || tracks > 8 {
        return;
    }
    for _ in 0..tracks {
        data = data.wrapping_add(4).wrapping_add(m.ld32(data));
    }
    let now = at(0xb8) & 1;
    let planes = |k: u32| (at(0xbc + 4 * k), at(0xc4 + 4 * k));
    let ((before, mask_before), (to, mask)) = (planes(now), planes(now ^ 1));
    let key = m.ld32(at(0x10c).wrapping_add(4 * at(0xc)).wrapping_sub(4)) & 1;
    let a = [
        to,
        before,
        mask,
        mask_before,
        at(0xdc),
        at(0x1e0),
        at(0x1e4),
        at(0xcc),
        at(0xd0),
        data,
        key,
        video + 0x378,
        at(0x20),
        at(0x24),
    ];
    let _ = begin(m, a);
}

/// `ExpandBink`: the picture is being unpacked already, or begins now. `None`: it is the library's.
pub fn unpack(m: Mem, a: &[u32; 14]) -> Option<()> {
    static MISSED: AtomicBool = AtomicBool::new(false);
    let begun = |a: &[u32; 14]| {
        let mut b = BEGUN.lock().expect("a picture");
        let b = b.as_mut().filter(|b| b.a == *a)?;
        b.asked = Some(m);
        Some(())
    };
    *PLANES.lock().expect("planes") = [a[0], a[7], a[8]];
    if begun(a).is_some() {
        return Some(());
    }
    if BEGUN.lock().expect("a picture").is_some() && !MISSED.swap(true, Relaxed) {
        eprintln!("vita: videos: a picture was not the one expected");
    }
    settle();
    if begin(m, *a).is_none() {
        // The library's own goes into the same planes.
        SHOWN.settle();
        return None;
    }
    begun(a)
}

/// Wait for the picture being unpacked.
fn settle() {
    timed(Time::Waited, || {
        LIGHT.settle();
        COLORS.settle();
    });
    if let Some(Begun { a, asked: Some(m) }) = BEGUN.lock().expect("a picture").take() {
        let [light, colors] = [0, 1].map(|k| MARKS[k].lock().expect("marks"));
        mark(m, &a, &light, &colors);
    }
}

// --- Shown by the GPU ----------------------------------------------------------------------------

/// The video playing, shown by the GPU.
#[derive(Clone, Copy)]
struct Playing {
    m: Mem,
    /// Where its first pixel would be in the screen's memory.
    to: u32,
    size: (u32, u32),
    /// The picture's planes: where, the brightness's pitch and rows.
    planes: [u32; 3],
}

static PLAYING: Mutex<Option<Playing>> = Mutex::new(None);
static ON_GPU: AtomicBool = AtomicBool::new(false);

/// Whether the drawing's thread has still to read a picture's planes.
struct Reading(Mutex<bool>, Condvar);
static SHOWN: Reading = Reading(Mutex::new(false), Condvar::new());

impl Reading {
    fn set(&self, reading: bool) {
        *self.0.lock().expect("planes") = reading;
        self.1.notify_all();
    }

    fn settle(&self) {
        let mut s = self.0.lock().expect("planes");
        while *s {
            s = self.1.wait(s).expect("planes");
        }
    }
}

/// `BinkCopyToBuffer`: the video, the screen's memory, its pitch and height, the place there. The
/// library's own runs (the sound, pictures left out when they come late); only what it would write
/// is not written ([`keep`]).
fn copy(c: &mut Cpu) {
    settle();
    let m = c.mem();
    let [video, screen, pitch, _, x, y] =
        std::array::from_fn(|i| m.ld32(c.r[ESP] + 4 + 4 * i as u32));
    let planes = *PLANES.lock().expect("planes");
    static ASKED: OnceLock<bool> = OnceLock::new();
    let on_gpu = video != 0
        && planes[0] != 0
        && planes[1] % 32 == 0
        && planes[2] % 16 == 0
        && *ASKED.get_or_init(|| rc_runtime::host::env("RC_VIDEO").is_none_or(|v| v != "cpu"))
        && rc_hle::d3d::shows_videos();
    ON_GPU.store(on_gpu, Relaxed);
    let playing = on_gpu.then(|| Playing {
        m,
        to: screen + y * pitch + 2 * x,
        size: (m.ld32(video), m.ld32(video + 4)),
        planes,
    });
    timed(Time::Copied, || original(c, COPY));
    // (A picture the library leaves out, as it comes late, is not shown either: the last one stays.)
    let mut now = PLAYING.lock().expect("a video");
    let late = m.ld32(video + LEFT_OUT) != 0;
    *now = match (*now, playing) {
        (Some(before), Some(_)) if late => Some(before),
        (_, new) => new,
    };
}

/// In the library's record of a video: whether the picture copied last was left out.
const LEFT_OUT: u32 = 0x360;

/// The video's picture for the GPU (`rc_hle::ddraw::VIDEO`).
fn video() -> Option<rc_hle::ddraw::VideoPicture> {
    let p = (*PLAYING.lock().expect("a video"))?;
    let [at, pitch, rows] = p.planes;
    let (large, small) = ((pitch * rows) as usize, (pitch / 2 * (rows / 2)) as usize);
    SHOWN.settle();
    SHOWN.set(true);
    // Read, or given up: whoever waits goes on.
    struct Read;
    impl Drop for Read {
        fn drop(&mut self) {
            SHOWN.set(false);
        }
    }
    let read = Read;
    Some(rc_hle::ddraw::VideoPicture {
        to: p.to,
        planes: (pitch, rows),
        size: p.size,
        write: Box::new(move |to| {
            let _read = read;
            timed(Time::Shown, || {
                // The library has red's difference first or blue's, the GPU blue's.
                let (light, colors) = to.split_at_mut(large);
                let (blue, red) = colors.split_at_mut(small);
                let [first, second] = [at + large as u32, at + (large + small) as u32];
                let (b, r) = if BLUE_FIRST.load(Relaxed) {
                    (first, second)
                } else {
                    (second, first)
                };
                p.m.read(at, light);
                p.m.read(b, blue);
                p.m.read(r, red);
            });
        }),
    })
}

/// Whether the planes of the colours are blue's difference, then red's: as the rows to be converted say.
static BLUE_FIRST: AtomicBool = AtomicBool::new(false);

// --- Without the GPU -----------------------------------------------------------------------------

/// The rows of the picture being put on the screen. They are converted when it is shown, by the
/// screen's thread and a helper, while the library decodes the next picture (into other planes
/// than this one's, which it still refers to).
static ROWS: Mutex<Vec<Rows>> = Mutex::new(Vec::new());
static MEM: OnceLock<Mem> = OnceLock::new();

/// Two rows the library would convert.
pub fn keep(m: Mem, rows: Rows) {
    if ON_GPU.load(Relaxed) {
        BLUE_FIRST.store(rows.chroma[0] < rows.chroma[1], Relaxed);
        return;
    }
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
        timed(Time::Shown, || rc_hle::raster::join(|| all(a), || all(b)));
    }))
}
