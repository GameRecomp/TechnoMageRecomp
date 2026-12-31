// SPDX-License-Identifier: MIT
//! The PlayStation Vita (homebrew; Rust's `armv7-sony-vita-newlibeabihf` with VitaSDK's newlib and
//! system libraries), all of it here: the program's folder and log, the game's thread, the picture
//! ([`screen`]), the buttons and the touch screens ([`pad`]) and the sound ([`audio`]). No Bevy and
//! no wgpu, whose least is OpenGL ES 3: the Vita's GPU has no more than OpenGL ES 2's features.
//!
//! `ux0:data/TechnoMageRecomp` on the memory card holds the settings, the saves, `log.txt`,
//! `env.txt` (the `RC_` options, a `NAME=value` a line) and the game's files (`game/`), unless they are
//! in the package.

mod audio;
mod condition;
#[cfg(feature = "gpu")]
pub(crate) mod gxm;
mod pad;
mod screen;
#[cfg(feature = "gpu")]
pub(crate) mod shaders;

pub(crate) use screen::{place, show, SIZE as SCREEN};

use std::ffi::c_void;
use std::path::PathBuf;

/// The program's folder: settings, saves, `log.txt`, and the game's files in `game/`.
pub fn data_dir() -> PathBuf {
    PathBuf::from("ux0:data/TechnoMageRecomp")
}

/// Where the game's files are (`game/` in it): in [`data_dir`], or in the package itself when it was
/// built with them (`tools/build-vita --game`).
pub fn files_dir() -> PathBuf {
    let dir = data_dir();
    let there = std::fs::read_dir(dir.join("game")).is_ok_and(|mut d| d.next().is_some());
    if there {
        dir
    } else {
        PathBuf::from("app0:data")
    }
}

/// First in `main`, while no other thread runs: the log, the options, the processor's clock.
pub fn start() {
    condition::keep();
    log_to_file();
    env_from_file();
    full_speed();
}

/// Started from the LiveArea, stderr goes nowhere: it goes to `log.txt` in [`data_dir`].
/// newlib here has no `dup2` (and hands out descriptors from 3 up), so descriptor 2's entry in
/// its table is pointed at the file's; neither is ever closed.
fn log_to_file() {
    use std::os::fd::IntoRawFd;
    unsafe extern "C" {
        /// newlib's descriptor table (VitaSDK's `io.c`): a descriptor's entry, or null.
        static mut __vita_fdmap: [*mut c_void; 256];
    }
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let Ok(f) = std::fs::File::create(dir.join("log.txt")) else {
        return;
    };
    let fd = f.into_raw_fd() as usize;
    // SAFETY: called before any other thread uses the table; `fd` is an open descriptor below
    // 256 (newlib's limit), and its entry stays valid as it is never closed.
    unsafe {
        let map = &raw mut __vita_fdmap;
        if fd < 256 && !(*map)[fd].is_null() {
            (*map)[1] = (*map)[fd];
            (*map)[2] = (*map)[fd];
        }
    }
}

/// What the log has so far, onto the memory card for good (it survives the console going off).
#[cfg(feature = "gpu")]
pub(crate) fn keep_log() {
    #[link(name = "SceIofilemgr_stub")]
    unsafe extern "C" {
        fn sceIoSync(device: *const std::ffi::c_char, unknown: u32) -> i32;
    }
    // SAFETY: a plain call with a C string.
    unsafe { sceIoSync(c"ux0:".as_ptr(), 0) };
}

/// The options where there is no environment to set them in: `env.txt` in [`data_dir`], a
/// `NAME=value` a line (`#` starts a comment).
fn env_from_file() {
    let Ok(text) = std::fs::read_to_string(data_dir().join("env.txt")) else {
        return;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            std::env::set_var(k.trim(), v.trim());
        }
    }
}

/// The clocks homebrew may ask for: the processor at 444 MHz, the buses and the GPU at 222 MHz
/// (a program starts at 333 and 111 MHz).
fn full_speed() {
    #[link(name = "ScePower_stub")]
    unsafe extern "C" {
        fn scePowerSetArmClockFrequency(mhz: i32) -> i32;
        fn scePowerSetBusClockFrequency(mhz: i32) -> i32;
        fn scePowerSetGpuClockFrequency(mhz: i32) -> i32;
        fn scePowerSetGpuXbarClockFrequency(mhz: i32) -> i32;
        fn scePowerGetArmClockFrequency() -> i32;
    }
    // SAFETY: plain calls.
    let mhz = unsafe {
        scePowerSetArmClockFrequency(444);
        scePowerSetBusClockFrequency(222);
        scePowerSetGpuClockFrequency(222);
        scePowerSetGpuXbarClockFrequency(166);
        scePowerGetArmClockFrequency()
    };
    eprintln!("vita: the processor at {mhz} MHz");
}

/// The calling thread's priority, `below` steps lower than a program's threads start with
/// (negative: higher). The Vita's scheduler leaves a core to the thread of the highest priority
/// until it waits, and the game polls its clock in loops that never wait: its thread runs below
/// the picture's, the buttons' and the sound's.
pub(crate) fn priority(below: i32) {
    #[link(name = "SceKernelThreadMgr_stub")]
    unsafe extern "C" {
        fn sceKernelChangeThreadPriority(thid: i32, priority: i32) -> i32;
        fn sceKernelChangeThreadCpuAffinityMask(thid: i32, mask: i32) -> i32;
    }
    /// The process's default user priority (`SCE_KERNEL_DEFAULT_PRIORITY_USER`, relative);
    /// larger numbers are lower priorities.
    const DEFAULT: i32 = 0x1000_0100;
    // SAFETY: a plain call on the calling thread (0).
    // It may run on any of the three cores a program has (`SCE_KERNEL_CPU_MASK_USER_ALL`).
    let r = unsafe {
        sceKernelChangeThreadCpuAffinityMask(0, 0x7_0000);
        sceKernelChangeThreadPriority(0, DEFAULT + below)
    };
    if r < 0 {
        eprintln!("vita: a thread's priority not set ({r:#x})");
    }
}

/// A thread beside the game's, below the picture's and above the game's own: what it does is waited for.
pub fn helper(name: &str, f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name(name.into())
        .stack_size(256 << 10)
        .spawn(move || {
            priority(2);
            f();
        })
        .expect("a helper's thread");
}

/// The console's system language as a tag.
pub fn system_language() -> Option<String> {
    #[repr(C)]
    struct Param([u32; 16]);
    #[link(name = "SceAppUtil_stub")]
    unsafe extern "C" {
        fn sceAppUtilInit(init: *const Param, boot: *mut Param) -> i32;
        fn sceAppUtilSystemParamGetInt(id: u32, value: *mut i32) -> i32;
    }
    /// `SCE_SYSTEM_PARAM_ID_LANG`, and its values in order.
    const LANGUAGE: u32 = 1;
    const TAGS: [&str; 20] = [
        "ja", "en-US", "fr", "es", "de", "it", "nl", "pt-PT", "ru", "ko", "zh-Hant", "zh-Hans",
        "fi", "sv", "da", "nb", "pl", "pt-BR", "en-GB", "tr",
    ];
    let mut value = -1;
    // SAFETY: zeroed parameters larger than the system's (32 and 64 bytes) and an out pointer. A
    // second initialisation only fails.
    let r = unsafe {
        sceAppUtilInit(&Param([0; 16]), &mut Param([0; 16]));
        sceAppUtilSystemParamGetInt(LANGUAGE, &mut value)
    };
    (r >= 0)
        .then(|| {
            TAGS.get(usize::try_from(value).ok()?)
                .map(|t| (*t).to_string())
        })
        .flatten()
}

/// The program: `game` (which does not return) on a thread of its own with the sound, the buttons and the picture beside
/// it (this thread's, until the game ends).
pub fn run(game: impl FnOnce() + Send + 'static) -> ! {
    crate::render::set_output(screen::SIZE.0, screen::SIZE.1);
    // The renderer's helpers: the Vita gives a program three of its four cores.
    std::env::set_var("RAYON_NUM_THREADS", "3");
    audio::start();
    std::thread::Builder::new()
        .name("game".into())
        .stack_size(8 << 20)
        .spawn(move || {
            priority(8);
            game();
        })
        .expect("the game's thread");
    std::thread::Builder::new()
        .name("pad".into())
        .spawn(|| {
            priority(-16);
            pad::run();
        })
        .expect("the buttons' thread");
    screen::run()
}
