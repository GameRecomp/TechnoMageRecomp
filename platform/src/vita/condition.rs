// SPDX-License-Identifier: MIT
//! Condition variables for the whole program (`std::sync::Condvar`, thread parking, rayon's
//! workers): the C library's functions, in the place of the ones VitaSDK's pthread library has.
//! Those lose wake-ups: two threads handing a turn to each other stood still after some hundred
//! to some thousand turns (docs/RESEARCH.md, "The PlayStation Vita"), and the game's threads run by
//! such turns.
//!
//! Each thread that waits has a semaphore of the kernel's, which stands in the condition's list; a
//! wake-up takes it off the list and signals it, so it cannot go to anyone else nor come too early.

use std::cell::UnsafeCell;
use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};

#[link(name = "SceKernelThreadMgr_stub")]
unsafe extern "C" {
    fn sceKernelCreateSema(
        name: *const c_char,
        attributes: u32,
        first: i32,
        most: i32,
        options: *const c_void,
    ) -> i32;
    fn sceKernelDeleteSema(id: i32) -> i32;
    fn sceKernelSignalSema(id: i32, count: i32) -> i32;
    fn sceKernelWaitSema(id: i32, count: i32, microseconds: *mut u32) -> i32;
    fn sceKernelDelayThread(microseconds: u32) -> i32;
}
unsafe extern "C" {
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
}

/// newlib's `ETIMEDOUT`.
const TIMED_OUT: c_int = 116;

/// A `pthread_cond_t` holds a pointer to one of these.
#[derive(Default)]
struct Condition {
    /// How many wait: nobody to wake is told without the lock.
    waiting: AtomicU32,
    locked: AtomicBool,
    semaphores: UnsafeCell<Vec<i32>>,
}

impl Condition {
    /// `f` with the list of those waiting (held for a few instructions only).
    fn list<R>(&self, f: impl FnOnce(&mut Vec<i32>) -> R) -> R {
        while self.locked.swap(true, SeqCst) {
            // Asleep, not turning: the holder may be a thread of a lower priority.
            // SAFETY: a plain call.
            unsafe { sceKernelDelayThread(10) };
        }
        // SAFETY: the lock is held.
        let r = f(unsafe { &mut *self.semaphores.get() });
        self.locked.store(false, SeqCst);
        r
    }

    fn wake(&self, most: usize) {
        if self.waiting.load(SeqCst) == 0 {
            return;
        }
        self.list(|l| {
            // Those that have waited longest first.
            for id in l.drain(..most.min(l.len())) {
                // SAFETY: the semaphore of a thread that waits for this.
                unsafe { sceKernelSignalSema(id, 1) };
            }
        });
    }
}

/// A thread's own semaphore.
struct Semaphore(i32);

impl Semaphore {
    fn new() -> Semaphore {
        // SAFETY: a plain call.
        let id = unsafe { sceKernelCreateSema(c"condition".as_ptr(), 0, 0, 1, std::ptr::null()) };
        assert!(id >= 0, "a semaphore ({id:#x})");
        Semaphore(id)
    }
}

impl Drop for Semaphore {
    fn drop(&mut self) {
        // SAFETY: nobody waits for it: it is the ending thread's.
        unsafe { sceKernelDeleteSema(self.0) };
    }
}

thread_local! {
    static OWN: Semaphore = Semaphore::new();
}

/// # Safety
/// `cond` and `mutex` are an initialised pair, the mutex held by the caller.
unsafe fn wait(cond: *mut *const Condition, mutex: *mut c_void, mut left: Option<u32>) -> c_int {
    // SAFETY: as promised.
    let c = unsafe { &**cond };
    // (A thread that ends has none left: one for this time.)
    let mut spare = None;
    let id = OWN
        .try_with(|s| s.0)
        .unwrap_or_else(|_| spare.insert(Semaphore::new()).0);
    c.waiting.fetch_add(1, SeqCst);
    c.list(|l| l.push(id));
    // SAFETY: held by the caller, as promised; the semaphore is this thread's.
    let r = unsafe {
        pthread_mutex_unlock(mutex);
        sceKernelWaitSema(
            id,
            1,
            left.as_mut()
                .map_or(std::ptr::null_mut(), std::ptr::from_mut),
        )
    };
    let mut result = 0;
    if r < 0 {
        // The time is over. Woken at the same moment, the signal is on its way: it is taken, or it
        // would end this thread's next wait.
        let still = c.list(|l| {
            let at = l.iter().position(|&s| s == id);
            at.map(|i| l.remove(i)).is_some()
        });
        if still {
            result = TIMED_OUT;
        } else {
            // SAFETY: as above.
            unsafe { sceKernelWaitSema(id, 1, std::ptr::null_mut()) };
        }
    }
    c.waiting.fetch_sub(1, SeqCst);
    // SAFETY: as above.
    unsafe { pthread_mutex_lock(mutex) };
    result
}

/// # Safety
/// The C library's contract. (The clock asked for is the monotonic one, `std`'s; nothing else in
/// the program makes condition variables.)
#[no_mangle]
unsafe extern "C" fn pthread_cond_init(cond: *mut *const Condition, _: *const c_void) -> c_int {
    // SAFETY: memory for a `pthread_cond_t`, a pointer.
    unsafe { cond.write(Box::into_raw(Box::default())) };
    0
}

/// # Safety
/// The C library's contract: nobody waits any more.
#[no_mangle]
unsafe extern "C" fn pthread_cond_destroy(cond: *mut *const Condition) -> c_int {
    // SAFETY: made by `pthread_cond_init`.
    drop(unsafe { Box::from_raw((*cond).cast_mut()) });
    0
}

/// # Safety
/// The C library's contract.
#[no_mangle]
unsafe extern "C" fn pthread_cond_signal(cond: *mut *const Condition) -> c_int {
    // SAFETY: made by `pthread_cond_init`.
    unsafe { &**cond }.wake(1);
    0
}

/// # Safety
/// The C library's contract.
#[no_mangle]
unsafe extern "C" fn pthread_cond_broadcast(cond: *mut *const Condition) -> c_int {
    // SAFETY: made by `pthread_cond_init`.
    unsafe { &**cond }.wake(usize::MAX);
    0
}

/// # Safety
/// The C library's contract.
#[no_mangle]
unsafe extern "C" fn pthread_cond_wait(cond: *mut *const Condition, mutex: *mut c_void) -> c_int {
    // SAFETY: passed on.
    unsafe { wait(cond, mutex, None) }
}

/// # Safety
/// The C library's contract; `until` is a moment of the monotonic clock.
#[no_mangle]
unsafe extern "C" fn pthread_cond_timedwait(
    cond: *mut *const Condition,
    mutex: *mut c_void,
    until: *const libc::timespec,
) -> c_int {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: an out pointer; `until` is valid as promised.
    let until = unsafe {
        libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now);
        &*until
    };
    let micros =
        |t: &libc::timespec| i128::from(t.tv_sec) * 1_000_000 + i128::from(t.tv_nsec) / 1000;
    // Longer than the kernel counts: woken for nothing in between, which every wait allows for.
    const MOST: i128 = 1 << 31;
    let left = micros(until) - micros(&now);
    // SAFETY: passed on.
    let r = unsafe { wait(cond, mutex, Some(left.clamp(1, MOST) as u32)) };
    if left > MOST {
        0
    } else {
        r
    }
}

/// Names the functions above, so that the linker takes them before it looks into the library.
pub fn keep() {
    std::hint::black_box([
        pthread_cond_init as *const (),
        pthread_cond_destroy as *const (),
        pthread_cond_signal as *const (),
        pthread_cond_broadcast as *const (),
        pthread_cond_wait as *const (),
        pthread_cond_timedwait as *const (),
    ]);
}
