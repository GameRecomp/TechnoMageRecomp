// SPDX-License-Identifier: MIT
//! The Vita's screen for frames made by the processor (the software renderer, the videos): 960 ×
//! 544 pixels, two buffers in the GPU's memory, the frame enlarged to the screen's height with its
//! proportions kept.

use std::ffi::{c_char, c_void};

/// The screen's size.
pub const SIZE: (u32, u32) = (960, 544);

/// `SceDisplayFrameBuf`.
#[repr(C)]
struct FrameBuf {
    size: u32,
    base: *mut c_void,
    pitch: u32,
    format: u32,
    width: u32,
    height: u32,
}

#[link(name = "SceDisplay_stub")]
unsafe extern "C" {
    fn sceDisplaySetFrameBuf(frame: *const FrameBuf, sync: i32) -> i32;
    fn sceDisplayWaitSetFrameBuf() -> i32;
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

/// `SCE_KERNEL_MEMBLOCK_TYPE_USER_CDRAM_RW`: the GPU's memory, in blocks of 256 KiB.
const CDRAM: u32 = 0x0940_8060;
const CDRAM_GRANULE: u32 = 256 << 10;

/// Two screens' pixels (ABGR, 8 bits each).
fn buffers() -> Option<[*mut u32; 2]> {
    let one = (SIZE.0 * SIZE.1 * 4).div_ceil(CDRAM_GRANULE) * CDRAM_GRANULE;
    let mut base = std::ptr::null_mut();
    // SAFETY: a new block of memory, kept for the program; new blocks are zeros (black).
    let r = unsafe {
        let id = sceKernelAllocMemBlock(c"screen".as_ptr(), CDRAM, 2 * one, std::ptr::null_mut());
        if id < 0 {
            id
        } else {
            sceKernelGetMemBlockBase(id, &mut base)
        }
    };
    if r < 0 || base.is_null() {
        eprintln!("vita: no memory for the screen ({r:#x})");
        return None;
    }
    let first = base.cast::<u32>();
    // SAFETY: inside the block, which holds two of them.
    Some([first, unsafe { first.add(one as usize / 4) }])
}

/// The place of a `w` × `h` picture on the screen: x, y, width, height.
pub(crate) fn place(w: u32, h: u32) -> (u32, u32, u32, u32) {
    let (sw, sh) = SIZE;
    let (dw, dh) = if w * sh > h * sw {
        (sw, h * sw / w)
    } else {
        (w * sh / h, sh)
    };
    ((sw - dw) / 2, (sh - dh) / 2, dw, dh)
}

/// The frame's pixels on the screen's `out` (nearest neighbour; the sides stay black).
fn draw(f: &crate::Frame, out: &mut [u32]) {
    let (x, y, w, h) = place(f.width, f.height);
    let src = f.rgba.as_chunks::<4>().0;
    let columns: Vec<u32> = (0..w).map(|i| (2 * i + 1) * f.width / (2 * w)).collect();
    let stride = SIZE.0 as usize;
    for (row, line) in out.chunks_exact_mut(stride).enumerate() {
        let row = row as u32;
        if row < y || row >= y + h {
            line.fill(0xff00_0000);
            continue;
        }
        let from = ((2 * (row - y) + 1) * f.height / (2 * h) * f.width) as usize;
        let from = &src[from..from + f.width as usize];
        let (left, rest) = line.split_at_mut(x as usize);
        let (middle, right) = rest.split_at_mut(w as usize);
        left.fill(0xff00_0000);
        right.fill(0xff00_0000);
        for (o, &c) in middle.iter_mut().zip(&columns) {
            *o = u32::from_le_bytes(from[c as usize]) | 0xff00_0000;
        }
    }
}

/// Show the pixels at `base` (a screen's, for as long as the program runs) from the display's next
/// picture on, and wait for it: what was shown before is free again.
pub(crate) fn show(base: *mut c_void) {
    let frame = FrameBuf {
        size: std::mem::size_of::<FrameBuf>() as u32,
        base,
        pitch: SIZE.0,
        format: 0,
        width: SIZE.0,
        height: SIZE.1,
    };
    // SAFETY: the caller's pixels; shown from the next picture on (sync 1).
    unsafe {
        sceDisplaySetFrameBuf(&frame, 1);
        sceDisplayWaitSetFrameBuf();
    }
}

/// Show the game's frames as they come, for as long as the program runs.
pub fn run() -> ! {
    let Some(buffers) = buffers() else {
        loop {
            std::thread::park();
        }
    };
    let (mut shown, mut next) = (0, 0);
    loop {
        if !crate::wait_for_frame(shown, std::time::Duration::from_secs(1)) {
            continue;
        }
        let f = crate::latest_frame();
        shown = f.number;
        if f.width == 0 || f.height == 0 || f.rgba.len() < (4 * f.width * f.height) as usize {
            continue;
        }
        let pixels = buffers[next];
        // SAFETY: a buffer the screen does not show now (the other one was set, and waited for).
        draw(&f, unsafe {
            std::slice::from_raw_parts_mut(pixels, (SIZE.0 * SIZE.1) as usize)
        });
        show(pixels.cast());
        next ^= 1;
    }
}
