// SPDX-License-Identifier: MIT
//! Lifted code as native machine code from the converter (`rc-emit-native`, Cranelift): a blob
//! with the functions, their table, trap messages and module names, which is copied into
//! executable memory and entered through the dispatcher. The code reaches the runtime through
//! `Cpu::helpers`, a table of C-ABI functions in the order `rc-emit-native`'s `helper` module
//! numbers them. As the sister projects' `native.c` (blob format 2).

use crate::cpu::{Cpu, EAX, EBX, ECX, EDX};
use crate::dispatch;
use crate::mem::Mem;
use crate::x87;
use std::sync::Mutex;

/// A function of native code: the platform's C calling convention, the CPU state's address.
pub type NativeFn = unsafe extern "C" fn(*mut Cpu);

/// The target this runtime runs native code for, as the blob numbers them.
pub fn host_target() -> u32 {
    if cfg!(target_family = "wasm") {
        5
    } else if cfg!(all(target_arch = "x86_64", windows)) {
        2
    } else if cfg!(target_arch = "x86_64") {
        1
    } else if cfg!(all(target_arch = "aarch64", target_vendor = "apple")) {
        3
    } else if cfg!(all(target_arch = "aarch64", windows)) {
        6
    } else if cfg!(target_arch = "aarch64") {
        4
    } else if cfg!(all(target_arch = "arm", target_os = "vita")) {
        8
    } else {
        0
    }
}

/// The target's name in package file names (`data/code-<target>-<exe>.bin`).
pub fn target_name() -> Option<&'static str> {
    match host_target() {
        1 => Some("x86_64-sysv"),
        2 => Some("x86_64-windows"),
        3 => Some("arm64-apple"),
        4 => Some("arm64-linux"),
        6 => Some("arm64-windows"),
        8 => Some("arm32-vita"),
        _ => None,
    }
}

static TRAPS: Mutex<Vec<(u32, u32, String)>> = Mutex::new(Vec::new());

/// The CPU state behind the pointer native code passes to a helper.
fn cpu<'a>(c: *mut Cpu) -> &'a mut Cpu {
    // SAFETY: native code calls the helpers with the `Cpu` it was given, which is valid and not
    // otherwise borrowed while the call runs.
    unsafe { &mut *c }
}
unsafe extern "C" fn h_dispatch(c: *mut Cpu, target: u32) {
    let c = cpu(c);
    dispatch::dispatch(c, target);
}

unsafe extern "C" fn h_trap(c: *mut Cpu, addr: u32, kind: u32, arg: u32) {
    let c = cpu(c);
    let why = match kind {
        0 => TRAPS
            .lock()
            .expect("traps")
            .iter()
            .find(|t| t.0 == addr && t.1 == arg)
            .map_or_else(|| "a trap".to_string(), |t| t.2.clone()),
        1 => format!("transfer to {arg:#010x}, not a known entry"),
        2 => format!("call to {arg:#010x}, not a known entry"),
        4 => format!("guest memory access at {arg:#010x}, beyond the guest memory (in the function at {addr:#010x})"),
        _ => "jump table target outside the table".to_string(),
    };
    dispatch::trap(c, addr, &why);
}

unsafe extern "C" fn h_cpuid(c: *mut Cpu) {
    let c = cpu(c);
    let (mut a, mut b, mut cx, mut d) = (c.r[EAX], c.r[EBX], c.r[ECX], c.r[EDX]);
    dispatch::cpuid(&mut a, &mut b, &mut cx, &mut d);
    c.r[EAX] = a;
    c.r[EBX] = b;
    c.r[ECX] = cx;
    c.r[EDX] = d;
}

unsafe extern "C" fn h_rdtsc(c: *mut Cpu) {
    let c = cpu(c);
    let (mut a, mut d) = (0, 0);
    dispatch::rdtsc(&mut a, &mut d);
    c.r[EAX] = a;
    c.r[EDX] = d;
}

fn fsrc(c: &Cpu, m: Mem, code: u32, a: u32) -> f64 {
    match (code >> 8) & 15 {
        0 => x87::st(c, ((code >> 12) & 7) as u8),
        1 => x87::f32_of(m.ld32(a)),
        2 => x87::f64_of(m.ld64(a)),
        3 => x87::f80(m, a),
        4 => f64::from(m.ld16(a) as i16),
        5 => f64::from(m.ld32(a) as i32),
        _ => m.ld64(a) as i64 as f64,
    }
}

unsafe extern "C" fn h_fpu(c: *mut Cpu, code: u32, a: u32) {
    let c = cpu(c);
    let m = c.mem();
    let sub = (code >> 16) & 15;
    let dst = ((code >> 20) & 7) as u8;
    let pop = (code >> 24) & 3;
    let st = ((code >> 12) & 7) as u8;
    match code & 0xff {
        0 => {
            let v = fsrc(c, m, code, a);
            x87::fpush(c, v);
        }
        1 => x87::fconst(c, sub),
        2 => {
            match (code >> 8) & 15 {
                0 => {
                    let v = x87::st(c, 0);
                    x87::set_st(c, st, v);
                }
                1 => m.st32(a, x87::f32_bits(x87::st(c, 0))),
                2 => m.st64(a, x87::st(c, 0).to_bits()),
                3 => x87::st_f80(m, a, x87::st(c, 0)),
                4 => m.st16(a, x87::fist(c, 16) as u16),
                5 => m.st32(a, x87::fist(c, 32) as u32),
                _ => m.st64(a, x87::fist(c, 64)),
            }
            if pop != 0 {
                x87::fpop(c);
            }
        }
        3 => {
            let v = fsrc(c, m, code, a);
            x87::farith(c, sub, dst, v);
            if pop != 0 {
                x87::fpop(c);
            }
        }
        4 => x87::funary(c, sub),
        5 => x87::fbinary(c, sub),
        6 => {
            let v = fsrc(c, m, code, a);
            x87::fcom(c, v);
            for _ in 0..pop {
                x87::fpop(c);
            }
        }
        7 => x87::fxch(c, st),
        8 => x87::ffree(c, st),
        9 => c.top = c.top.wrapping_add(1) & 7,
        10 => c.top = c.top.wrapping_sub(1) & 7,
        11 => x87::finit(c),
        12 => c.fpu_status &= 0x7f00,
        13 => c.fpu_control = a as u16,
        14 => x87::fstenv(c, m, a),
        15 => x87::fldenv(c, m, a),
        16 => x87::fsave(c, m, a),
        17 => x87::frstor(c, m, a),
        _ => dispatch::fatal(&format!("native code: x87 operation {code:#x}")),
    }
}

unsafe extern "C" fn h_fstsw(c: *mut Cpu) -> u32 {
    let c = cpu(c);
    u32::from(x87::fstsw(c))
}

unsafe extern "C" fn h_point(c: *mut Cpu, addr: u32) {
    let c = cpu(c);
    dispatch::point(c, addr);
}

unsafe extern "C" fn h_mmx(_c: *mut Cpu, op: u32, a: u64, b: u64) -> u64 {
    use crate::mmx::*;
    // rc_ir::MmxOp in declaration order.
    const OPS: [fn(u64, u64) -> u64; 40] = [
        mmx_paddb,
        mmx_paddw,
        mmx_paddd,
        mmx_paddsb,
        mmx_paddsw,
        mmx_paddusb,
        mmx_paddusw,
        mmx_psubb,
        mmx_psubw,
        mmx_psubd,
        mmx_psubsb,
        mmx_psubsw,
        mmx_psubusb,
        mmx_psubusw,
        mmx_pmullw,
        mmx_pmulhw,
        mmx_pmaddwd,
        mmx_pcmpeqb,
        mmx_pcmpeqw,
        mmx_pcmpeqd,
        mmx_pcmpgtb,
        mmx_pcmpgtw,
        mmx_pcmpgtd,
        mmx_packsswb,
        mmx_packssdw,
        mmx_packuswb,
        mmx_punpcklbw,
        mmx_punpcklwd,
        mmx_punpckldq,
        mmx_punpckhbw,
        mmx_punpckhwd,
        mmx_punpckhdq,
        mmx_psllw,
        mmx_pslld,
        mmx_psllq,
        mmx_psrlw,
        mmx_psrld,
        mmx_psrlq,
        mmx_psraw,
        mmx_psrad,
    ];
    match OPS.get(op as usize) {
        Some(f) => f(a, b),
        None => dispatch::fatal(&format!("native code: MMX operation {op}")),
    }
}

unsafe extern "C" fn h_dispatch_jump(c: *mut Cpu, target: u32) {
    let c = cpu(c);
    dispatch::dispatch_jump(c, target);
}

unsafe extern "C" fn h_unwind_claim(c: *mut Cpu, ebp: u32, lo: u32, hi: u32) -> u32 {
    let c = cpu(c);
    dispatch::unwind_claim(c, ebp, lo, hi, &[]);
    u32::from(c.unwind == 0)
}

unsafe extern "C" fn h_unwind_begin(c: *mut Cpu, eip: u32) {
    let c = cpu(c);
    dispatch::unwind_begin(c, eip);
}

/// A division or remainder for code without a divide instruction (32-bit ARM): `op` is the
/// kind (0 unsigned quotient, 1 unsigned remainder, 2 signed quotient, 3 signed remainder) and
/// the operands' width in bits (shifted left by 8). By 0 it divides by 1; signed by -1 it
/// negates (remainder 0), as the other back ends do.
#[cfg(target_arch = "arm")]
unsafe extern "C" fn h_div(_c: *mut Cpu, op: u32, a: u64, b: u64) -> u64 {
    // Up to 53 bits doubles hold the operands, and the quotient but for its last step; this
    // processor divides doubles, not integers.
    if op >> 8 == 64 {
        let signed = op & 2 != 0;
        let (na, nb) = (signed && (a as i64) < 0, signed && (b as i64) < 0);
        let (x, y) = (
            if na { a.wrapping_neg() } else { a },
            if nb { b.wrapping_neg() } else { b },
        );
        if x >> 53 == 0 && y >> 53 == 0 && y != 0 {
            const HIGH: f64 = 4_294_967_296.0;
            let f = |v: u64| f64::from((v >> 32) as u32) * HIGH + f64::from(v as u32);
            let q = f(x) / f(y);
            let high = (q / HIGH) as u32;
            let mut q = u64::from(high) << 32 | u64::from((q - f64::from(high) * HIGH) as u32);
            let mut r = x.wrapping_sub(q.wrapping_mul(y));
            if (r as i64) < 0 {
                q -= 1;
                r = r.wrapping_add(y);
            }
            let (v, negative) = if op & 1 == 0 { (q, na != nb) } else { (r, na) };
            return if negative { v.wrapping_neg() } else { v };
        }
    }
    div(op, a, b)
}

#[cfg(any(test, target_arch = "arm"))]
fn div(op: u32, a: u64, b: u64) -> u64 {
    let bits = (op >> 8).clamp(1, 64);
    let mask = if bits == 64 {
        u64::MAX
    } else {
        (1u64 << bits) - 1
    };
    let (a, b) = (a & mask, b & mask);
    let sext = |v: u64| ((v << (64 - bits)) as i64) >> (64 - bits);
    let r = match op & 3 {
        0 => a / b.max(1),
        1 => a % b.max(1),
        k => {
            let (x, y) = (sext(a), sext(b));
            if y == -1 {
                if k == 2 {
                    x.wrapping_neg() as u64
                } else {
                    0
                }
            } else {
                let y = if y == 0 { 1 } else { y };
                if k == 2 {
                    (x / y) as u64
                } else {
                    (x % y) as u64
                }
            }
        }
    };
    r & mask
}

/// How many helpers native code may call: 32-bit ARM has the division besides.
pub const HELPER_COUNT: usize = if cfg!(target_arch = "arm") { 12 } else { 11 };

struct Helpers([*const (); HELPER_COUNT]);
// SAFETY: a table of function addresses, never written after it is built.
unsafe impl Sync for Helpers {}

static HELPERS: Helpers = Helpers([
    h_dispatch as *const (),
    h_trap as *const (),
    h_cpuid as *const (),
    h_rdtsc as *const (),
    h_fpu as *const (),
    h_fstsw as *const (),
    h_point as *const (),
    h_mmx as *const (),
    h_dispatch_jump as *const (),
    h_unwind_claim as *const (),
    h_unwind_begin as *const (),
    #[cfg(target_arch = "arm")]
    (h_div as *const ()),
]);

/// The helper table (in a browser its entries are function table slots, which the page hands
/// the game's WebAssembly module as its `rc` imports).
pub fn helper_table() -> &'static [*const (); HELPER_COUNT] {
    &HELPERS.0
}

/// Give a CPU the helper table, so native code can run on it.
pub fn bind(c: &mut Cpu) {
    c.helpers = HELPERS.0.as_ptr();
}

fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// A loaded blob: the modules (DLL names) whose code it holds.
pub struct Loaded {
    pub modules: Vec<String>,
    pub functions: usize,
}

/// Load a blob of native code: map it executable and add its functions to the dispatcher. Not on
/// the Switch, where homebrew gets no memory it may make executable (`load_in_place`).
#[cfg(not(any(target_family = "wasm", target_os = "horizon", target_os = "vita")))]
pub fn load(b: &[u8]) -> Result<Loaded, String> {
    if b.len() < 48 {
        return Err("not native code from recomp".into());
    }
    let (code_at, csize) = (rd32(b, 36) as usize, rd32(b, 40) as usize);
    if code_at.saturating_add(csize) > b.len() {
        return Err("native code is damaged (sizes)".into());
    }
    let mut map = memmap2::MmapMut::map_anon(csize.max(1)).map_err(|e| e.to_string())?;
    map[..csize].copy_from_slice(&b[code_at..code_at + csize]);
    let exec = map.make_exec().map_err(|e| e.to_string())?;
    let base = exec.as_ptr();
    flush_instruction_cache(base, csize);
    let loaded = read_tables(b, csize, &mut |off| {
        // SAFETY: `off` lies inside the executable mapping, which is never unmapped (it is
        // leaked below), and the converter put a function of this signature there.
        unsafe { std::mem::transmute::<*const u8, NativeFn>(base.add(off)) }
    })?;
    // The mapping stays for the rest of the process.
    Box::leak(Box::new(exec));
    Ok(loaded)
}

/// The blob of program `exe` (its lower-case file name) in a section of the program that the
/// converter wrote the game's code into (iOS, `load_in_place`): `RCCODES\0`, the number of
/// blobs (u32), an entry for each (the name, 64 bytes padded with zeros; the blob's offset in the
/// section and its length, u32 each), the blobs. `None` while the section is empty (a shell
/// without the game) or holds no such program.
pub fn section_blob(section: &'static [u8], exe: &str) -> Option<&'static [u8]> {
    if section.len() < 12 || &section[..8] != SECTION_MAGIC {
        return None;
    }
    let count = rd32(section, 8) as usize;
    (0..count).find_map(|i| {
        let e = 12 + i * SECTION_ENTRY;
        let entry = section.get(e..e + SECTION_ENTRY)?;
        let name = &entry[..64];
        let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(64)];
        if name != exe.as_bytes() {
            return None;
        }
        let (at, len) = (rd32(entry, 64) as usize, rd32(entry, 68) as usize);
        section.get(at..at.checked_add(len)?)
    })
}

/// The code section's magic and the size of an entry of its directory (`section_blob`).
pub const SECTION_MAGIC: &[u8; 8] = b"RCCODES\0";
pub const SECTION_ENTRY: usize = 72;

/// A blob that is already in executable memory, for good: run in place, nothing copied or
/// mapped. iOS runs no code the program was not signed with, so there the converter writes the
/// blob into a section of the program (`__TEXT,__rcode`, which a sideloading tool signs with it).
/// The blob's code is position independent (`rc-emit-native`).
#[cfg(not(target_family = "wasm"))]
pub fn load_in_place(b: &'static [u8]) -> Result<Loaded, String> {
    if b.len() < 48 {
        return Err("not native code from recomp".into());
    }
    let (code_at, csize) = (rd32(b, 36) as usize, rd32(b, 40) as usize);
    if code_at.saturating_add(csize) > b.len() {
        return Err("native code is damaged (sizes)".into());
    }
    let base = b[code_at..].as_ptr();
    read_tables(b, csize, &mut |off| {
        // SAFETY: `off` lies inside the blob's code, which is executable and stays for the
        // process (static), and the converter put a function of this signature there.
        unsafe { std::mem::transmute::<*const u8, NativeFn>(base.add(off)) }
    })
}

/// Make freshly written code visible to instruction fetch. Windows on ARM64 asks for it
/// explicitly; Linux does it when the pages become executable, and x86 keeps the caches coherent.
#[cfg(not(any(target_family = "wasm", target_os = "horizon", target_os = "vita")))]
fn flush_instruction_cache(base: *const u8, len: usize) {
    #[cfg(all(windows, target_arch = "aarch64"))]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn FlushInstructionCache(process: isize, base: *const u8, len: usize) -> i32;
        }
        // SAFETY: the range is the mapping just made executable; both calls only read it.
        unsafe {
            FlushInstructionCache(GetCurrentProcess(), base, len);
        }
    }
    let _ = (base, len);
}

/// The tables of the WebAssembly module of the game's code (its `rc.code` section, the blob's
/// format with an empty code part): function `i` is slot `table_base + i` of the function table
/// the module was instantiated with (its functions are `(cpu: i32) -> ()`, as `NativeFn` is
/// here).
#[cfg(target_family = "wasm")]
pub fn load_wasm(b: &[u8], table_base: u32) -> Result<Loaded, String> {
    read_tables(b, usize::MAX, &mut |off| {
        // SAFETY: on wasm32 a function pointer is a table slot; the page put the module's
        // function `off` at `table_base + off`, with this signature.
        unsafe { std::mem::transmute::<usize, NativeFn>(table_base as usize + off) }
    })
}

/// Check a blob's header and read its tables; `func(offset)` makes a function of an entry.
fn read_tables(
    b: &[u8],
    csize: usize,
    func: &mut dyn FnMut(usize) -> NativeFn,
) -> Result<Loaded, String> {
    if b.len() < 48 || &b[..8] != b"RCNATIVE" {
        return Err("not native code from recomp".into());
    }
    if rd32(b, 8) != 2 {
        return Err(format!(
            "native code of format {} (this runtime reads 2)",
            rd32(b, 8)
        ));
    }
    if rd32(b, 12) != host_target() {
        return Err(format!(
            "native code for another machine (target {}, this is {})",
            rd32(b, 12),
            host_target()
        ));
    }
    if rd32(b, 16) != rc_abi::cpu::MEM_OFFSET as u32
        || rd32(b, 20) != rc_abi::cpu::HELPERS_OFFSET as u32
    {
        return Err("native code for another runtime version (CPU state layout differs)".into());
    }
    // Checked code (32-bit ARM) checks its accesses against the guest memory it was made for,
    // which must not be more than this runtime reserves.
    let limit = rd32(b, 44);
    if limit != 0 && u64::from(limit) > u64::from(crate::mem::GUEST_TOP) {
        return Err(format!(
            "native code for {limit:#x} bytes of guest memory, this runtime has {:#x}",
            crate::mem::GUEST_TOP
        ));
    }
    let (nfuncs, ntraps, nmods) = (
        rd32(b, 24) as usize,
        rd32(b, 28) as usize,
        rd32(b, 32) as usize,
    );
    let code_at = rd32(b, 36) as usize;
    if code_at > b.len() || code_at < 48 || nfuncs == 0 {
        return Err("native code is damaged (sizes)".into());
    }
    let mut p = 48;
    let need = |p: usize, n: usize| -> Result<(), String> {
        if p + n > code_at {
            Err("native code is damaged (tables)".into())
        } else {
            Ok(())
        }
    };
    let mut table: Vec<(u32, NativeFn)> = Vec::with_capacity(nfuncs);
    for _ in 0..nfuncs {
        need(p, 8)?;
        let (addr, off) = (rd32(b, p), rd32(b, p + 4) as usize);
        p += 8;
        if off >= csize || table.last().is_some_and(|l| l.0 >= addr) {
            return Err("native code is damaged (function table)".into());
        }
        table.push((addr, func(off)));
    }
    let mut traps = TRAPS.lock().expect("traps");
    for _ in 0..ntraps {
        need(p, 12)?;
        let len = rd32(b, p + 8) as usize;
        need(p, 12 + len)?;
        traps.push((
            rd32(b, p),
            rd32(b, p + 4),
            String::from_utf8_lossy(&b[p + 12..p + 12 + len]).into(),
        ));
        p += 12 + len;
    }
    drop(traps);
    let mut modules = Vec::new();
    for _ in 0..nmods {
        need(p, 4)?;
        let len = rd32(b, p) as usize;
        need(p, 4 + len)?;
        modules.push(String::from_utf8_lossy(&b[p + 4..p + 4 + len]).into());
        p += 4 + len;
    }
    let functions = table.len();
    dispatch::add_native(Box::leak(table.into_boxed_slice()));
    Ok(Loaded { modules, functions })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn division_as_the_ir_defines_it() {
        assert_eq!(div(32 << 8, 7, 2), 3);
        assert_eq!(div(1 | (32 << 8), 7, 2), 1);
        assert_eq!(div(32 << 8, 7, 0), 7);
        assert_eq!(
            div(2 | (32 << 8), (-7i32) as u32 as u64, 2),
            (-3i32) as u32 as u64
        );
        assert_eq!(
            div(3 | (32 << 8), (-7i32) as u32 as u64, 2),
            (-1i32) as u32 as u64
        );
        assert_eq!(div(2 | (8 << 8), 0x80, 0xff), 0x80);
        assert_eq!(div(3 | (16 << 8), 5, 0xffff), 0);
        assert_eq!(div(64 << 8, u64::MAX, 3), u64::MAX / 3);
        assert_eq!(
            div(2 | (64 << 8), i64::MIN as u64, u64::MAX),
            i64::MIN as u64
        );
    }

    /// The layout `rc_convert::macho::fill` writes.
    #[test]
    fn a_section_names_its_blobs() {
        let mut sec = Vec::new();
        sec.extend_from_slice(SECTION_MAGIC);
        sec.extend_from_slice(&1u32.to_le_bytes());
        let mut entry = [0u8; SECTION_ENTRY];
        entry[..14].copy_from_slice(b"technomage.exe");
        entry[64..68].copy_from_slice(&128u32.to_le_bytes());
        entry[68..72].copy_from_slice(&5u32.to_le_bytes());
        sec.extend_from_slice(&entry);
        sec.resize(128, 0);
        sec.extend_from_slice(b"hello");
        sec.resize(4096, 0);
        let sec: &'static [u8] = Box::leak(sec.into_boxed_slice());
        assert_eq!(section_blob(sec, "technomage.exe"), Some(&b"hello"[..]));
        assert_eq!(section_blob(sec, "binkw32.dll"), None);
        assert_eq!(section_blob(&[0u8; 64], "technomage.exe"), None);
    }
}
