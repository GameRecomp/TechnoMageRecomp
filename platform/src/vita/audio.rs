// SPDX-License-Identifier: MIT
//! The sound on the Vita: the platform's mixer (stereo at [`crate::audio::RATE`]) through a port
//! of the system's for background music, which takes that rate as it is.

use std::ffi::c_void;

#[link(name = "SceAudio_stub")]
unsafe extern "C" {
    fn sceAudioOutOpenPort(kind: i32, len: i32, freq: i32, mode: i32) -> i32;
    fn sceAudioOutOutput(port: i32, buf: *const c_void) -> i32;
}

/// `SCE_AUDIO_OUT_PORT_TYPE_BGM`: the kind of port that takes other rates than 48 kHz.
const BGM: i32 = 1;
const STEREO: i32 = 1;
/// Frames handed over at a time (23 ms; a multiple of 64).
const FRAMES: usize = 1024;

pub fn start() {
    std::thread::Builder::new()
        .name("audio".into())
        .spawn(run)
        .expect("the audio thread");
}

fn run() {
    super::priority(-32);
    // SAFETY: a plain call.
    let port =
        unsafe { sceAudioOutOpenPort(BGM, FRAMES as i32, crate::audio::RATE as i32, STEREO) };
    if port < 0 {
        eprintln!("vita: no sound ({port:#x})");
        return;
    }
    let mut mixed = vec![0f32; 2 * FRAMES];
    // The system plays from the buffer handed over while the next is filled.
    let mut out = [vec![0i16; 2 * FRAMES], vec![0i16; 2 * FRAMES]];
    for k in (0..2).cycle() {
        crate::audio::mix(&mut mixed);
        for (o, s) in out[k].iter_mut().zip(&mixed) {
            *o = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        }
        // SAFETY: FRAMES stereo frames of 16 bits, untouched until the next call returns; it
        // waits until the buffer before is played.
        unsafe { sceAudioOutOutput(port, out[k].as_ptr().cast()) };
    }
}
