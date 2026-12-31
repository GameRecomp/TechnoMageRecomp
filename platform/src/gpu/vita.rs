// SPDX-License-Identifier: MIT
//! The renderer on the PlayStation Vita, on its own graphics library (SceGxm, `crate::vita::gxm`):
//! the same calls as in a browser (`web.rs`), the target kept on the GPU between batches.
//!
//! The Vita compiles no shaders without a file of Sony's, so there are a few made beforehand
//! (`crate::vita::shaders`), which the states the game draws in (counted over all its worlds: a texture
//! times the vertices' colour or the colour alone, an alpha test "at least", no fog, no second
//! texture; docs/PLAN.md, 2026-12-12) are brought down to on the processor: an argument a stage
//! leaves out is a vertex colour of 1 or a texture read without its alpha; a triangle that lies on
//! the screen texel for pixel (`Vertex::exact`) is one sampled at the nearest texel; the rims'
//! depth is pushed back in their vertices. A second stage and fog are left out.
//!
//! A batch is a scene of the library's. The GPU works on it while the next is made: the vertices
//! go into one of [`FRAMES`] parts of a buffer in turn, taken again only once the GPU has shown the
//! frame it was for, and memory given back waits as long.

use super::guest::strip;
use super::{Command, Draw, GpuPicture, Guest, OverlayImage, Texture, Vertex, NO_BOX};
use crate::vita::gxm::{self, *};
use crate::vita::{shaders, SCREEN};
use std::collections::{BTreeMap, HashMap};
use std::ffi::{c_void, CStr};
use std::ptr::{null, null_mut};

/// Frames under way at a time: one being made, one drawn by the GPU, one more for the display.
const FRAMES: usize = 3;
/// A frame's vertices (bytes).
const VERTICES: usize = 3 << 20;
/// The textures' memory: of the GPU's 128 MiB (which homebrew gets 112 of) the most, past the
/// targets, the screen's buffers and the depth.
const TEXTURES: u32 = 72 << 20;
/// The largest target: more than the screen shows, for the resolutions above the game's.
const LARGEST: (u32, u32) = (1024, 768);

/// A vertex as the shaders take it.
#[repr(C)]
#[derive(Clone, Copy)]
struct Corner {
    position: [f32; 4],
    color: [u8; 4],
    uv: [f32; 2],
}

/// A program for the GPU, kept for good at a multiple of 16 bytes, as the library wants it.
fn program(words: &[u32]) -> *const c_void {
    let layout = std::alloc::Layout::from_size_align(4 * words.len(), 16).expect("a program");
    // SAFETY: a program has words; the memory holds them and is never freed.
    unsafe {
        let p = std::alloc::alloc(layout).cast::<u32>();
        assert!(!p.is_null(), "memory for a program");
        std::ptr::copy_nonoverlapping(words.as_ptr(), p, words.len());
        p.cast()
    }
}

/// The programs drawn with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Paint {
    Colored,
    Textured,
    Tested,
}

/// A program registered, and where its uniform is.
struct Program {
    id: *mut ProgramId,
    uniform: Option<u32>,
}

/// A picture of [`LARGEST`]'s memory the GPU draws into and reads.
struct Target {
    pixels: *mut u32,
    surface: ColorSurface,
    texture: gxm::Texture,
    size: (u32, u32),
}

/// A texture in the pool: its place and size there, how it is laid out, when it was last used.
struct Held {
    at: u32,
    bytes: u32,
    texture: gxm::Texture,
    used: u64,
}

/// A video's picture: three planes ([`gxm::YUV420`]) which the GPU makes colours of and enlarges.
pub struct Video {
    /// The brightness's size: a multiple of 32 wide, of 16 high.
    pub planes: (u32, u32),
    /// How much of it is the picture, and where on the frame that is.
    pub size: (u32, u32),
    pub at: (i32, i32),
    /// The frame's size; black where the picture is not.
    pub frame: (u32, u32),
    /// Writes the planes, one behind the other, into the GPU's memory (which the processor's cache is
    /// not between: written in order and never read). By the drawing's thread.
    pub write: Box<dyn FnOnce(&mut [u8]) + Send>,
}

/// What a frame shown is made of: a texture, how much of it is the frame (`size` of `texels`), and
/// where on the frame it lies.
struct Shot {
    texture: gxm::Texture,
    texels: (u32, u32),
    size: (u32, u32),
    frame: (u32, u32),
    at: (i32, i32),
}

/// What the display's queue hands its callback.
#[repr(C)]
struct Shown {
    pixels: *mut c_void,
}

struct Drawer {
    context: *mut Context,
    patcher: *mut Patcher,
    plain: (*mut VertexProgram, *const c_void),
    programs: BTreeMap<Paint, Program>,
    fragments: BTreeMap<(Paint, BlendInfo), *mut FragmentProgram>,
    index: *const u16,
    /// The vertices' buffer, the part in use and how far.
    vertices: *mut u8,
    filled: usize,
    /// The frame being made (from 1), and where the GPU notes the last one done.
    frame: u64,
    done: *mut u32,
    pool: Pool,
    textures: HashMap<(u32, u32, u32), Held, Quickly>,
    images: HashMap<u64, Held, Quickly>,
    /// Pieces of the pool given back once the GPU is past the frame.
    given: Vec<(u64, u32, u32)>,
    /// The target, the picture flipped to the front; their common depth and render target.
    target: Target,
    front: Target,
    holds: bool,
    front_holds: bool,
    depth: DepthSurface,
    surface: (*mut RenderTarget, (u32, u32)),
    /// The screen's buffers, the one shown last.
    screen: [(Target, *mut SyncObject); FRAMES],
    screen_target: *mut RenderTarget,
    now: usize,
    full: bool,
    /// What the log has said of the GPU's first work ([`Drawer::note`]).
    noted: Vec<&'static str>,
}

// SAFETY: the library's objects are made and used by one thread (the drawing's).
unsafe impl Send for Drawer {}

fn check(r: i32, what: &str) -> Result<(), String> {
    if r < 0 {
        Err(format!("{what} ({r:#x})"))
    } else {
        Ok(())
    }
}

extern "C" fn host_alloc(_: *mut c_void, size: u32) -> *mut c_void {
    // SAFETY: the C library's.
    unsafe { malloc(size as usize) }
}

extern "C" fn host_free(_: *mut c_void, p: *mut c_void) {
    // SAFETY: memory of `host_alloc`'s.
    unsafe { free(p) }
}

unsafe extern "C" {
    fn malloc(n: usize) -> *mut c_void;
    fn free(p: *mut c_void);
}

/// The display's queue: a frame is done, show it from the next picture on.
extern "C" fn show(data: *const c_void) {
    // SAFETY: the queue hands over what `present` gave it.
    crate::vita::show(unsafe { (*data.cast::<Shown>()).pixels });
}

/// A quick hash for small keys of ours (std's stands up to keys chosen by an attacker, at some 200
/// instructions each; a frame asks some hundred times).
#[derive(Default)]
struct Quick(u32);

impl std::hash::Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u32(u32::from(b));
        }
    }

    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x9e37_79b9);
    }

    fn write_u64(&mut self, v: u64) {
        self.write_u32(v as u32);
        self.write_u32((v >> 32) as u32);
    }

    fn finish(&self) -> u64 {
        // (The table takes its place from the low bits and a tag from the highest.)
        let h = self.0 ^ self.0 >> 15;
        u64::from(h) << 32 | u64::from(h)
    }
}

type Quickly = std::hash::BuildHasherDefault<Quick>;

/// The textures on the GPU, by their keys: the game's side need not bring their pixels again.
static HELD: std::sync::Mutex<Option<std::collections::HashSet<(u32, u32, u32), Quickly>>> =
    std::sync::Mutex::new(None);

/// Whether the GPU has the texture `key`.
pub fn holds_texture(key: (u32, u32, u32)) -> bool {
    let held = HELD.lock().expect("textures held");
    held.as_ref().is_some_and(|h| h.contains(&key))
}

fn note_texture(key: (u32, u32, u32), there: bool) {
    let mut held = HELD.lock().expect("textures held");
    let held = held.get_or_insert_with(Default::default);
    if there {
        held.insert(key);
    } else {
        held.remove(&key);
    }
}

/// Where the frame last shown is: the screen's buffer, its place there (x, y, width, height).
type Last = (usize, [u32; 4]);
static LAST: std::sync::Mutex<Option<Last>> = std::sync::Mutex::new(None);

/// The frame last shown into RGBA8 (screenshots).
pub fn read_present(width: u32, height: u32) -> Vec<u8> {
    settle();
    let mut out = Vec::with_capacity((4 * width * height) as usize);
    if let Some((pixels, [x, y, w, h])) = *LAST.lock().expect("last frame") {
        for row in 0..height.min(h) {
            for col in 0..width.min(w) {
                let at = ((y + row) * SCREEN.0 + x + col) as usize;
                // SAFETY: inside the screen's buffer, which lives for the program.
                let p = unsafe { (pixels as *const u32).add(at).read_volatile() };
                out.extend_from_slice(&(p | 0xff00_0000).to_le_bytes());
            }
        }
    }
    out.resize((4 * width * height) as usize, 0);
    out
}

fn stride(width: u32) -> u32 {
    width.div_ceil(64) * 64
}

impl Target {
    fn new() -> Result<Target, String> {
        Ok(Target {
            pixels: block(4 * stride(LARGEST.0) * LARGEST.1, Use::Video)?
                .0
                .cast(),
            surface: ColorSurface::default(),
            texture: gxm::Texture::default(),
            size: (0, 0),
        })
    }

    /// Make it `size` large (what it holds is lost).
    fn resize(&mut self, size: (u32, u32)) -> Result<(), String> {
        if self.size == size {
            return Ok(());
        }
        self.size = size;
        let pixels = self.pixels.cast();
        // SAFETY: the memory holds the largest size.
        unsafe {
            check(
                sceGxmColorSurfaceInit(
                    &mut self.surface,
                    0,
                    0,
                    0,
                    0,
                    size.0,
                    size.1,
                    stride(size.0),
                    pixels,
                ),
                "a surface to draw on",
            )?;
            // Read whole rows, with what lies beside the picture: the width in the coordinates.
            check(
                sceGxmTextureInitLinear(&mut self.texture, pixels, RGB1, stride(size.0), size.1, 0),
                "a surface to read",
            )?;
            sceGxmTextureSetUAddrMode(&mut self.texture, CLAMP);
            sceGxmTextureSetVAddrMode(&mut self.texture, CLAMP);
        }
        Ok(())
    }
}

fn filtered(t: &gxm::Texture, linear: bool) -> gxm::Texture {
    let mut t = *t;
    let f = if linear { LINEAR } else { POINT };
    // SAFETY: a texture set up before.
    unsafe {
        sceGxmTextureSetMinFilter(&mut t, f);
        sceGxmTextureSetMagFilter(&mut t, f);
    }
    t
}

/// D3DBLEND factors as the library's.
fn factor(f: u32) -> u8 {
    match f {
        1 => 0,
        3 => 2,
        4 => 3,
        5 => 4,
        6 => 5,
        7 => 8,
        8 => 9,
        9 => 6,
        10 => 7,
        11 => 10,
        _ => 1,
    }
}

/// The blending of a draw (D3DBLEND's source and destination), written with the target's alpha or
/// without.
fn blending(blend: Option<(u32, u32)>, alpha: bool) -> BlendInfo {
    let mask = if alpha { 15 } else { 14 };
    match blend {
        None => BlendInfo {
            mask,
            ..BlendInfo::default()
        },
        Some((s, d)) => {
            let f = factor(s) | factor(d) << 4;
            BlendInfo {
                mask,
                funcs: 0x11,
                color: f,
                alpha: f,
            }
        }
    }
}

/// D3DCMPFUNC as the library's depth function.
fn compare(f: u32) -> u32 {
    if (1..=8).contains(&f) {
        (f - 1) << 22
    } else {
        DEPTH_ALWAYS
    }
}

/// Where a texel lies in a texture whose sides are powers of two, as the GPU reads it fastest: the
/// bits of its place interleaved (v lowest), the longer side's rest above them.
fn twiddle(v: u32) -> u32 {
    let mut v = v & 0xffff;
    v = (v | v << 8) & 0x00ff_00ff;
    v = (v | v << 4) & 0x0f0f_0f0f;
    v = (v | v << 2) & 0x3333_3333;
    (v | v << 1) & 0x5555_5555
}

fn twiddled(width: u32, height: u32) -> (Vec<u32>, Vec<u32>) {
    let square = width.min(height);
    let bits = 2 * square.trailing_zeros();
    let place = |i: u32| (twiddle(i & (square - 1)), (i / square) << bits);
    (
        (0..width)
            .map(|x| {
                let (l, h) = place(x);
                l << 1 | h
            })
            .collect(),
        (0..height)
            .map(|y| {
                let (l, h) = place(y);
                l | h
            })
            .collect(),
    )
}

impl Drawer {
    fn start() -> Result<Drawer, String> {
        let params = InitializeParams {
            flags: 0,
            max_pending: FRAMES as u32 - 1,
            callback: show,
            callback_data_size: std::mem::size_of::<Shown>() as u32,
            parameter_buffer_size: 16 << 20,
        };
        // SAFETY: the parameters are valid for the call.
        check(unsafe { sceGxmInitialize(&params) }, "sceGxmInitialize")?;
        const VDM: u32 = 256 << 10;
        const VERTEX: u32 = 2 << 20;
        const FRAGMENT: u32 = 512 << 10;
        const CODE: u32 = 64 << 10;
        let usse = block(CODE, Use::FragmentCode)?;
        let params = ContextParams {
            // SAFETY: the C library's; kept for the program.
            host: unsafe { malloc(4 << 10) },
            host_size: 4 << 10,
            vdm: block(VDM, Use::Data)?.0.cast(),
            vdm_size: VDM,
            vertex: block(VERTEX, Use::Data)?.0.cast(),
            vertex_size: VERTEX,
            fragment: block(FRAGMENT, Use::Data)?.0.cast(),
            fragment_size: FRAGMENT,
            usse: usse.0.cast(),
            usse_size: CODE,
            usse_offset: usse.1,
        };
        let mut context = null_mut();
        // SAFETY: as above.
        let r = unsafe { sceGxmCreateContext(&params, &mut context) };
        check(r, "sceGxmCreateContext")?;
        let (vcode, fcode) = (
            block(CODE, Use::VertexCode)?,
            block(CODE, Use::FragmentCode)?,
        );
        let params = PatcherParams {
            user: null_mut(),
            host_alloc,
            host_free,
            buffer_calls: [0; 2],
            buffer: block(CODE, Use::Data)?.0.cast(),
            buffer_size: CODE,
            vertex_calls: [0; 2],
            vertex: vcode.0.cast(),
            vertex_size: CODE,
            vertex_offset: vcode.1,
            fragment_calls: [0; 2],
            fragment: fcode.0.cast(),
            fragment_size: CODE,
            fragment_offset: fcode.1,
        };
        let mut patcher = null_mut();
        // SAFETY: as above.
        let r = unsafe { sceGxmShaderPatcherCreate(&params, &mut patcher) };
        check(r, "sceGxmShaderPatcherCreate")?;
        let register = |code: *const c_void, name: &str| -> Result<Program, String> {
            let mut id = null_mut();
            // SAFETY: `code` is a program built in; the names are C strings.
            unsafe {
                check(sceGxmProgramCheck(code), name)?;
                check(
                    sceGxmShaderPatcherRegisterProgram(patcher, code, &mut id),
                    name,
                )?;
                let p = sceGxmProgramFindParameterByName(code, c"least".as_ptr());
                Ok(Program {
                    id,
                    uniform: (!p.is_null()).then(|| sceGxmProgramParameterGetResourceIndex(p)),
                })
            }
        };
        let vertex = |code: *const c_void, name: &str| -> Result<_, String> {
            let p = register(code, name)?;
            let all: [(&CStr, u8, u8, u16); 3] = [
                (c"position", F32, 4, 0),
                (c"color", U8N, 4, 16),
                (c"uv", F32, 2, 20),
            ];
            let mut attributes = Vec::new();
            for (n, format, components, offset) in &all {
                // SAFETY: a program built in, a C string.
                let at = unsafe { sceGxmProgramFindParameterByName(code, n.as_ptr()) };
                if at.is_null() {
                    return Err(format!("{name}: no {n:?}"));
                }
                attributes.push(Attribute {
                    stream: 0,
                    offset: *offset,
                    format: *format,
                    components: *components,
                    // SAFETY: the parameter just found.
                    register: unsafe { sceGxmProgramParameterGetResourceIndex(at) } as u16,
                });
            }
            let stream = Stream {
                stride: std::mem::size_of::<Corner>() as u16,
                index_source: 0,
            };
            let mut out = null_mut();
            // SAFETY: the lists are valid for the call.
            let r = unsafe {
                sceGxmShaderPatcherCreateVertexProgram(
                    patcher,
                    p.id,
                    attributes.as_ptr(),
                    attributes.len() as u32,
                    &stream,
                    1,
                    &mut out,
                )
            };
            check(r, name)?;
            Ok((out, code))
        };
        let plain = vertex(program(&shaders::vertex()), "vertex")?;
        let mut programs = BTreeMap::new();
        for (paint, code, name) in [
            (Paint::Colored, shaders::colored(), "colored"),
            (Paint::Textured, shaders::textured(), "textured"),
            (Paint::Tested, shaders::tested(), "tested"),
        ] {
            programs.insert(paint, register(program(&code), name)?);
        }
        let index = block(2 * 65536, Use::Data)?.0.cast::<u16>();
        for i in 0..=65535u16 {
            // SAFETY: inside the block.
            unsafe { index.add(i as usize).write(i) };
        }
        let mut depth = DepthSurface::default();
        let samples = stride(LARGEST.0);
        let memory = block(4 * samples * LARGEST.1.div_ceil(32) * 32, Use::Video)?.0;
        // SAFETY: the memory holds the largest target's depth; it is kept between scenes.
        unsafe {
            check(
                sceGxmDepthStencilSurfaceInit(
                    &mut depth,
                    DF32,
                    TILED,
                    samples,
                    memory.cast(),
                    null_mut(),
                ),
                "the depth",
            )?;
            sceGxmDepthStencilSurfaceSetForceLoadMode(&mut depth, FORCE_LOAD);
            sceGxmDepthStencilSurfaceSetForceStoreMode(&mut depth, FORCE_STORE);
        }
        let mut screen = Vec::new();
        for _ in 0..FRAMES {
            let mut t = Target::new()?;
            t.resize(SCREEN)?;
            let mut sync = null_mut();
            // SAFETY: an out pointer.
            let r = unsafe { sceGxmSyncObjectCreate(&mut sync) };
            check(r, "a sync object")?;
            screen.push((t, sync));
        }
        // SAFETY: the library's region, whose first words are ours to use.
        let done = unsafe { sceGxmGetNotificationRegion() };
        // SAFETY: as above.
        unsafe { done.write_volatile(0) };
        Ok(Drawer {
            context,
            patcher,
            plain,
            programs,
            fragments: BTreeMap::new(),
            index,
            vertices: block((VERTICES * FRAMES) as u32, Use::Data)?.0,
            filled: 0,
            frame: 1,
            done,
            pool: Pool::new(TEXTURES)?,
            textures: HashMap::default(),
            images: HashMap::default(),
            given: Vec::new(),
            target: Target::new()?,
            front: Target::new()?,
            holds: false,
            front_holds: false,
            depth,
            surface: (null_mut(), (0, 0)),
            screen: screen
                .try_into()
                .map_err(|_| "the screen's buffers".to_string())?,
            screen_target: render_target(SCREEN, 1)?,
            now: 0,
            full: false,
            noted: Vec::new(),
        })
    }

    fn fragment(&mut self, paint: Paint, blend: BlendInfo) -> *mut FragmentProgram {
        if let Some(&p) = self.fragments.get(&(paint, blend)) {
            return p;
        }
        let program = &self.programs[&paint];
        let vertex = self.plain.1;
        let info: *const BlendInfo = if blend.funcs == 0 && blend.mask == 15 {
            null()
        } else {
            &blend
        };
        let mut out = null_mut();
        // SAFETY: the programs are registered; the blending is valid for the call. The output is
        // four bytes, as every surface here.
        let r = unsafe {
            sceGxmShaderPatcherCreateFragmentProgram(
                self.patcher,
                program.id,
                1,
                0,
                info,
                vertex,
                &mut out,
            )
        };
        if r < 0 {
            eprintln!("vita: a program for the GPU not made ({r:#x})");
        }
        self.fragments.insert((paint, blend), out);
        out
    }

    // --- Memory ---------------------------------------------------------------------------

    /// Room for `n` vertices of `T` in this frame's part, or `None` when it is full.
    fn room<T>(&mut self, n: usize) -> Option<*mut T> {
        let bytes = n * std::mem::size_of::<T>();
        if self.filled + bytes > VERTICES {
            if !self.full {
                self.full = true;
                eprintln!("vita: more vertices in a frame than there is room for");
            }
            return None;
        }
        let part = (self.frame as usize % FRAMES) * VERTICES;
        // SAFETY: inside the buffer.
        let p = unsafe { self.vertices.add(part + self.filled) };
        self.filled += bytes.div_ceil(16) * 16;
        Some(p.cast())
    }

    /// Give back what the GPU no longer reads.
    fn collect(&mut self) {
        // SAFETY: the word the GPU writes.
        let done = u64::from(unsafe { self.done.read_volatile() });
        let pool = &mut self.pool;
        self.given.retain(|&(frame, at, bytes)| {
            let keep = frame > done;
            if !keep {
                pool.give(at, bytes);
            }
            keep
        });
    }

    /// `bytes` of the pool, textures not used for long given up for them.
    fn take(&mut self, bytes: u32) -> Option<u32> {
        loop {
            if let Some(at) = self.pool.take(bytes) {
                return Some(at);
            }
            let old = self
                .textures
                .iter()
                .filter(|(_, h)| h.used < self.frame)
                .min_by_key(|(_, h)| h.used)
                .map(|(k, _)| *k);
            if let Some(h) = old.and_then(|k| self.textures.remove(&k)) {
                if let Some(k) = old {
                    note_texture(k, false);
                }
                self.given.push((h.used, h.at, h.bytes));
            } else if self.given.is_empty() {
                return None;
            }
            // SAFETY: the word the GPU writes; the wait is for work handed to it.
            unsafe {
                if self
                    .given
                    .iter()
                    .any(|g| g.0 > u64::from(self.done.read_volatile()))
                {
                    sceGxmFinish(self.context);
                }
            }
            // Frames before this one are done now, those of this frame when its scenes are.
            let frame = self.frame;
            let pool = &mut self.pool;
            let mut any = false;
            self.given.retain(|&(f, at, n)| {
                if f < frame {
                    pool.give(at, n);
                    any = true;
                }
                f >= frame
            });
            if !any && old.is_none() {
                return None;
            }
        }
    }

    /// A picture's pixels into the pool: laid out for the GPU when its sides are powers of two,
    /// else in rows.
    fn upload(&mut self, width: u32, height: u32, rgba: &[u8]) -> Option<Held> {
        let (width, height) = (width.max(1), height.max(1));
        let swizzled =
            width.is_power_of_two() && height.is_power_of_two() && width.min(height) >= 8;
        let row = if swizzled {
            width
        } else {
            width.div_ceil(8) * 8
        };
        let bytes = 4 * row * height;
        let at = self.take(bytes)?;
        let to = self.pool.at(at).cast::<u32>();
        let from = rgba.as_chunks::<4>().0;
        let mut texture = gxm::Texture::default();
        if swizzled {
            let (xs, ys) = twiddled(width, height);
            for (line, y) in from.chunks_exact(width as usize).zip(&ys) {
                for (p, x) in line.iter().zip(&xs) {
                    // SAFETY: inside the piece: x and y are places in a width × height texture.
                    unsafe { to.add((x | y) as usize).write(u32::from_le_bytes(*p)) };
                }
            }
        } else {
            for (y, line) in from.chunks_exact(width as usize).enumerate() {
                // SAFETY: a row inside the piece.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        line.as_ptr().cast(),
                        to.add(y * row as usize),
                        width as usize,
                    );
                }
            }
        }
        // SAFETY: the piece holds the texture.
        let r = unsafe {
            if swizzled {
                sceGxmTextureInitSwizzled(&mut texture, to.cast(), RGBA8, width, height, 0)
            } else {
                sceGxmTextureInitLinear(&mut texture, to.cast(), RGBA8, width, height, 0)
            }
        };
        if r < 0 {
            eprintln!("vita: a texture of {width} × {height} not made ({r:#x})");
            self.pool.give(at, bytes);
            return None;
        }
        Some(Held {
            at,
            bytes,
            texture,
            used: self.frame,
        })
    }

    fn texture(&mut self, t: &Texture) -> Option<gxm::Texture> {
        if let Some(h) = self.textures.get_mut(&t.key) {
            h.used = self.frame;
            return Some(h.texture);
        }
        if t.rgba.is_empty() {
            // Given up since the game's side asked: it brings the pixels again with the next frame.
            return None;
        }
        // Its older versions (an animated texture's pictures before) are not drawn again.
        let old: Vec<_> = self
            .textures
            .keys()
            .filter(|k| k.0 == t.key.0 && k.1 != t.key.1)
            .copied()
            .collect();
        for k in old {
            if let Some(h) = self.textures.remove(&k) {
                note_texture(k, false);
                self.given.push((h.used, h.at, h.bytes));
            }
        }
        let h = self.upload(t.width, t.height, t.rgba.as_flattened())?;
        let out = h.texture;
        self.textures.insert(t.key, h);
        note_texture(t.key, true);
        Some(out)
    }

    // --- Drawing --------------------------------------------------------------------------

    /// Begin drawing on `on` (the target, or a buffer of the screen's).
    fn begin(&mut self, on: Option<usize>) -> bool {
        // SAFETY: the surfaces and the render targets live on; no scene is open.
        let r = unsafe {
            match on {
                None => sceGxmBeginScene(
                    self.context,
                    0,
                    self.surface.0,
                    null(),
                    null_mut(),
                    null_mut(),
                    &self.target.surface,
                    &self.depth,
                ),
                Some(k) => sceGxmBeginScene(
                    self.context,
                    0,
                    self.screen_target,
                    null(),
                    null_mut(),
                    self.screen[k].1,
                    &self.screen[k].0.surface,
                    null(),
                ),
            }
        };
        if r < 0 {
            eprintln!("vita: sceGxmBeginScene: {r:#x}");
        }
        r >= 0
    }

    fn end(&mut self, last: bool) {
        let done = Notification {
            address: self.done,
            value: self.frame as u32,
        };
        // SAFETY: the scene `begin` opened.
        unsafe {
            sceGxmEndScene(self.context, null(), if last { &done } else { null() });
        }
    }

    /// The GPU's first work of a kind, in the log on the memory card before it is handed over: a
    /// fault there can take the whole console down, and the log then has the last line.
    fn note(&mut self, what: &'static str) {
        if !self.noted.contains(&what) {
            self.noted.push(what);
            eprintln!("vita: the GPU: {what}");
            crate::vita::keep_log();
        }
    }

    fn state(&mut self, paint: Paint, blend: BlendInfo, depth: Option<(u32, bool)>, least: f32) {
        let program = self.fragment(paint, blend);
        let vertex = self.plain.0;
        let (func, write) = depth.map_or((DEPTH_ALWAYS, DEPTH_KEEP), |(f, w)| {
            (compare(f), if w { DEPTH_WRITE } else { DEPTH_KEEP })
        });
        self.note(match paint {
            Paint::Colored => "colours",
            Paint::Textured => "textures",
            Paint::Tested => "textures with holes",
        });
        let uniform = self.programs[&paint].uniform;
        // SAFETY: inside a scene, with programs of this patcher.
        unsafe {
            sceGxmSetVertexProgram(self.context, vertex);
            sceGxmSetFragmentProgram(self.context, program);
            sceGxmSetFrontDepthFunc(self.context, func);
            sceGxmSetFrontDepthWriteEnable(self.context, write);
            sceGxmSetCullMode(self.context, 0);
            if let Some(at) = uniform {
                let mut buffer = null_mut();
                if sceGxmReserveFragmentDefaultUniformBuffer(self.context, &mut buffer) >= 0 {
                    buffer.add(at as usize).write(least);
                }
            }
        }
    }

    fn bind(&mut self, unit: u32, t: &gxm::Texture) {
        // SAFETY: inside a scene; the library copies the texture's words.
        unsafe { sceGxmSetFragmentTexture(self.context, unit, t) };
    }

    /// `n` vertices of `size` bytes at `at`, triangles.
    fn triangles(&mut self, at: *const u8, size: usize, n: usize) {
        const MOST: usize = 63_000;
        let mut from = 0;
        while from < n {
            let now = (n - from).min(MOST);
            // SAFETY: the vertices lie in this frame's part of the buffer; the index list counts
            // to 65535.
            unsafe {
                sceGxmSetVertexStream(self.context, 0, at.add(from * size).cast());
                sceGxmDraw(self.context, 0, 0, self.index, now as u32);
            }
            from += now;
        }
    }

    /// A rectangle (x0, y0, x1, y1 of a surface `size` large) with colours at its left and right.
    fn rectangle(
        &mut self,
        size: (u32, u32),
        r: [f32; 4],
        uv: [f32; 4],
        depth: f32,
        colors: [[u8; 4]; 2],
    ) {
        let Some(p) = self.room::<Corner>(6) else {
            return;
        };
        let corner = |right: bool, low: bool| Corner {
            position: [
                (if right { r[2] } else { r[0] }) / size.0 as f32 * 2.0 - 1.0,
                1.0 - (if low { r[3] } else { r[1] }) / size.1 as f32 * 2.0,
                depth * 2.0 - 1.0,
                1.0,
            ],
            color: colors[usize::from(right)],
            uv: [
                if right { uv[2] } else { uv[0] },
                if low { uv[3] } else { uv[1] },
            ],
        };
        let c = [
            corner(false, false),
            corner(true, false),
            corner(false, true),
            corner(false, true),
            corner(true, false),
            corner(true, true),
        ];
        // SAFETY: room for six.
        unsafe { std::ptr::copy_nonoverlapping(c.as_ptr(), p, 6) };
        self.triangles(p.cast(), std::mem::size_of::<Corner>(), 6);
    }

    fn draw(&mut self, d: &Draw, size: (u32, u32), view: (u32, u32)) {
        if d.vertices.is_empty() && d.raw.is_empty() {
            return;
        }
        let look = Look::of(d);
        let texture = match (&d.textures[0], look.textured) {
            (Some(t), true) => match self.texture(t) {
                Some(g) => Some((t, g)),
                None => return,
            },
            _ => None,
        };
        let blend = blending(d.blend, d.target_alpha);
        let least = match d.alpha_test {
            Some((7, r)) => r,
            Some((5, r)) => r + 0.5 / 255.0,
            Some((6, 0.0)) => 0.5 / 255.0,
            _ => 0.0,
        };
        let least = if d.keyed {
            least.max(0.5 / 255.0)
        } else {
            least
        };
        let scaled = size != view;
        // Opaque 3D gets rims that close the gaps between meshes, as elsewhere.
        let mut rims = Vec::new();
        if d.blend.is_none() && d.depth.is_some_and(|(_, write)| write) {
            super::rims(&d.vertices, super::RIM, d.fill, &mut rims);
            push_back(&mut rims, (view.0 as f32 / size.0 as f32).min(1.0));
        }
        let mut inside = Vec::new();
        let vertices = match &texture {
            Some((t, _)) if t.bilinear && scaled && d.vertices.iter().any(boxed) => {
                let larger = size.0 as f32 / view.0 as f32;
                inside.extend_from_slice(&d.vertices);
                hold(&mut inside, (t.width, t.height), larger);
                hold(&mut rims, (t.width, t.height), larger);
                &inside
            }
            _ => &d.vertices,
        };
        let Some((t, mut g)) = texture else {
            self.state(Paint::Colored, blend, d.depth, 0.0);
            if !d.raw.is_empty() {
                self.given_corners(&d.raw, &look, view);
                return;
            }
            self.corners(vertices, &look, view);
            self.corners(&rims, &look, view);
            return;
        };
        // SAFETY: a texture set up; rows (no powers of two) are only clamped.
        unsafe {
            let mode = |clamp| if clamp { CLAMP } else { REPEAT };
            sceGxmTextureSetUAddrMode(&mut g, mode(t.clamp.0));
            sceGxmTextureSetVAddrMode(&mut g, mode(t.clamp.1));
        }
        if !look.texture_alpha {
            g.0[3] = g.0[3] & !(7 << 28) | 4 << 28;
        }
        let paint = if least > 0.0 {
            Paint::Tested
        } else {
            Paint::Textured
        };
        if !d.raw.is_empty() {
            let g = filtered(&g, t.bilinear);
            self.state(paint, blend, d.depth, least);
            self.bind(0, &g);
            self.given_corners(&d.raw, &look, view);
            return;
        }
        // Runs of triangles alike: texel for pixel on a larger target (the nearest texel; an
        // enlarged texture keeps its detail), or as the draw says.
        let near = |v: &[Vertex; 3]| !t.bilinear || (scaled && v[0].exact > 0.5 && d.enlarged <= 1);
        for part in [&vertices[..], &rims[..]] {
            let tris = part.as_chunks::<3>().0;
            for run in tris.chunk_by(|a, b| near(a) == near(b)) {
                let g = filtered(&g, !near(&run[0]));
                self.state(paint, blend, d.depth, least);
                self.bind(0, &g);
                self.corners(run.as_flattened(), &look, view);
            }
        }
    }

    fn corners(&mut self, v: &[Vertex], look: &Look, view: (u32, u32)) {
        let Some(p) = self.room::<Corner>(v.len()) else {
            return;
        };
        if v.is_empty() {
            return;
        }
        for (i, v) in v.iter().enumerate() {
            // SAFETY: room for as many.
            unsafe { p.add(i).write(look.corner(v, view)) };
        }
        self.triangles(p.cast(), std::mem::size_of::<Corner>(), v.len());
    }

    /// Vertices as the game gave them ([`Draw::raw`]): their places in the GPU's coordinates, their
    /// colours in its order, all else as it is.
    fn given_corners(&mut self, raw: &[u8], look: &Look, view: (u32, u32)) {
        let given = raw.as_chunks::<28>().0;
        let Some(to) = self.room::<Corner>(given.len()) else {
            return;
        };
        let (sx, sy) = (2.0 / view.0 as f32, 2.0 / view.1 as f32);
        let plain =
            look.color == Source::Diffuse && look.alpha == Source::Diffuse && look.bright == 1.0;
        for (i, v) in given.iter().enumerate() {
            let f = |k: usize| f32::from_le_bytes([v[k], v[k + 1], v[k + 2], v[k + 3]]);
            let rhw = f(12);
            let w = if rhw > 1e-9 { 1.0 / rhw } else { 1.0 };
            // (Half a pixel: `Look::corner`.)
            let x = (f(0) + 0.5) * sx - 1.0;
            let y = 1.0 - (f(4) + 0.5) * sy;
            let z = f(8).clamp(0.0, 1.0) * 2.0 - 1.0;
            let bgra = [v[16], v[17], v[18], v[19]];
            let c = Corner {
                position: [x * w, y * w, z * w, w],
                color: if plain {
                    [bgra[2], bgra[1], bgra[0], bgra[3]]
                } else {
                    look.color_of(bgra)
                },
                uv: [f(20), f(24)],
            };
            // SAFETY: room for as many.
            unsafe { to.add(i).write(c) };
        }
        self.triangles(to.cast(), std::mem::size_of::<Corner>(), given.len());
    }

    /// The target at `size`, its render target with it.
    fn make_target(&mut self, size: (u32, u32)) -> Result<(), String> {
        if self.target.size == size && !self.surface.0.is_null() {
            return Ok(());
        }
        // SAFETY: waited for the GPU: the render target is no longer used.
        unsafe {
            sceGxmFinish(self.context);
            if !self.surface.0.is_null() {
                sceGxmDestroyRenderTarget(self.surface.0);
            }
        }
        self.surface = (null_mut(), (0, 0));
        self.holds = false;
        self.front_holds = false;
        self.target.resize(size)?;
        self.front.resize(size)?;
        self.surface = (render_target(size, 8)?, size);
        Ok(())
    }

    /// Render `commands` over the target's pixels `rgba` and return the result.
    fn render(&mut self, width: u32, height: u32, rgba: &[u8], commands: &[Command]) -> Vec<u8> {
        let size = (width, height);
        if size.0 > LARGEST.0 || size.1 > LARGEST.1 {
            return rgba.to_vec();
        }
        self.batch(size, size, Some(rgba), commands);
        self.holds = false;
        self.pixels(false).unwrap_or_else(|| rgba.to_vec())
    }

    fn batch(
        &mut self,
        size: (u32, u32),
        view: (u32, u32),
        background: Option<&[u8]>,
        commands: &[Command],
    ) {
        if let Err(e) = self.make_target(size) {
            eprintln!("vita: {e}");
            return;
        }
        if let Some(b) = background {
            // SAFETY: waited for the GPU; the rows lie in the target's memory.
            unsafe {
                sceGxmFinish(self.context);
                for (y, row) in b.chunks_exact(4 * size.0 as usize).enumerate() {
                    std::ptr::copy_nonoverlapping(
                        row.as_ptr(),
                        self.target
                            .pixels
                            .add(y * stride(size.0) as usize)
                            .cast::<u8>(),
                        row.len(),
                    );
                }
            }
        }
        if !self.begin(None) {
            return;
        }
        for c in commands {
            match c {
                Command::Draw(d) => self.draw(d, size, view),
                Command::ClearDepth(z) => {
                    // A rectangle over all of it that writes nothing but depth (8: always).
                    let nothing = BlendInfo::default();
                    self.state(Paint::Colored, nothing, Some((8, true)), 0.0);
                    let all = [0.0, 0.0, size.0 as f32, size.1 as f32];
                    self.rectangle(size, all, [0.0; 4], *z, [[0; 4]; 2]);
                }
            }
        }
        self.end(false);
    }

    /// Draw `commands` on the target (uploading `background` first if given). Its colours keep
    /// their eight bits; what guest memory takes of them is rounded when it is read.
    fn draw_resident(
        &mut self,
        size: (u32, u32),
        view: (u32, u32),
        background: Option<&[u8]>,
        commands: &[Command],
    ) {
        if size.0 > LARGEST.0 || size.1 > LARGEST.1 {
            return;
        }
        self.batch(size, view, background, commands);
        self.holds = true;
    }

    /// After a flip: the margins black, as the HLE clears them in guest memory.
    fn clear_margins(&mut self, guest: &Guest) {
        if !self.holds || guest.margin == 0 || !self.begin(None) {
            return;
        }
        let size = self.target.size;
        let (w, h) = (size.0 as f32, size.1 as f32);
        let m = guest.margin as f32 * w / guest.width as f32;
        self.state(Paint::Colored, blending(None, true), None, 0.0);
        for r in [[0.0, 0.0, m, h], [w - m, 0.0, w, h]] {
            self.rectangle(size, r, [0.0; 4], 0.0, [[0, 0, 0, 255]; 2]);
        }
        self.end(false);
    }

    /// Wait until the GPU has done all that was handed to it.
    fn wait(&self) {
        // SAFETY: no scene is open.
        unsafe { sceGxmFinish(self.context) };
    }

    /// The target's pixels (or the front's), in rows.
    fn pixels(&mut self, front: bool) -> Option<Vec<u8>> {
        self.wait();
        let t = if front { &self.front } else { &self.target };
        let (w, h) = t.size;
        let mut out = vec![0u8; (4 * w * h) as usize];
        for (y, row) in out.chunks_exact_mut(4 * w as usize).enumerate() {
            // SAFETY: a row of the target's memory, which the GPU is done with.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    t.pixels.add(y * stride(w) as usize).cast::<u8>(),
                    row.as_mut_ptr(),
                    row.len(),
                );
            }
        }
        Some(out)
    }

    /// The target read back whole (RGBA8 at its size).
    fn read_target(&mut self) -> Option<Vec<u8>> {
        if self.holds {
            self.pixels(false)
        } else {
            None
        }
    }

    /// What guest memory holds of the target (or of the picture flipped to the front): RGBA8 at
    /// the guest's size, each pixel the one at its centre.
    fn read_guest(&mut self, guest: &Guest, front: bool) -> Option<Vec<u8>> {
        if !(if front { self.front_holds } else { self.holds }) {
            return None;
        }
        let (w, h) = self.target.size;
        let all = self.pixels(front)?;
        if (w, h) == (guest.width, guest.height) {
            return Some(all);
        }
        let from = all.as_chunks::<4>().0;
        let place = |i: u32, size: u32, of: u32| ((2 * i + 1) * size / (2 * of)).min(size - 1);
        let mut out = Vec::with_capacity((4 * guest.width * guest.height) as usize);
        for y in 0..guest.height {
            let row = place(y, h, guest.height) * w;
            for x in 0..guest.width {
                out.extend_from_slice(&from[(row + place(x, w, guest.width)) as usize]);
            }
        }
        Some(out)
    }

    /// At a flip: the target kept as the picture of the front surface (read on demand); the next
    /// frame goes on in the other one, over a copy.
    fn keep_front(&mut self) {
        if !self.holds {
            return;
        }
        std::mem::swap(&mut self.target, &mut self.front);
        self.front_holds = true;
        if !self.begin(None) {
            return;
        }
        let size = self.target.size;
        let from = filtered(&self.front.texture, false);
        self.state(Paint::Textured, blending(None, true), None, 0.0);
        self.bind(0, &from);
        let all = [0.0, 0.0, size.0 as f32, size.1 as f32];
        let right = size.0 as f32 / stride(size.0) as f32;
        self.rectangle(size, all, [0.0, 0.0, right, 1.0], 0.0, [[255; 4]; 2]);
        self.end(false);
    }

    /// The frame shown: the target enlarged to the screen (through `gamma`) with the `overlays`
    /// over it, handed to the display.
    fn present(&mut self, guest: &Guest, shade: [u8; 4], overlays: &[OverlayImage]) {
        if !self.holds {
            return;
        }
        let size = self.target.size;
        let source = Shot {
            texture: self.target.texture,
            texels: (stride(size.0), size.1),
            size,
            frame: size,
            at: (0, 0),
        };
        self.compose(&source, Some(guest), shade, overlays);
    }

    /// A video's picture shown.
    fn present_video(&mut self, v: Video, shade: [u8; 4], overlays: &[OverlayImage]) {
        let (w, h) = v.planes;
        let bytes = w * h * 3 / 2;
        let Some(at) = self.take(bytes) else {
            eprintln!("vita: no room for a video's picture");
            // (Whoever waits for the planes to be read is let go.)
            (v.write)(&mut vec![0; bytes as usize]);
            return;
        };
        let to = self.pool.at(at);
        // SAFETY: a piece of the pool's that is nobody else's until it is given back below.
        (v.write)(unsafe { std::slice::from_raw_parts_mut(to, bytes as usize) });
        self.given.push((self.frame, at, bytes));
        let mut texture = gxm::Texture::default();
        // SAFETY: the piece holds the planes.
        let r = unsafe { sceGxmTextureInitLinear(&mut texture, to.cast(), YUV420, w, h, 0) };
        if r < 0 {
            eprintln!("vita: a video's texture of {w} × {h} not made ({r:#x})");
            return;
        }
        // SAFETY: a texture set up; the context is this thread's.
        unsafe {
            sceGxmTextureSetUAddrMode(&mut texture, CLAMP);
            sceGxmTextureSetVAddrMode(&mut texture, CLAMP);
            sceGxmSetYuvProfile(self.context, 0, BT601);
        }
        self.note("a video");
        let source = Shot {
            texture,
            texels: v.planes,
            size: v.size,
            frame: v.frame,
            at: v.at,
        };
        self.compose(&source, None, shade, overlays);
    }

    /// `source` enlarged to the screen with the `overlays` over it, handed to the display. The game's
    /// own frames (`guest`) have their first pixels' edges filled.
    fn compose(
        &mut self,
        source: &Shot,
        guest: Option<&Guest>,
        shade: [u8; 4],
        overlays: &[OverlayImage],
    ) {
        // The overlays' pictures first: their memory may have to be waited for.
        let frame = self.frame;
        for o in overlays {
            if let Some(h) = self.images.get_mut(&o.key) {
                h.used = frame;
            } else if let Some(h) = self.upload(o.width, o.height, &o.premul) {
                self.images.insert(o.key, h);
            }
        }
        let given = &mut self.given;
        self.images.retain(|_, h| {
            let keep = frame - h.used < 120;
            if !keep {
                given.push((h.used, h.at, h.bytes));
            }
            keep
        });
        let last = self.now;
        self.now = (self.now + 1) % FRAMES;
        let k = self.now;
        let size = source.frame;
        let (px, py, pw, ph) = crate::vita::place(size.0, size.1);
        let (sx, sy) = (pw as f32 / size.0 as f32, ph as f32 / size.1 as f32);
        // A rectangle of the frame's pixels on the screen, and in the target's coordinates.
        let on = |x: f32, y: f32, w: f32, h: f32| {
            let (l, t) = (px as f32 + x * sx, py as f32 + y * sy);
            [l, t, l + w * sx, t + h * sy]
        };
        let (row, tall) = (source.texels.0 as f32, source.texels.1 as f32);
        let of =
            |x: f32, y: f32, w: f32, h: f32| [x / row, y / tall, (x + w) / row, (y + h) / tall];
        if self.begin(Some(k)) {
            let (w, h) = (size.0 as f32, size.1 as f32);
            let whole = blending(None, true);
            let picture = filtered(&source.texture, (pw, ph) != size);
            // What of the source is on the frame: its place there (it may reach over the edges).
            let (dx, dy) = (source.at.0 as f32, source.at.1 as f32);
            let (l, t) = (dx.max(0.0), dy.max(0.0));
            let (sw, sh) = (source.size.0 as f32, source.size.1 as f32);
            let (seen_w, seen_h) = ((dx + sw).min(w) - l, (dy + sh).min(h) - t);
            if (pw, ph) != SCREEN || (seen_w, seen_h) != (w, h) {
                self.state(Paint::Colored, whole, None, 0.0);
                let all = [0.0, 0.0, SCREEN.0 as f32, SCREEN.1 as f32];
                self.rectangle(SCREEN, all, [0.0; 4], 0.0, [[0, 0, 0, 255]; 2]);
            }
            let show = |r: &mut Drawer, blend, picture: &gxm::Texture| {
                r.state(Paint::Textured, blend, None, 0.0);
                r.bind(0, picture);
            };
            show(self, whole, &picture);
            let white = [shade; 2];
            let uv = of(l - dx, t - dy, seen_w, seen_h);
            self.rectangle(SCREEN, on(l, t, seen_w, seen_h), uv, 0.0, white);
            // What is drawn from the screen's edge on begins at the first pixel's centre: the
            // pixels before it (drawn larger) take their neighbours' colours.
            if let Some(guest) = guest.filter(|g| size != (g.width, g.height)) {
                let (ex, ey) = (
                    strip(size.0, guest.width, 1),
                    strip(size.1, guest.height, 1),
                );
                let (ex, ey) = (ex as f32, ey as f32);
                if ey > 0.0 {
                    let uv = of(0.0, ey + 0.5, w, 0.0);
                    self.rectangle(SCREEN, on(0.0, 0.0, w, ey), uv, 0.0, white);
                }
                if ex > 0.0 {
                    let uv = of(ex + 0.5, 0.0, 0.0, h);
                    self.rectangle(SCREEN, on(0.0, 0.0, ex, h), uv, 0.0, white);
                }
            }
            for o in overlays {
                let Some(image) = self.images.get(&o.key).map(|h| h.texture) else {
                    continue;
                };
                // The colours beside it, from the column at its left to the one at its right.
                if let Some([x0, x1, y0, y1, left, right]) = o.gradient.map(|g| g.map(|v| v as f32))
                {
                    let r = on(x0, y0, x1 - x0, y1 - y0);
                    show(self, whole, &picture);
                    self.rectangle(SCREEN, r, of(right + 0.5, y0, 0.0, y1 - y0), 0.0, white);
                    show(self, blending(Some((5, 6)), true), &picture);
                    let fade = [shade, [shade[0], shade[1], shade[2], 0]];
                    self.rectangle(SCREEN, r, of(left + 0.5, y0, 0.0, y1 - y0), 0.0, fade);
                }
                self.state(Paint::Textured, blending(Some((2, 6)), true), None, 0.0);
                let mut image = filtered(&image, (pw, ph) != size);
                // SAFETY: a texture set up.
                unsafe {
                    sceGxmTextureSetUAddrMode(&mut image, CLAMP);
                    sceGxmTextureSetVAddrMode(&mut image, CLAMP);
                }
                self.bind(0, &image);
                let r = on(o.x as f32, o.y as f32, o.width as f32, o.height as f32);
                // A picture in rows: its coordinates by the width it was given.
                self.rectangle(SCREEN, r, [0.0, 0.0, 1.0, 1.0], 0.0, [[255; 4]; 2]);
            }
            self.end(true);
            self.note("a frame");
        }
        if self.frame == 60 {
            self.note("60 frames");
        }
        let shown = Shown {
            pixels: self.screen[k].0.pixels.cast(),
        };
        // SAFETY: the buffers and their sync objects live for the program; the queue copies
        // `shown`.
        unsafe {
            sceGxmPadHeartbeat(&self.screen[k].0.surface, self.screen[k].1);
            sceGxmDisplayQueueAddEntry(
                self.screen[last].1,
                self.screen[k].1,
                (&raw const shown).cast(),
            );
        }
        *LAST.lock().expect("last frame") = Some((shown.pixels as usize, [px, py, pw, ph]));
        // The next frame's part of the vertices: once the GPU is past the frame it was for.
        self.frame += 1;
        self.filled = 0;
        self.full = false;
        if let Some(before) = self.frame.checked_sub(FRAMES as u64).filter(|&f| f > 0) {
            // SAFETY: the word the GPU writes, and a frame handed to it.
            unsafe {
                if u64::from(self.done.read_volatile()) < before {
                    sceGxmFinish(self.context);
                }
            }
        }
        self.collect();
    }
}

// --- The drawing's thread ------------------------------------------------------------------------

type Job = Box<dyn FnOnce(&mut Drawer) + Send>;

/// The drawing's work, in order.
struct Queue {
    jobs: std::collections::VecDeque<Job>,
    /// Frames to show among them (the one worked on included), and whether one is worked on.
    frames: usize,
    busy: bool,
}

static QUEUE: std::sync::Mutex<Queue> = std::sync::Mutex::new(Queue {
    jobs: std::collections::VecDeque::new(),
    frames: 0,
    busy: false,
});
/// Work came, work is done.
static CAME: std::sync::Condvar = std::sync::Condvar::new();
static DONE: std::sync::Condvar = std::sync::Condvar::new();

/// Wait until all the drawing's work is done.
fn settle() {
    let mut q = QUEUE.lock().expect("drawing");
    while q.busy || !q.jobs.is_empty() {
        q = DONE.wait(q).expect("drawing");
    }
}

/// Whether the library runs (the queue below is its).
static RUNS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Wait until every frame of the GPU's is on the screen: a frame of the processor's comes next.
pub(crate) fn all_shown() {
    if RUNS.load(std::sync::atomic::Ordering::Acquire) {
        settle();
        // SAFETY: a plain call; the library is initialised.
        unsafe { sceGxmDisplayQueueFinish() };
    }
}

fn work(mut drawer: Drawer) {
    loop {
        let job = {
            let mut q = QUEUE.lock().expect("drawing");
            loop {
                if let Some(j) = q.jobs.pop_front() {
                    q.busy = true;
                    break j;
                }
                q.busy = false;
                DONE.notify_all();
                q = CAME.wait(q).expect("drawing");
            }
        };
        job(&mut drawer);
    }
}

/// The renderer as the HLE layer sees it: what it is asked goes to a thread of the drawing's own, on
/// another of the Vita's cores, while the game makes its next frame; only what the game reads back is
/// waited for.
pub struct Renderer {
    /// The size of the target when it holds a picture, as it is once the work so far is done; whether
    /// the front's picture is kept.
    holds: Option<(u32, u32)>,
    front_holds: bool,
}

impl Renderer {
    /// The renderer, or `None` when it cannot be (`RC_RENDERER=soft` asks for none).
    pub fn new(soft: bool) -> Option<Renderer> {
        if soft {
            return None;
        }
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("draw".into())
            .stack_size(1 << 20)
            .spawn(move || {
                crate::vita::priority(4);
                match Drawer::start() {
                    Ok(d) => {
                        RUNS.store(true, std::sync::atomic::Ordering::Release);
                        let _ = tell.send(Ok(()));
                        work(d);
                    }
                    Err(e) => {
                        let _ = tell.send(Err(e));
                    }
                }
            })
            .ok()?;
        match told.recv() {
            Ok(Ok(())) => {
                // (The resolution chosen stays within this, too.)
                crate::render::set_max_texture(LARGEST.0);
                Some(Renderer {
                    holds: None,
                    front_holds: false,
                })
            }
            e => {
                eprintln!("vita: no GPU: {e:?}");
                None
            }
        }
    }

    fn later(&self, job: impl FnOnce(&mut Drawer) + Send + 'static) {
        let mut q = QUEUE.lock().expect("drawing");
        q.jobs.push_back(Box::new(job));
        CAME.notify_one();
    }

    /// Done now, after all before it.
    fn now<R: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Drawer) -> R + Send + 'static,
    ) -> Option<R> {
        let (tell, told) = std::sync::mpsc::channel();
        self.later(move |d| {
            let _ = tell.send(f(d));
        });
        told.recv().ok()
    }

    /// Render `commands` over the target's pixels `rgba` and return the result.
    pub fn render(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
        commands: Vec<Command>,
    ) -> Vec<u8> {
        self.holds = None;
        let from = rgba.to_vec();
        self.now(move |d| d.render(width, height, &from, &commands))
            .unwrap_or_else(|| rgba.to_vec())
    }

    /// Whether the target is `size` (it holds a picture to draw on).
    pub fn target_is(&self, size: (u32, u32)) -> bool {
        self.holds == Some(size)
    }

    /// Draw `commands` on the target (uploading `background` first if given). Its colours keep
    /// their eight bits; what guest memory takes of them is rounded when it is read.
    pub fn draw_resident(
        &mut self,
        size: (u32, u32),
        view: (u32, u32),
        _guest: &Guest,
        background: Option<Vec<u8>>,
        commands: Vec<Command>,
    ) {
        if size.0 > LARGEST.0 || size.1 > LARGEST.1 {
            return;
        }
        if self.holds != Some(size) {
            self.front_holds = false;
        }
        self.holds = Some(size);
        self.later(move |d| d.draw_resident(size, view, background.as_deref(), &commands));
    }

    /// After a flip: the margins black, as the HLE clears them in guest memory.
    pub fn clear_margins(&mut self, guest: &Guest) {
        let guest = *guest;
        self.later(move |d| d.clear_margins(&guest));
    }

    /// Drawn larger, before a new frame's first draws: elsewhere the target is brought down to
    /// what guest memory holds. Here it stays as sharp as it was drawn.
    pub fn reduce(&mut self, _guest: &Guest) {}

    /// Hand the work recorded to the GPU (each scene goes by itself).
    pub fn submit(&mut self) {}

    /// Wait until the GPU has done all that was handed to it.
    pub fn wait(&self) {
        self.now(|d| d.wait());
    }

    /// The target read back whole (RGBA8 at its size).
    pub fn read_target(&mut self) -> Option<Vec<u8>> {
        self.now(Drawer::read_target)?
    }

    /// What guest memory holds of the target (or of the picture flipped to the front).
    pub fn read_guest(&mut self, guest: &Guest, front: bool) -> Option<Vec<u8>> {
        if !(if front {
            self.front_holds
        } else {
            self.holds.is_some()
        }) {
            return None;
        }
        let guest = *guest;
        self.now(move |d| d.read_guest(&guest, front))?
    }

    /// At a flip: the target kept as the picture of the front surface.
    pub fn keep_front(&mut self) {
        if self.holds.is_some() {
            self.front_holds = true;
            self.later(Drawer::keep_front);
        }
    }

    /// The frame shown, when its turn comes: at most one waits behind the one being drawn.
    pub fn present(
        &mut self,
        guest: &Guest,
        gamma: Option<&[u16]>,
        overlays: &[OverlayImage],
        game: (u32, u32),
    ) -> Option<GpuPicture> {
        let size = self.holds?;
        let guest = *guest;
        let shade = brightness(gamma);
        let overlays = overlays.to_vec();
        Some(self.show(size, game, move |d| d.present(&guest, shade, &overlays)))
    }

    /// A video's picture shown, when its turn comes.
    pub fn present_video(
        &mut self,
        video: Video,
        gamma: Option<&[u16]>,
        overlays: Vec<OverlayImage>,
    ) -> GpuPicture {
        let shade = brightness(gamma);
        let size = video.frame;
        self.show(size, size, move |d| {
            d.present_video(video, shade, &overlays)
        })
    }

    fn show(
        &self,
        size: (u32, u32),
        game: (u32, u32),
        job: impl FnOnce(&mut Drawer) + Send + 'static,
    ) -> GpuPicture {
        {
            let mut q = QUEUE.lock().expect("drawing");
            while q.frames >= 2 {
                q = DONE.wait(q).expect("drawing");
            }
            q.frames += 1;
        }
        self.later(move |d| {
            job(d);
            QUEUE.lock().expect("drawing").frames -= 1;
            DONE.notify_all();
        });
        let (_, _, width, height) = crate::vita::place(size.0, size.1);
        GpuPicture {
            width,
            height,
            game,
        }
    }
}

/// The game's gamma ramp as a colour the frame is multiplied by: how bright it shows the
/// brightest of each channel (a curve would need a program that looks each colour up).
fn brightness(gamma: Option<&[u16]>) -> [u8; 4] {
    let mut c = [255; 4];
    if let Some(g) = gamma {
        for (k, c) in c.iter_mut().enumerate().take(3) {
            *c = (g[k * 256 + 255] >> 8) as u8;
        }
    }
    c
}

fn render_target(size: (u32, u32), scenes: u16) -> Result<*mut RenderTarget, String> {
    let params = RenderTargetParams {
        flags: 0,
        width: size.0 as u16,
        height: size.1 as u16,
        scenes_per_frame: scenes,
        multisample: 0,
        locations: 0,
        memory: -1,
    };
    let mut out = null_mut();
    // SAFETY: valid for the call.
    let r = unsafe { sceGxmCreateRenderTarget(&params, &mut out) };
    check(r, "sceGxmCreateRenderTarget")?;
    Ok(out)
}

/// The rims' depth pushed back, as a polygon offset of 2 and 16 does elsewhere: twice the steepest
/// change of depth over a pixel drawn (`pixel` of the game's), and a little.
fn push_back(rims: &mut [Vertex], pixel: f32) {
    for t in rims.as_chunks_mut::<3>().0 {
        let p = t.map(|v| v.pos);
        let (ax, ay, az) = (p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]);
        let (bx, by, bz) = (p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]);
        let area = ax * by - ay * bx;
        let slope = if area.abs() < 1e-6 {
            0.0
        } else {
            let (dx, dy) = ((az * by - bz * ay) / area, (bz * ax - az * bx) / area);
            dx.abs().max(dy.abs()) * pixel
        };
        for v in t {
            v.pos[2] = (v.pos[2] + 2.0 * slope + 16.0 / 8_388_608.0).min(1.0);
        }
    }
}

/// Whether a vertex's triangle takes only the texels of a rectangle (`Vertex::box0`).
fn boxed(v: &Vertex) -> bool {
    v.box0 != NO_BOX && v.box0[2] >= v.box0[0]
}

/// Triangles that cover a rectangle of a page's texels, drawn `scale` times larger, held inside
/// it: elsewhere each pixel's coordinates are kept half a texel in, so that filtering takes nothing
/// from the next piece; here the corners go in by what a pixel drawn at the edge lacks of that.
fn hold(vertices: &mut [Vertex], size: (u32, u32), scale: f32) {
    let sides = [size.0 as f32, size.1 as f32];
    for v in vertices.iter_mut().filter(|v| boxed(v) && v.exact < 0.5) {
        for (k, side) in sides.iter().enumerate() {
            let inset = 0.5 * (1.0 - 1.0 / scale.max(1.0)) / side;
            let (lo, hi) = (v.box0[k], v.box0[k + 2]);
            let mid = (lo + hi) * 0.5;
            v.uv0[k] = v.uv0[k].clamp((lo + inset).min(mid), (hi - inset).max(mid));
        }
    }
}

/// What a draw's stage comes down to: a colour the vertices give, and whether the texture and its
/// alpha are read.
struct Look {
    textured: bool,
    texture_alpha: bool,
    color: Source,
    alpha: Source,
    /// How many times brighter (Direct3D's "modulate 2×", "4×").
    bright: f32,
    factor: [f32; 4],
    specular: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Source {
    One,
    Diffuse,
    Factor,
}

impl Look {
    fn of(d: &Draw) -> Look {
        /// D3DTOP: disabled, the first argument, the second, their product (and brighter).
        fn stage(op: u32, a: u32, b: u32, first: bool) -> (bool, Source) {
            let source = |a: u32| match a & 15 {
                2 => (true, Source::One),
                3 => (false, Source::Factor),
                _ => (false, Source::Diffuse),
            };
            match op {
                1 if first => (false, Source::Diffuse),
                1 => (false, Source::Diffuse),
                2 => source(a),
                3 => source(b),
                _ => match (source(a), source(b)) {
                    ((true, _), (true, _)) => (true, Source::One),
                    ((true, _), (_, s)) | ((_, s), (true, _)) => (true, s),
                    ((_, s), _) => (false, s),
                },
            }
        }
        let has = d.textures[0].is_some();
        let Some(s) = d.stages.first() else {
            return Look {
                textured: false,
                texture_alpha: false,
                color: Source::Diffuse,
                alpha: Source::Diffuse,
                bright: 1.0,
                factor: d.factor,
                specular: d.specular_add,
            };
        };
        let (ct, color) = stage(s.cop, s.ca1, s.ca2, true);
        let (at, alpha) = stage(s.aop, s.aa1, s.aa2, false);
        Look {
            textured: has && (ct || at),
            texture_alpha: at,
            color,
            alpha,
            bright: match s.cop {
                5 => 2.0,
                6 => 4.0,
                _ => 1.0,
            },
            factor: d.factor,
            specular: d.specular_add,
        }
    }

    /// A vertex's colour for the shaders of the game's (`D3DCOLOR`, blue first).
    fn color_of(&self, bgra: [u8; 4]) -> [u8; 4] {
        let pick = |s: Source, k: usize| match s {
            Source::One => 1.0,
            Source::Diffuse => f32::from(bgra[[2, 1, 0, 3][k]]) / 255.0,
            Source::Factor => self.factor[k],
        };
        let byte = |f: f32| (f * 255.0 + 0.5) as u8;
        let c = [0, 1, 2].map(|k| byte(pick(self.color, k) * self.bright));
        [c[0], c[1], c[2], byte(pick(self.alpha, 3))]
    }

    fn corner(&self, v: &Vertex, view: (u32, u32)) -> Corner {
        let pick = |s: Source, k: usize| match s {
            Source::One => 1.0,
            Source::Diffuse => v.diffuse[k],
            Source::Factor => self.factor[k],
        };
        let byte = |f: f32| (f * 255.0 + 0.5) as u8;
        let mut color = [0; 4];
        for (k, c) in color.iter_mut().enumerate().take(3) {
            let mut f = pick(self.color, k) * self.bright;
            if self.specular && !self.textured {
                f += v.specular[k];
            }
            *c = byte(f);
        }
        color[3] = byte(pick(self.alpha, 3));
        // Direct3D 7 has its pixels' centres on whole coordinates: half a pixel to the GPU's.
        let x = (v.pos[0] + 0.5) / view.0 as f32 * 2.0 - 1.0;
        let y = 1.0 - (v.pos[1] + 0.5) / view.1 as f32 * 2.0;
        let z = v.pos[2].clamp(0.0, 1.0) * 2.0 - 1.0;
        let w = if v.pos[3] > 0.0 { 1.0 / v.pos[3] } else { 1.0 };
        // (No infinite corner: what the GPU makes of one is not known.)
        let mut position = [x * w, y * w, z * w, w];
        if position.iter().any(|p| !p.is_finite()) {
            position = [0.0, 0.0, 0.0, 1.0];
        }
        Corner {
            position,
            color,
            uv: v.uv0,
        }
    }
}
