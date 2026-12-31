// SPDX-License-Identifier: MIT
//! The Vita's graphics library (SceGxm) as far as the renderer uses it: its functions and
//! structures (VitaSDK's `psp2/gxm.h`), and the memory the GPU reaches.

use std::collections::BTreeMap;
use std::ffi::{c_char, c_void};
use std::ptr::null_mut;

/// An object of the library's, only ever pointed at.
macro_rules! opaque {
    ($($name:ident),*) => { $(#[repr(C)] pub struct $name { _p: [u8; 0] })* };
}
opaque!(
    Context,
    RenderTarget,
    SyncObject,
    Patcher,
    ProgramId,
    VertexProgram,
    FragmentProgram,
    Parameter
);

#[repr(C)]
pub struct InitializeParams {
    pub flags: u32,
    pub max_pending: u32,
    pub callback: extern "C" fn(*const c_void),
    pub callback_data_size: u32,
    pub parameter_buffer_size: u32,
}

#[repr(C)]
pub struct ContextParams {
    pub host: *mut c_void,
    pub host_size: u32,
    pub vdm: *mut c_void,
    pub vdm_size: u32,
    pub vertex: *mut c_void,
    pub vertex_size: u32,
    pub fragment: *mut c_void,
    pub fragment_size: u32,
    pub usse: *mut c_void,
    pub usse_size: u32,
    pub usse_offset: u32,
}

#[repr(C)]
pub struct RenderTargetParams {
    pub flags: u32,
    pub width: u16,
    pub height: u16,
    pub scenes_per_frame: u16,
    pub multisample: u16,
    pub locations: u32,
    pub memory: i32,
}

#[repr(C)]
pub struct PatcherParams {
    pub user: *mut c_void,
    pub host_alloc: extern "C" fn(*mut c_void, u32) -> *mut c_void,
    pub host_free: extern "C" fn(*mut c_void, *mut c_void),
    /// Allocation functions for the buffer, the vertex and the fragment programs: none, the
    /// memory given is used.
    pub buffer_calls: [usize; 2],
    pub buffer: *mut c_void,
    pub buffer_size: u32,
    pub vertex_calls: [usize; 2],
    pub vertex: *mut c_void,
    pub vertex_size: u32,
    pub vertex_offset: u32,
    pub fragment_calls: [usize; 2],
    pub fragment: *mut c_void,
    pub fragment_size: u32,
    pub fragment_offset: u32,
}

#[repr(C)]
pub struct Attribute {
    pub stream: u16,
    pub offset: u16,
    pub format: u8,
    pub components: u8,
    pub register: u16,
}

#[repr(C)]
pub struct Stream {
    pub stride: u16,
    pub index_source: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlendInfo {
    pub mask: u8,
    /// Colour function, alpha function (four bits each, the first lowest).
    pub funcs: u8,
    /// Colour source and destination factors, then alpha's.
    pub color: u8,
    pub alpha: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Texture(pub [u32; 4]);

#[repr(C, align(4))]
#[derive(Clone, Copy, Default)]
pub struct ColorSurface(pub [u32; 12]);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DepthSurface(pub [u32; 5]);

#[repr(C)]
pub struct Notification {
    pub address: *mut u32,
    pub value: u32,
}

pub const F32: u8 = 9;
pub const U8N: u8 = 4;
pub const RGBA8: u32 = 0x0C00_0000;
/// The same with its alpha read as 1 (`SCE_GXM_TEXTURE_FORMAT_X8U8U8U8_1BGR`).
pub const RGB1: u32 = 0x0C00_4000;
/// Three planes, the brightness and two colour differences at half its size (blue's first), read as
/// colours (`SCE_GXM_TEXTURE_FORMAT_YUV420P3_CSC0`), and the conversion a video's have: BT.601 with
/// the brightness from 16 to 235 (`SCE_GXM_YUV_PROFILE_BT601_STANDARD`).
pub const YUV420: u32 = 0x9100_0000;
pub const BT601: u32 = 0;
pub const POINT: u32 = 0;
pub const LINEAR: u32 = 1;
pub const REPEAT: u32 = 0;
pub const CLAMP: u32 = 2;
/// Depth in 32-bit floats, tiled; kept from scene to scene.
pub const DF32: u32 = 0x0004_4000;
pub const TILED: u32 = 0x0001_1000;
pub const FORCE_LOAD: u32 = 2;
pub const FORCE_STORE: u32 = 4;
pub const DEPTH_ALWAYS: u32 = 0x01C0_0000;
pub const DEPTH_WRITE: u32 = 0;
pub const DEPTH_KEEP: u32 = 0x0010_0000;

#[link(name = "SceGxm_stub")]
unsafe extern "C" {
    pub fn sceGxmInitialize(p: *const InitializeParams) -> i32;
    pub fn sceGxmMapMemory(base: *mut c_void, size: u32, attributes: u32) -> i32;
    pub fn sceGxmMapVertexUsseMemory(base: *mut c_void, size: u32, offset: *mut u32) -> i32;
    pub fn sceGxmMapFragmentUsseMemory(base: *mut c_void, size: u32, offset: *mut u32) -> i32;
    pub fn sceGxmDisplayQueueAddEntry(
        old: *mut SyncObject,
        new: *mut SyncObject,
        data: *const c_void,
    ) -> i32;
    /// Wait until every frame in the queue is shown.
    pub fn sceGxmDisplayQueueFinish() -> i32;
    pub fn sceGxmSetYuvProfile(c: *mut Context, index: u32, profile: u32) -> i32;
    pub fn sceGxmSyncObjectCreate(s: *mut *mut SyncObject) -> i32;
    pub fn sceGxmPadHeartbeat(s: *const ColorSurface, sync: *mut SyncObject) -> i32;
    pub fn sceGxmCreateContext(p: *const ContextParams, c: *mut *mut Context) -> i32;
    pub fn sceGxmCreateRenderTarget(p: *const RenderTargetParams, r: *mut *mut RenderTarget)
        -> i32;
    pub fn sceGxmDestroyRenderTarget(r: *mut RenderTarget) -> i32;
    pub fn sceGxmFinish(c: *mut Context);
    pub fn sceGxmGetNotificationRegion() -> *mut u32;
    pub fn sceGxmBeginScene(
        c: *mut Context,
        flags: u32,
        target: *const RenderTarget,
        region: *const c_void,
        vertex_sync: *mut SyncObject,
        fragment_sync: *mut SyncObject,
        color: *const ColorSurface,
        depth: *const DepthSurface,
    ) -> i32;
    pub fn sceGxmEndScene(
        c: *mut Context,
        vertex: *const Notification,
        fragment: *const Notification,
    ) -> i32;
    pub fn sceGxmSetVertexProgram(c: *mut Context, p: *const VertexProgram);
    pub fn sceGxmSetFragmentProgram(c: *mut Context, p: *const FragmentProgram);
    pub fn sceGxmReserveFragmentDefaultUniformBuffer(c: *mut Context, b: *mut *mut f32) -> i32;
    pub fn sceGxmSetVertexStream(c: *mut Context, stream: u32, data: *const c_void) -> i32;
    pub fn sceGxmSetFragmentTexture(c: *mut Context, unit: u32, t: *const Texture) -> i32;
    pub fn sceGxmDraw(c: *mut Context, kind: u32, format: u32, index: *const u16, n: u32) -> i32;
    pub fn sceGxmSetFrontDepthFunc(c: *mut Context, f: u32);
    pub fn sceGxmSetFrontDepthWriteEnable(c: *mut Context, e: u32);
    pub fn sceGxmSetCullMode(c: *mut Context, m: u32);
    pub fn sceGxmColorSurfaceInit(
        s: *mut ColorSurface,
        format: u32,
        kind: u32,
        scale: u32,
        register: u32,
        width: u32,
        height: u32,
        stride: u32,
        data: *mut c_void,
    ) -> i32;
    pub fn sceGxmDepthStencilSurfaceInit(
        s: *mut DepthSurface,
        format: u32,
        kind: u32,
        stride: u32,
        depth: *mut c_void,
        stencil: *mut c_void,
    ) -> i32;
    pub fn sceGxmDepthStencilSurfaceSetForceLoadMode(s: *mut DepthSurface, m: u32);
    pub fn sceGxmDepthStencilSurfaceSetForceStoreMode(s: *mut DepthSurface, m: u32);
    pub fn sceGxmProgramCheck(p: *const c_void) -> i32;
    pub fn sceGxmProgramFindParameterByName(p: *const c_void, n: *const c_char)
        -> *const Parameter;
    pub fn sceGxmProgramParameterGetResourceIndex(p: *const Parameter) -> u32;
    pub fn sceGxmShaderPatcherCreate(p: *const PatcherParams, out: *mut *mut Patcher) -> i32;
    pub fn sceGxmShaderPatcherRegisterProgram(
        p: *mut Patcher,
        program: *const c_void,
        id: *mut *mut ProgramId,
    ) -> i32;
    pub fn sceGxmShaderPatcherCreateVertexProgram(
        p: *mut Patcher,
        id: *mut ProgramId,
        attributes: *const Attribute,
        attribute_count: u32,
        streams: *const Stream,
        stream_count: u32,
        out: *mut *mut VertexProgram,
    ) -> i32;
    pub fn sceGxmShaderPatcherCreateFragmentProgram(
        p: *mut Patcher,
        id: *mut ProgramId,
        format: u32,
        multisample: u32,
        blend: *const BlendInfo,
        vertex: *const c_void,
        out: *mut *mut FragmentProgram,
    ) -> i32;
    pub fn sceGxmTextureInitSwizzled(
        t: *mut Texture,
        data: *const c_void,
        format: u32,
        width: u32,
        height: u32,
        mips: u32,
    ) -> i32;
    pub fn sceGxmTextureInitLinear(
        t: *mut Texture,
        data: *const c_void,
        format: u32,
        width: u32,
        height: u32,
        mips: u32,
    ) -> i32;
    pub fn sceGxmTextureSetMinFilter(t: *mut Texture, f: u32) -> i32;
    pub fn sceGxmTextureSetMagFilter(t: *mut Texture, f: u32) -> i32;
    pub fn sceGxmTextureSetUAddrMode(t: *mut Texture, m: u32) -> i32;
    pub fn sceGxmTextureSetVAddrMode(t: *mut Texture, m: u32) -> i32;
}

#[link(name = "SceSysmem_stub")]
unsafe extern "C" {
    fn sceKernelAllocMemBlock(
        name: *const c_char,
        kind: u32,
        size: u32,
        options: *mut c_void,
    ) -> i32;
    fn sceKernelGetMemBlockBase(uid: i32, base: *mut *mut c_void) -> i32;
}

/// `SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW`: the GPU's own memory (128 MiB, beside the program's),
/// in blocks of 256 KiB.
const CDRAM: u32 = 0x0940_8060;
/// `SCE_KERNEL_MEMBLOCK_TYPE_USER_RW_UNCACHE`: the program's, seen by the GPU as written.
const UNCACHED: u32 = 0x0C20_8060;

/// What a block of memory is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// Textures and surfaces, in the GPU's memory.
    Video,
    /// Vertices and the library's own buffers.
    Data,
    VertexCode,
    FragmentCode,
}

/// A new block of at least `size` bytes the GPU reaches, for as long as the program runs, and its
/// offset for code. An error names what failed.
pub fn block(size: u32, usage: Use) -> Result<(*mut u8, u32), String> {
    let (kind, granule) = match usage {
        Use::Video => (CDRAM, 256 << 10),
        _ => (UNCACHED, 4 << 10),
    };
    let size = size.div_ceil(granule) * granule;
    let mut base = null_mut();
    let mut offset = 0;
    // SAFETY: plain calls with out pointers; the block is mapped whole and never freed.
    let r = unsafe {
        let id = sceKernelAllocMemBlock(c"gpu".as_ptr(), kind, size, null_mut());
        if id < 0 {
            return Err(format!("{size} bytes of memory for the GPU ({id:#x})"));
        }
        sceKernelGetMemBlockBase(id, &mut base);
        match usage {
            Use::Video | Use::Data => sceGxmMapMemory(base, size, 3),
            Use::VertexCode => sceGxmMapVertexUsseMemory(base, size, &mut offset),
            Use::FragmentCode => sceGxmMapFragmentUsseMemory(base, size, &mut offset),
        }
    };
    if r < 0 {
        return Err(format!("mapping memory for the GPU ({r:#x})"));
    }
    Ok((base.cast(), offset))
}

/// The textures' memory: one block, cut as asked.
pub struct Pool {
    base: *mut u8,
    free: BTreeMap<u32, u32>,
}

/// Textures begin at multiples of 16 bytes; 256 keeps the pieces few.
const PIECE: u32 = 256;

impl Pool {
    pub fn new(size: u32) -> Result<Pool, String> {
        Ok(Pool {
            base: block(size, Use::Video)?.0,
            free: BTreeMap::from([(0, size)]),
        })
    }

    /// `size` bytes: their offset, `None` when there is no such piece.
    pub fn take(&mut self, size: u32) -> Option<u32> {
        let size = size.div_ceil(PIECE) * PIECE;
        let (&at, &have) = self.free.iter().find(|(_, &n)| n >= size)?;
        self.free.remove(&at);
        if have > size {
            self.free.insert(at + size, have - size);
        }
        Some(at)
    }

    pub fn give(&mut self, at: u32, size: u32) {
        let (mut at, mut size) = (at, size.div_ceil(PIECE) * PIECE);
        if let Some(next) = self.free.remove(&(at + size)) {
            size += next;
        }
        if let Some((&before, &n)) = self.free.range(..at).next_back() {
            if before + n == at {
                at = before;
                size += n;
            }
        }
        self.free.insert(at, size);
    }

    pub fn at(&self, offset: u32) -> *mut u8 {
        // SAFETY: an offset `take` gave, inside the block.
        unsafe { self.base.add(offset as usize) }
    }
}
