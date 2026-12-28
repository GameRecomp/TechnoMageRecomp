// SPDX-License-Identifier: MIT
//! The desktop program: the shell (`lib.rs`) run from the command line.
//!
//! On Windows a window program (no console window of its own when started from Explorer); from
//! a command prompt it writes to that prompt's console (`rc_platform::windows::attach_console`).
#![cfg_attr(windows, windows_subsystem = "windows")]

/// The PlayStation Vita: how much memory newlib's `malloc` takes for the program at its start (the
/// guest's 128 MiB among it), and the main thread's stack.
#[cfg(target_os = "vita")]
#[no_mangle]
#[used]
#[allow(non_upper_case_globals)]
static _newlib_heap_size_user: u32 = 288 << 20;
#[cfg(target_os = "vita")]
#[no_mangle]
#[used]
#[allow(non_upper_case_globals)]
static sceUserMainThreadStackSize: u32 = 1 << 20;

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    rc_platform::windows::attach_console();
    technomage::main()
}
