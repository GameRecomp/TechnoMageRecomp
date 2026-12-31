// SPDX-License-Identifier: MIT
//! The 32-bit ARM code generator against an interpreter of the IR: random programs (every
//! operation at every width, the lifter's flag patterns with their conditional jumps, calls,
//! tail calls, jump tables, loops, the runtime's helpers) are compiled for `arm32-linux`, put
//! into a small static ARM Linux program with stand-ins for the runtime's helpers, and run
//! by the program `RC_ARM_RUNNER` names (on an ARM Linux machine `env`); after each function the
//! program writes the CPU state and the guest memory, which must equal what the interpreter
//! computes. Skipped without it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;
use std::process::Command;

use rc_emit_native::{Compiler, Options, Target, fpu, link};
use rc_ir::{
    BinOp as B, EBP, EDI, ESI, ESP, Expr as E, FLoc, Flag, Fpu, Function, Helper, Insn, MmxOp,
    Part, Reg, Stmt as S, Term, UnOp as U, W,
};

// ---- the program's layout ----

const BASE: u32 = 0x10000;
const CODE: u32 = 0x100;
/// The guest memory window the programs use: data at 0x1000–0x2000, the stack below 0x2800.
const MEM_SIZE: u32 = 0x3000;
const WIN: (u32, u32) = (0x1000, 0x3000);
const STACK: u32 = 0x2800;
const DUMP_CPU: u32 = 192;

fn rng_next(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        rng_next(&mut self.0) % n.max(1)
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
    fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[self.below(xs.len() as u64) as usize]
    }
}

const WIDTHS: [W; 4] = [W::B8, W::B16, W::B32, W::B64];

// ---- the generator ----

struct Cx {
    temps: Vec<(u32, W)>,
    next: u32,
}

fn konst(r: &mut Rng, w: W) -> E {
    let edges = [
        0u64,
        1,
        2,
        7,
        8,
        15,
        16,
        31,
        32,
        33,
        63,
        64,
        255,
        256,
        0x7f,
        0x80,
        0x7fff,
        0x8000,
        0xffff,
        0x7fff_ffff,
        0x8000_0000,
        0xffff_ffff,
        u64::MAX,
        0x8000_0000_0000_0000,
    ];
    let v = if r.chance(50) {
        r.pick(&edges)
    } else {
        rng_next(&mut r.0)
    };
    E::c(w, v)
}

fn addr(r: &mut Rng, cx: &mut Cx, d: u32) -> E {
    // Variables near each other, as a program's own.
    if r.chance(40) {
        return E::c32(0x1400 + r.below(0x140) as u32);
    }
    if r.chance(20) {
        return E::c32(0x1000 + r.below(0x1000) as u32);
    }
    let x = expr(r, cx, W::B32, d.min(1));
    E::bin(
        B::Add,
        W::B32,
        E::c32(0x1000),
        E::bin(B::And, W::B32, x, E::c32(0xfff)),
    )
}

fn leaf(r: &mut Rng, cx: &mut Cx, w: W) -> E {
    let temps: Vec<(u32, W)> = cx.temps.iter().copied().filter(|t| t.1 == w).collect();
    loop {
        match r.below(9) {
            0 | 1 => return konst(r, w),
            2 | 3 => {
                let n = r.below(8) as u8;
                return match w {
                    W::B32 => E::Reg(Reg::d(n)),
                    W::B16 => E::Reg(Reg { n, part: Part::X }),
                    W::B8 => E::Reg(Reg {
                        n: n & 3,
                        part: if r.chance(50) { Part::L } else { Part::H },
                    }),
                    W::B64 => E::Reg(Reg::d(n)).zext(W::B64),
                };
            }
            4 if !temps.is_empty() => {
                let (t, w) = r.pick(&temps);
                return E::Tmp(w, t);
            }
            5 if w == W::B8 => return E::Flag(r.pick(&Flag::ARITH)),
            6 => return E::load(w, addr(r, cx, 1)),
            7 if w == W::B64 => return E::Mm(r.below(8) as u8),
            7 if w == W::B32 => return E::FsBase,
            8 if w == W::B16 => {
                return if r.chance(50) {
                    E::FpuControl
                } else {
                    E::FpuStatus
                };
            }
            _ => {}
        }
    }
}

/// A 0/1 value.
fn boolean(r: &mut Rng, cx: &mut Cx, d: u32) -> E {
    match r.below(7) {
        0 | 1 => {
            let w = r.pick(&WIDTHS);
            let op = r.pick(&[B::Eq, B::Ne, B::Ult, B::Ule, B::Slt, B::Sle]);
            let a = expr(r, cx, w, d.saturating_sub(1));
            let b = if r.chance(40) {
                konst(r, w)
            } else {
                expr(r, cx, w, d.saturating_sub(1))
            };
            E::bin(op, w, a, b)
        }
        2 => E::Flag(r.pick(&Flag::ARITH)),
        3 => E::c(W::B8, r.below(2)),
        4 if d > 0 => {
            let op = r.pick(&[B::And, B::Or, B::Xor]);
            let a = boolean(r, cx, d - 1);
            let b = boolean(r, cx, d - 1);
            E::bin(op, W::B8, a, b)
        }
        5 if d > 0 => E::bin(B::Xor, W::B8, boolean(r, cx, d - 1), E::c(W::B8, 1)),
        _ => {
            let w = r.pick(&WIDTHS);
            let x = expr(r, cx, w, d.saturating_sub(1));
            x.bit(r.below(u64::from(w.bits())) as u32)
        }
    }
}

fn expr(r: &mut Rng, cx: &mut Cx, w: W, d: u32) -> E {
    if d == 0 || r.chance(25) {
        return leaf(r, cx, w);
    }
    let sub = |r: &mut Rng, cx: &mut Cx, w: W| expr(r, cx, w, d - 1);
    loop {
        match r.below(12) {
            0..=2 => {
                let op = r.pick(&[B::Add, B::Sub, B::Mul, B::And, B::Or, B::Xor]);
                let a = sub(r, cx, w);
                let b = if r.chance(40) {
                    konst(r, w)
                } else {
                    sub(r, cx, w)
                };
                // Now and then an operand of another width (fitted to `w`).
                let a = if r.chance(10) {
                    let w2 = r.pick(&WIDTHS);
                    sub(r, cx, w2)
                } else {
                    a
                };
                return E::bin(op, w, a, b);
            }
            3 => {
                let op = r.pick(&[B::UDiv, B::URem, B::SDiv, B::SRem]);
                return E::bin(op, w, sub(r, cx, w), sub(r, cx, w));
            }
            4 => {
                let op = r.pick(&[B::Shl, B::Shr, B::Sar]);
                let a = sub(r, cx, w);
                let n = match r.below(4) {
                    0 | 1 => E::c(W::B8, r.below(u64::from(w.bits()) + 3)),
                    2 => {
                        // Counts as the lifter makes them: at most 32 bits.
                        let cw = r.pick(&[W::B8, W::B16, W::B32]);
                        sub(r, cx, cw)
                    }
                    _ => E::c(
                        r.pick(&[W::B8, W::B32]),
                        r.pick(&[0, 1, 31, 32, 63, 64, 255]),
                    ),
                };
                return E::bin(op, w, a, n);
            }
            5 if w == W::B8 => return boolean(r, cx, d),
            6 => {
                let op = r.pick(&[U::Not, U::Neg, U::Ctz, U::Clz, U::Bswap, U::Parity]);
                if op == U::Parity {
                    if w != W::B8 {
                        continue;
                    }
                    let w2 = r.pick(&WIDTHS);
                    return E::un(U::Parity, W::B8, sub(r, cx, w2));
                }
                if op == U::Bswap && w == W::B8 {
                    continue;
                }
                let a = sub(r, cx, w);
                // Ctz and Clz of 0 are not used by the lifter.
                let a = if matches!(op, U::Ctz | U::Clz) {
                    E::bin(B::Or, w, a, E::c(w, 1 << r.below(u64::from(w.bits()))))
                } else {
                    a
                };
                return E::un(op, w, a);
            }
            7 => {
                let w2 = r.pick(&WIDTHS);
                if w2.bits() < w.bits() {
                    let a = sub(r, cx, w2);
                    return if r.chance(50) {
                        a.zext(w)
                    } else {
                        E::Sext(w2, w, Box::new(a))
                    };
                }
                if w2.bits() > w.bits() {
                    return sub(r, cx, w2).trunc(w);
                }
            }
            8 => {
                let c = boolean(r, cx, d - 1);
                let a = sub(r, cx, w);
                let b = sub(r, cx, w);
                return E::select(w, c, a, b);
            }
            9 if w == W::B64 => {
                let op = r.pick(&[MmxOp::Paddb, MmxOp::Pmaddwd, MmxOp::Psrlq, MmxOp::Packuswb]);
                return E::Mmx(op, Box::new(sub(r, cx, w)), Box::new(sub(r, cx, w)));
            }
            10 if w == W::B64 => {
                // 32 × 32 → 64 multiplies.
                let s = r.chance(50);
                let a = sub(r, cx, W::B32);
                let b = sub(r, cx, W::B32);
                let (a, b) = if s {
                    (a.sext(W::B64), b.sext(W::B64))
                } else {
                    (a.zext(W::B64), b.zext(W::B64))
                };
                return E::bin(B::Mul, W::B64, a, b);
            }
            11 => {
                // An expression the lifter writes for loads: [reg + disp].
                let n = r.below(8) as u8;
                let a = E::bin(
                    B::Add,
                    W::B32,
                    E::c32(0x1000 + r.below(0x800) as u32),
                    E::bin(B::And, W::B32, E::Reg(Reg::d(n)), E::c32(0x7ff)),
                );
                return E::load(w, a);
            }
            _ => {}
        }
    }
}

/// The lifter's flags of `a - b` (`cmp`/`sub`), and of logic operations.
fn flag_pattern(r: &mut Rng, cx: &mut Cx, out: &mut Vec<S>) {
    let w = r.pick(&[W::B8, W::B16, W::B32, W::B32]);
    let ta = cx.next;
    cx.next += 1;
    let a = match w {
        W::B32 => E::Reg(Reg::d(r.below(8) as u8)),
        _ => expr(r, cx, w, 1),
    };
    out.push(S::Let(ta, a));
    let a = E::Tmp(w, ta);
    let b = if r.chance(50) {
        konst(r, w)
    } else {
        expr(r, cx, w, 1)
    };
    let tr = cx.next;
    cx.next += 1;
    let logic = r.chance(25);
    if logic {
        out.push(S::Let(tr, E::bin(B::And, w, a.clone(), b.clone())));
        let rr = E::Tmp(w, tr);
        out.push(S::SetFlag(Flag::Cf, E::c(W::B8, 0)));
        out.push(S::SetFlag(Flag::Of, E::c(W::B8, 0)));
        out.push(S::SetFlag(Flag::Zf, rr.clone().is_zero()));
        out.push(S::SetFlag(Flag::Sf, rr.clone().sign()));
    } else {
        out.push(S::Let(tr, E::bin(B::Sub, w, a.clone(), b.clone())));
        let rr = E::Tmp(w, tr);
        out.push(S::SetFlag(
            Flag::Cf,
            E::bin(B::Ult, w, a.clone(), b.clone()),
        ));
        out.push(S::SetFlag(
            Flag::Of,
            E::bin(
                B::And,
                w,
                E::bin(B::Xor, w, a.clone(), b.clone()),
                E::bin(B::Xor, w, a.clone(), rr.clone()),
            )
            .sign(),
        ));
        out.push(S::SetFlag(Flag::Zf, rr.clone().is_zero()));
        out.push(S::SetFlag(Flag::Sf, rr.clone().sign()));
        if r.chance(50) && w == W::B32 {
            // `sub`/`dec`: the result also goes to a register.
            let n = r.pick(&[0u8, 1, 2, 3, 5, 6, 7]);
            out.push(S::SetReg(Reg::d(n), rr));
        }
    }
    cx.temps.push((ta, w));
    cx.temps.push((tr, w));
}

/// A condition code as the lifter writes it.
fn cond_code(r: &mut Rng) -> E {
    let f = E::Flag;
    let x = |a: E, b: E| E::bin(B::Xor, W::B8, a, b);
    let o = |a: E, b: E| E::bin(B::Or, W::B8, a, b);
    let not1 = |e: E| E::bin(B::Xor, W::B8, e, E::c(W::B8, 1));
    let l = || x(f(Flag::Sf), f(Flag::Of));
    let le = || o(f(Flag::Zf), l());
    let be = || o(f(Flag::Cf), f(Flag::Zf));
    match r.below(14) {
        0 => l(),
        1 => not1(l()),
        2 => le(),
        3 => not1(le()),
        4 => be(),
        5 => not1(be()),
        6 => f(Flag::Zf),
        7 => not1(f(Flag::Zf)),
        8 => f(Flag::Cf),
        9 => not1(f(Flag::Cf)),
        10 => f(Flag::Sf),
        11 => not1(f(Flag::Sf)),
        12 => f(Flag::Of),
        _ => not1(f(Flag::Of)),
    }
}

/// Accesses around what a register holds, as a structure's or the stack's are: the register moved, or
/// set to something else, among them.
fn around_a_register(r: &mut Rng, cx: &mut Cx, out: &mut Vec<S>, in_loop: Option<u8>) {
    let n = loop {
        let n = r.below(8) as u8;
        if n != ESP && Some(n) != in_loop {
            break n;
        }
    };
    let reg = || E::Reg(Reg::d(n));
    // (Not a constant, which the clean-ups would put into the addresses.)
    let some = |r: &mut Rng| {
        let m = E::Reg(Reg::d(r.below(8) as u8));
        let part = E::bin(B::And, W::B32, m, E::c32(0xff));
        E::bin(B::Add, W::B32, part, E::c32(0x1400 + r.below(0x100) as u32))
    };
    out.push(S::SetReg(Reg::d(n), some(r)));
    for _ in 0..4 + r.below(12) {
        let k = r.below(0x180) as u32;
        let place = |r: &mut Rng| match r.below(6) {
            0 => reg(),
            1 | 2 => E::bin(B::Sub, W::B32, reg(), E::c32(k)),
            _ => E::bin(B::Add, W::B32, reg(), E::c32(k)),
        };
        let w = r.pick(&WIDTHS);
        match r.below(12) {
            0..=3 => {
                let a = place(r);
                // (Of the registers' parts too, and narrower sums: what is above does not matter.)
                let v = expr(r, cx, w, 2);
                out.push(S::Store(a, v));
            }
            4..=6 => {
                let t = cx.next;
                cx.next += 1;
                out.push(S::Let(t, E::load(w, place(r))));
                cx.temps.push((t, w));
            }
            7 => {
                let m = r.below(8) as u8;
                if m != ESP && m != n && Some(m) != in_loop {
                    let e = E::load(W::B16, place(r)).sext(W::B32);
                    out.push(S::SetReg(Reg::d(m), e));
                }
            }
            8 | 9 => {
                let by = r.below(0x40) as u32;
                let op = r.pick(&[B::Add, B::Sub]);
                out.push(S::SetReg(Reg::d(n), E::bin(op, W::B32, reg(), E::c32(by))));
            }
            10 => {
                // Its lower half: another place, still in the window.
                let part = Reg { n, part: Part::X };
                out.push(S::SetReg(part, some(r).trunc(W::B16)));
            }
            _ => out.push(S::SetReg(Reg::d(n), some(r))),
        }
    }
}

fn stmt(r: &mut Rng, cx: &mut Cx, out: &mut Vec<S>, d: u32, in_loop: Option<u8>) {
    match r.below(23) {
        20..=22 => around_a_register(r, cx, out, in_loop),
        0..=4 => {
            let w = r.pick(&WIDTHS);
            let e = expr(r, cx, w, d);
            let t = cx.next;
            cx.next += 1;
            out.push(S::Let(t, e));
            cx.temps.push((t, w));
        }
        5..=8 => {
            let n = loop {
                let n = r.below(8) as u8;
                if n != ESP && Some(n) != in_loop {
                    break n;
                }
            };
            let part = r.pick(&[Part::D, Part::D, Part::X, Part::L, Part::H]);
            let n = if matches!(part, Part::L | Part::H) {
                n & 3
            } else {
                n
            };
            if n == ESP || Some(n) == in_loop {
                return;
            }
            let reg = Reg { n, part };
            let e = expr(r, cx, part.width(), d);
            out.push(S::SetReg(reg, e));
        }
        9 => {
            let f = r.pick(&[
                Flag::Cf,
                Flag::Pf,
                Flag::Af,
                Flag::Zf,
                Flag::Sf,
                Flag::Of,
                Flag::Df,
            ]);
            let e = boolean(r, cx, d.min(2));
            out.push(S::SetFlag(f, e));
        }
        10 | 11 => {
            let w = r.pick(&WIDTHS);
            let a = addr(r, cx, d);
            let v = expr(r, cx, w, d);
            out.push(S::Store(a, v));
        }
        12 if d > 0 => {
            let c = boolean(r, cx, 2);
            let mut inner = Cx {
                temps: cx.temps.clone(),
                next: cx.next,
            };
            let mut body = Vec::new();
            for _ in 0..1 + r.below(3) {
                stmt(r, &mut inner, &mut body, d - 1, in_loop);
            }
            cx.next = inner.next;
            out.push(S::If(c, body));
        }
        13 if d > 0 && in_loop.is_none() => {
            let n = r.pick(&[ESI, EDI, EBP]);
            out.push(S::SetReg(Reg::d(n), E::c32(1 + r.below(3) as u32)));
            let mut inner = Cx {
                temps: cx.temps.clone(),
                next: cx.next,
            };
            let mut body = Vec::new();
            for _ in 0..1 + r.below(3) {
                stmt(r, &mut inner, &mut body, d - 1, Some(n));
            }
            cx.next = inner.next;
            body.push(S::SetReg(
                Reg::d(n),
                E::bin(B::Sub, W::B32, E::Reg(Reg::d(n)), E::c32(1)),
            ));
            body.push(S::BreakIf(E::Reg(Reg::d(n)).is_zero()));
            out.push(S::Loop(body));
        }
        14 => {
            use rc_ir::{FArith, FConst, FUnary};
            let st = |r: &mut Rng| r.below(8) as u8;
            let i = st(r);
            // (Values of the memory as numbers of all sizes, NaN among them; what is stored to it is
            // no NaN, whose bits may differ: the integers and singles of the stack's own.)
            let src = match r.below(6) {
                0 => FLoc::F32(addr(r, cx, 1)),
                1 => FLoc::F64(addr(r, cx, 1)),
                2 => FLoc::I16(addr(r, cx, 1)),
                3 => FLoc::I32(addr(r, cx, 1)),
                _ => FLoc::St(i),
            };
            let pop = r.chance(50);
            let op = match r.below(16) {
                0..=2 => Fpu::Load(src),
                3 => Fpu::Const(r.pick(&[FConst::One, FConst::Zero, FConst::Pi])),
                4 => Fpu::Store {
                    dst: FLoc::I32(addr(r, cx, 1)),
                    pop,
                },
                5 => Fpu::Store {
                    dst: FLoc::I64(addr(r, cx, 1)),
                    pop,
                },
                6 => Fpu::Store {
                    dst: FLoc::St(i),
                    pop,
                },
                7..=9 => Fpu::Arith {
                    op: r.pick(&[
                        FArith::Add,
                        FArith::Mul,
                        FArith::Sub,
                        FArith::SubR,
                        FArith::Div,
                        FArith::DivR,
                    ]),
                    dst: st(r),
                    src,
                    pop,
                },
                10 => Fpu::Unary(r.pick(&[FUnary::Chs, FUnary::Abs, FUnary::Sqrt, FUnary::Sin])),
                11 | 12 => Fpu::Compare {
                    src,
                    pops: r.below(3) as u8,
                },
                13 => Fpu::Xch(i),
                14 => Fpu::Ldcw(E::c(
                    W::B16,
                    r.pick(&[0x37f, 0x27f, 0x7f, 0xf7f, 0xc7f, 0xb7f]),
                )),
                _ => Fpu::Init,
            };
            out.push(S::Fpu(op));
            if r.chance(25) {
                // A number stored, no NaN (see above).
                out.push(S::Fpu(Fpu::Load(FLoc::I32(addr(r, cx, 1)))));
                let to = addr(r, cx, 1);
                let dst = if r.chance(50) {
                    FLoc::F32(to)
                } else {
                    FLoc::F64(to)
                };
                out.push(S::Fpu(Fpu::Store { dst, pop }));
            }
        }
        15 if in_loop.is_none() => out.push(S::Helper(if r.chance(50) {
            Helper::Cpuid
        } else {
            Helper::Rdtsc
        })),
        16 if in_loop.is_none() => out.push(S::Point(0x4000_0000 + r.below(0x1000) as u32)),
        17 => {
            let n = r.below(8) as u8;
            let e = expr(r, cx, W::B64, d);
            out.push(S::SetMm(n, e));
        }
        18 | 19 if in_loop.is_none() => flag_pattern(r, cx, out),
        _ => {}
    }
}

const FN_BASE: u32 = 0x0040_0000;
const FN_SPAN: u32 = 0x1000;

fn gen_program(seed: u64, nfuncs: u32) -> Vec<Function> {
    let mut r = Rng(seed | 1);
    // Deeper expressions now and then: more than the scratch registers hold.
    let depth = 3 + (seed % 3) as u32;
    let entry = |i: u32| FN_BASE + i * FN_SPAN;
    let mut out = Vec::new();
    for i in 0..nfuncs {
        let n = 3 + r.below(10) as u32;
        let at = |k: u32| entry(i) + 2 * k;
        let mut insns = Vec::new();
        let mut labels = BTreeSet::from([entry(i)]);
        let mut after_call = false;
        let mut pending_branch = false;
        for k in 0..n {
            let mut cx = Cx {
                temps: Vec::new(),
                next: 0,
            };
            let mut stmts = Vec::new();
            if after_call || k == 0 {
                // Flags do not pass into a call, and after it they are the callee's (the IR's
                // liveness, `rc_ir::flags`): set them before anything reads them.
                for f in Flag::ARITH {
                    stmts.push(S::SetFlag(f, E::c(W::B8, r.below(2))));
                }
            }
            after_call = false;
            let last = k + 1 == n;
            let later = |r: &mut Rng| at(k + 1 + r.below(u64::from(n - k - 1)) as u32);
            if pending_branch {
                // The conditional jump after a flag pattern.
                pending_branch = false;
                let t = later(&mut r);
                labels.insert(t);
                labels.insert(at(k + 1));
                insns.push(Insn {
                    addr: at(k),
                    len: 2,
                    text: String::new(),
                    stmts,
                    term: Term::Branch(cond_code(&mut r), t),
                });
                continue;
            }
            for _ in 0..1 + r.below(4) {
                stmt(&mut r, &mut cx, &mut stmts, depth, None);
            }
            let callee = |r: &mut Rng| {
                (i + 1 < nfuncs).then(|| entry(i + 1 + r.below(u64::from(nfuncs - i - 1)) as u32))
            };
            let term = if last {
                match (r.below(6), callee(&mut r)) {
                    (0, Some(f)) => Term::Jump(f),
                    (1, _) => Term::JumpIndirect(expr(&mut r, &mut cx, W::B32, 2)),
                    _ => Term::Ret(r.pick(&[0u16, 0, 4, 8, 12])),
                }
            } else {
                match r.below(24) {
                    0..=3 => {
                        let t = later(&mut r);
                        labels.insert(t);
                        labels.insert(at(k + 1));
                        Term::Branch(boolean(&mut r, &mut cx, 2), t)
                    }
                    4..=6 if k + 2 < n => {
                        // A flag pattern; the next instruction branches on it.
                        flag_pattern(&mut r, &mut cx, &mut stmts);
                        pending_branch = true;
                        Term::Next
                    }
                    7 => {
                        let t = later(&mut r);
                        labels.insert(t);
                        Term::Jump(t)
                    }
                    8 | 9 => match callee(&mut r) {
                        Some(f) => {
                            after_call = true;
                            Term::Call {
                                target: f,
                                ret: at(k + 1),
                            }
                        }
                        None => Term::Next,
                    },
                    10 => {
                        after_call = true;
                        Term::CallIndirect {
                            target: expr(&mut r, &mut cx, W::B32, 2),
                            ret: at(k + 1),
                        }
                    }
                    11 => {
                        let cases: Vec<u32> = (0..4).map(|_| later(&mut r)).collect();
                        labels.extend(cases.iter().copied());
                        let x = expr(&mut r, &mut cx, W::B32, 2);
                        let sel = |j: u64| {
                            E::bin(
                                B::Eq,
                                W::B32,
                                E::bin(B::And, W::B32, x.clone(), E::c32(3)),
                                E::c32(j as u32),
                            )
                        };
                        let target = E::select(
                            W::B32,
                            sel(0),
                            E::c32(cases[0]),
                            E::select(
                                W::B32,
                                sel(1),
                                E::c32(cases[1]),
                                E::select(W::B32, sel(2), E::c32(cases[2]), E::c32(cases[3])),
                            ),
                        );
                        Term::JumpTable { target, cases }
                    }
                    12 => match callee(&mut r) {
                        Some(f) => {
                            labels.insert(at(k + 1));
                            Term::Branch(boolean(&mut r, &mut cx, 1), f)
                        }
                        None => Term::Next,
                    },
                    _ => Term::Next,
                }
            };
            insns.push(Insn {
                addr: at(k),
                len: 2,
                text: String::new(),
                stmts,
                term,
            });
        }
        out.push(Function {
            addr: entry(i),
            insns,
            labels: labels.into_iter().collect(),
            ..Default::default()
        });
    }
    out
}

// ---- a compact text of the IR (for failing seeds) ----

fn show(e: &E) -> String {
    let w = |w: &W| w.bits();
    match e {
        E::Const(x, v) => format!("{v:#x}:{}", w(x)),
        E::Tmp(x, t) => format!("t{t}:{}", w(x)),
        E::Reg(r) => format!("r{}{:?}", r.n, r.part),
        E::Flag(f) => format!("{f:?}"),
        E::Load(x, a) => format!("[{}]:{}", show(a), w(x)),
        E::Bin(op, x, a, b) => format!("({op:?}{} {} {})", w(x), show(a), show(b)),
        E::Un(op, x, a) => format!("({op:?}{} {})", w(x), show(a)),
        E::Zext(x, a) => format!("(zext{} {})", w(x), show(a)),
        E::Trunc(x, a) => format!("(trunc{} {})", w(x), show(a)),
        E::Sext(f, t, a) => format!("(sext{}to{} {})", w(f), w(t), show(a)),
        E::Select(x, c, a, b) => format!("(sel{} {} {} {})", w(x), show(c), show(a), show(b)),
        E::Mmx(op, a, b) => format!("({op:?} {} {})", show(a), show(b)),
        e => format!("{e:?}"),
    }
}

fn show_stmts(body: &[S], ind: &str, out: &mut String) {
    for s in body {
        let line = match s {
            S::Let(t, e) => format!("t{t} = {}", show(e)),
            S::SetReg(r, e) => format!("r{}{:?} = {}", r.n, r.part, show(e)),
            S::SetFlag(f, e) => format!("{f:?} = {}", show(e)),
            S::Store(a, v) => format!("[{}] = {}", show(a), show(v)),
            S::If(c, b) => {
                out.push_str(&format!("{ind}if {}\n", show(c)));
                show_stmts(b, &format!("{ind}    "), out);
                continue;
            }
            S::Loop(b) => {
                out.push_str(&format!("{ind}loop\n"));
                show_stmts(b, &format!("{ind}    "), out);
                continue;
            }
            S::BreakIf(c) => format!("break if {}", show(c)),
            S::SetMm(n, e) => format!("mm{n} = {}", show(e)),
            s => format!("{s:?}"),
        };
        out.push_str(&format!("{ind}{line}\n"));
    }
}

fn show_fn(f: &Function) -> String {
    let mut out = format!("function {:#x}\n", f.addr);
    for i in &f.insns {
        out.push_str(&format!("  {:#x}:\n", i.addr));
        show_stmts(&i.stmts, "    ", &mut out);
        let t = match &i.term {
            Term::Branch(c, t) => format!("branch {} {t:#x}", show(c)),
            Term::CallIndirect { target, ret } => format!("call* {} ret {ret:#x}", show(target)),
            Term::JumpIndirect(t) => format!("jump* {}", show(t)),
            Term::JumpTable { target, cases } => format!("table {} {cases:x?}", show(target)),
            t => format!("{t:x?}"),
        };
        out.push_str(&format!("    -> {t}\n"));
    }
    out
}

// ---- the interpreter ----

#[derive(Clone)]
struct St {
    r: [u32; 8],
    /// cf, pf, af, zf, sf, of, df.
    flags: [u8; 7],
    acc: u32,
    st: [f64; 8],
    top: u8,
    fpu_status: u16,
    fpu_tag: u16,
    fs_base: u32,
    fpu_control: u16,
    mm: [u64; 8],
    mem: Vec<u8>,
}

fn mask(w: W) -> u64 {
    w.mask()
}

fn sx(v: u64, w: W) -> i64 {
    let s = 64 - w.bits();
    ((v << s) as i64) >> s
}

fn flag_slot(f: Flag) -> usize {
    rc_ir::flags::flag_index(f).unwrap_or(6)
}

struct Interp<'a> {
    funcs: &'a HashMap<u32, &'a Function>,
    st: St,
}

enum Flow {
    Go,
    Break,
}

fn div_code(op: B, w: W) -> u64 {
    let k = match op {
        B::UDiv => 0,
        B::URem => 1,
        B::SDiv => 2,
        _ => 3,
    };
    k | (u64::from(w.bits()) << 8)
}

/// What the code divides itself, and the stand-in for the helper's divisions.
fn divide(op: B, w: W, x: u64, y: u64) -> u64 {
    let signed = matches!(op, B::SDiv | B::SRem);
    let own = if signed {
        let fits = |v: u64| v as i64 == i64::from(v as i32);
        w == W::B64 && fits(x) && fits(y) && x as i32 != i32::MIN && y != 0
    } else {
        x >> 32 == 0 && y >> 32 == 0 && y != 0
    };
    match op {
        _ if !own => x ^ y ^ div_code(op, w),
        B::UDiv => x / y,
        B::URem => x % y,
        B::SDiv => (x as i64 / y as i64) as u64,
        _ => (x as i64 % y as i64) as u64,
    }
}

impl Interp<'_> {
    fn slot(&self, i: u8) -> usize {
        usize::from(self.st.top.wrapping_add(i) & 7)
    }

    fn pop(&mut self) {
        self.st.fpu_tag |= 3 << (2 * self.st.top);
        self.st.top = (self.st.top + 1) & 7;
    }

    /// The x87 operations the code does itself, as the runtime does them; false: a helper's.
    fn x87(&mut self, op: &Fpu, t: &HashMap<(u32, W), u64>) -> bool {
        use rc_ir::{FArith, FConst, FUnary};
        let single = self.st.fpu_control & 0x300 == 0;
        let precise = |v: f64| if single { f64::from(v as f32) } else { v };
        let value = |me: &Self, l: &FLoc| -> Option<f64> {
            let at = |a: &E| me.ex(a, t) as u32;
            Some(match l {
                FLoc::St(i) => me.st.st[me.slot(*i)],
                FLoc::F32(a) => f64::from(f32::from_bits(me.rd(at(a), 4) as u32)),
                FLoc::F64(a) => f64::from_bits(me.rd(at(a), 8)),
                FLoc::I16(a) => f64::from(me.rd(at(a), 2) as i16),
                FLoc::I32(a) => f64::from(me.rd(at(a), 4) as i32),
                _ => return None,
            })
        };
        let top = self.st.st[self.slot(0)];
        match op {
            Fpu::Load(_) | Fpu::Const(FConst::One | FConst::Zero) => {
                let v = match op {
                    Fpu::Load(l) => match value(self, l) {
                        Some(v) => v,
                        None => return false,
                    },
                    Fpu::Const(FConst::One) => 1.0,
                    _ => 0.0,
                };
                self.st.top = self.st.top.wrapping_sub(1) & 7;
                let s = self.slot(0);
                self.st.st[s] = v;
                self.st.fpu_tag &= !(3 << (2 * self.st.top));
            }
            Fpu::Store { dst, pop } => {
                match dst {
                    FLoc::St(i) => {
                        let s = self.slot(*i);
                        self.st.st[s] = top;
                    }
                    FLoc::F32(a) => {
                        self.wr(self.ex(a, t) as u32, 4, u64::from((top as f32).to_bits()))
                    }
                    FLoc::F64(a) => self.wr(self.ex(a, t) as u32, 8, top.to_bits()),
                    FLoc::I32(a) | FLoc::I64(a) => {
                        let v = match self.st.fpu_control & 0xc00 {
                            0 => top.round_ties_even(),
                            0xc00 => top.trunc(),
                            _ => return false,
                        };
                        if !(v > f64::from(i32::MIN) && v < f64::from(i32::MAX)) {
                            return false;
                        }
                        let n = if matches!(dst, FLoc::I32(_)) { 4 } else { 8 };
                        self.wr(self.ex(a, t) as u32, n, v as i64 as u64);
                    }
                    _ => return false,
                }
                if *pop {
                    self.pop();
                }
            }
            Fpu::Arith { op, dst, src, pop } => {
                let Some(b) = value(self, src) else {
                    return false;
                };
                let s = self.slot(*dst);
                let a = self.st.st[s];
                self.st.st[s] = precise(match op {
                    FArith::Add => a + b,
                    FArith::Mul => a * b,
                    FArith::Sub => a - b,
                    FArith::SubR => b - a,
                    FArith::Div => a / b,
                    FArith::DivR => b / a,
                });
                if *pop {
                    self.pop();
                }
            }
            Fpu::Unary(u @ (FUnary::Chs | FUnary::Abs | FUnary::Sqrt)) => {
                let s = self.slot(0);
                self.st.st[s] = match u {
                    FUnary::Chs => -top,
                    FUnary::Abs => top.abs(),
                    _ => precise(top.sqrt()),
                };
            }
            Fpu::Compare { src, pops } => {
                let Some(b) = value(self, src) else {
                    return false;
                };
                let cc = if top.is_nan() || b.is_nan() {
                    0x4500
                } else if top < b {
                    0x100
                } else if top == b {
                    0x4000
                } else {
                    0
                };
                self.st.fpu_status = self.st.fpu_status & !0x4700 | cc;
                for _ in 0..*pops {
                    self.pop();
                }
            }
            Fpu::Xch(i) => {
                let (a, b) = (self.slot(0), self.slot(*i));
                self.st.st.swap(a, b);
            }
            Fpu::Ldcw(e) => self.st.fpu_control = self.ex(e, t) as u16,
            _ => return false,
        }
        true
    }

    fn rd(&self, a: u32, n: usize) -> u64 {
        let a = a as usize;
        assert!(a + n <= self.st.mem.len(), "load at {a:#x}");
        (0..n).fold(0, |v, i| v | (u64::from(self.st.mem[a + i]) << (8 * i)))
    }

    fn wr(&mut self, a: u32, n: usize, v: u64) {
        let a = a as usize;
        assert!(a + n <= self.st.mem.len(), "store at {a:#x}");
        for i in 0..n {
            self.st.mem[a + i] = (v >> (8 * i)) as u8;
        }
    }

    fn fit(&self, v: u64, to: W) -> u64 {
        v & mask(to)
    }

    fn ex(&self, e: &E, t: &HashMap<(u32, W), u64>) -> u64 {
        match e {
            E::Const(w, v) => v & mask(*w),
            E::Tmp(w, n) => *t.get(&(*n, *w)).expect("temporary set before use"),
            E::Reg(r) => {
                let v = u64::from(self.st.r[usize::from(r.n)]);
                match r.part {
                    Part::D => v,
                    Part::X => v & 0xffff,
                    Part::L => v & 0xff,
                    Part::H => (v >> 8) & 0xff,
                }
            }
            E::Flag(f) => u64::from(self.st.flags[flag_slot(*f)]),
            E::FsBase => u64::from(self.st.fs_base),
            E::FpuStatus => u64::from(self.st.fpu_status & !0x3800 | u16::from(self.st.top) << 11),
            E::FpuControl => u64::from(self.st.fpu_control),
            E::Mm(n) => self.st.mm[usize::from(*n)],
            E::Mmx(op, a, b) => {
                let a = self.ex(a, t);
                let b = self.ex(b, t);
                let lo = (b as u32).wrapping_add(*op as u32) ^ a as u32;
                let hi = ((b >> 32) as u32).wrapping_add((a >> 32) as u32);
                u64::from(lo) | (u64::from(hi) << 32)
            }
            E::Load(w, a) => {
                let a = self.ex(a, t) as u32;
                self.rd(a, w.bytes() as usize)
            }
            E::Bin(op, w, a, b) => {
                let w = *w;
                let bits = w.bits();
                if matches!(op, B::Shl | B::Shr | B::Sar) {
                    let x = self.fit(self.ex(a, t), w);
                    let n = match b.as_ref() {
                        E::Const(_, n) => *n,
                        b => self.ex(b, t) & 0xffff_ffff,
                    };
                    let big = n >= u64::from(bits);
                    return self.fit(
                        match op {
                            B::Shl => {
                                if big {
                                    0
                                } else {
                                    x << n
                                }
                            }
                            B::Shr => {
                                if big {
                                    0
                                } else {
                                    x >> n
                                }
                            }
                            _ => (sx(x, w) >> n.min(u64::from(bits) - 1)) as u64,
                        },
                        w,
                    );
                }
                let x = self.fit(self.ex(a, t), w);
                let y = self.fit(self.ex(b, t), w);
                let m = mask(w);
                match op {
                    B::Add => x.wrapping_add(y) & m,
                    B::Sub => x.wrapping_sub(y) & m,
                    B::Mul => x.wrapping_mul(y) & m,
                    B::And => x & y,
                    B::Or => x | y,
                    B::Xor => x ^ y,
                    B::UDiv | B::URem | B::SDiv | B::SRem => divide(*op, w, x, y) & m,
                    B::Eq => u64::from(x == y),
                    B::Ne => u64::from(x != y),
                    B::Ult => u64::from(x < y),
                    B::Ule => u64::from(x <= y),
                    B::Slt => u64::from(sx(x, w) < sx(y, w)),
                    B::Sle => u64::from(sx(x, w) <= sx(y, w)),
                    _ => unreachable!(),
                }
            }
            E::Un(op, w, a) => {
                let w = *w;
                if *op == U::Parity {
                    let v = self.ex(a, t) & 0xff;
                    return u64::from(v.count_ones().is_multiple_of(2));
                }
                let x = self.fit(self.ex(a, t), w);
                let m = mask(w);
                match op {
                    U::Not => !x & m,
                    U::Neg => x.wrapping_neg() & m,
                    U::Ctz => u64::from((x | (1u128 << w.bits()) as u64).trailing_zeros())
                        .min(u64::from(w.bits())),
                    U::Clz => u64::from(x.leading_zeros()) - u64::from(64 - w.bits()),
                    U::Bswap => match w {
                        W::B16 => u64::from((x as u16).swap_bytes()),
                        W::B32 => u64::from((x as u32).swap_bytes()),
                        W::B64 => x.swap_bytes(),
                        W::B8 => x,
                    },
                    U::Parity => unreachable!(),
                }
            }
            E::Zext(to, a) | E::Trunc(to, a) => self.fit(self.ex(a, t), *to),
            E::Sext(from, to, a) => {
                let v = self.fit(self.ex(a, t), *from);
                (sx(v, *from) as u64) & mask(*to)
            }
            E::Select(w, c, a, b) => {
                if self.ex(c, t) != 0 {
                    self.fit(self.ex(a, t), *w)
                } else {
                    self.fit(self.ex(b, t), *w)
                }
            }
        }
    }

    fn stmts(&mut self, body: &[S], t: &mut HashMap<(u32, W), u64>) -> Flow {
        for s in body {
            match s {
                S::Let(n, e) => {
                    let v = self.ex(e, t);
                    t.insert((*n, e.width()), v);
                }
                S::SetReg(r, e) => {
                    let v = self.fit(self.ex(e, t), r.part.width()) as u32;
                    let old = &mut self.st.r[usize::from(r.n)];
                    *old = match r.part {
                        Part::D => v,
                        Part::X => (*old & 0xffff_0000) | v,
                        Part::L => (*old & 0xffff_ff00) | v,
                        Part::H => (*old & 0xffff_00ff) | (v << 8),
                    };
                }
                S::SetFlag(f, e) => {
                    let v = self.ex(e, t) as u8;
                    self.st.flags[flag_slot(*f)] = v;
                }
                S::Store(a, v) => {
                    let a = self.ex(a, t) as u32;
                    let x = self.ex(v, t);
                    self.wr(a, v.width().bytes() as usize, x);
                }
                S::If(c, b) => {
                    if self.ex(c, t) != 0
                        && let Flow::Break = self.stmts(b, t)
                    {
                        return Flow::Break;
                    }
                }
                S::Loop(b) => while let Flow::Go = self.stmts(b, t) {},
                S::BreakIf(c) => {
                    if self.ex(c, t) != 0 {
                        return Flow::Break;
                    }
                }
                S::Helper(Helper::Cpuid) => {
                    let r = &mut self.st.r;
                    r[0] ^= 0x55;
                    r[3] = r[0].wrapping_add(1);
                    r[1] = r[1].wrapping_add(7);
                    r[2] = 0;
                }
                S::Helper(Helper::Rdtsc) => {
                    self.st.r[0] = 0x1111;
                    self.st.r[2] = 0x2222;
                }
                S::Fpu(op) => {
                    if self.x87(op, t) {
                        continue;
                    }
                    let (code, arg) = fpu::encode(op);
                    let arg = arg.map_or(0, |e| self.ex(e, t) as u32);
                    self.st.acc = self.st.acc.rotate_right(7) ^ code ^ arg;
                }
                S::SetMm(n, e) => self.st.mm[usize::from(*n)] = self.ex(e, t),
                S::Point(a) => self.st.r[2] = self.st.r[2].wrapping_add(*a),
                S::Trap(_) => panic!("no traps generated"),
            }
        }
        Flow::Go
    }

    fn call(&mut self, addr: u32) {
        let f = self.funcs[&addr];
        let index: BTreeMap<u32, usize> = f
            .insns
            .iter()
            .enumerate()
            .map(|(k, i)| (i.addr, k))
            .collect();
        let mut k = index[&f.addr];
        loop {
            let ins = &f.insns[k];
            let mut t = HashMap::new();
            self.stmts(&ins.stmts, &mut t);
            let goto = |me: &mut Self, to: u32| -> Option<usize> {
                match index.get(&to) {
                    Some(&k) => Some(k),
                    None => {
                        me.call(to);
                        None
                    }
                }
            };
            let next = match &ins.term {
                Term::Next => goto(self, ins.next()),
                Term::Jump(to) => goto(self, *to),
                Term::Branch(c, to) => {
                    if self.ex(c, &t) != 0 {
                        goto(self, *to)
                    } else {
                        goto(self, ins.next())
                    }
                }
                Term::Call { target, ret } => {
                    self.push(*ret);
                    self.call(*target);
                    goto(self, ins.next())
                }
                Term::CallIndirect { target, ret } => {
                    let to = self.ex(target, &t) as u32;
                    self.push(*ret);
                    self.st.r[0] = self.st.r[0].wrapping_add(to);
                    goto(self, ins.next())
                }
                Term::Ret(n) => {
                    self.st.r[4] = self.st.r[4].wrapping_add(4 + u32::from(*n));
                    None
                }
                Term::JumpIndirect(to) => {
                    let to = self.ex(to, &t) as u32;
                    self.st.r[1] ^= to;
                    None
                }
                Term::JumpTable { target, .. } => {
                    let to = self.ex(target, &t) as u32;
                    goto(self, to)
                }
                Term::Stop => None,
            };
            match next {
                Some(n) => k = n,
                None => return,
            }
        }
    }

    fn push(&mut self, v: u32) {
        self.st.r[4] = self.st.r[4].wrapping_sub(4);
        let sp = self.st.r[4];
        self.wr(sp, 4, u64::from(v));
    }
}

// ---- the ARM program ----

fn movw(rd: u32, v: u32) -> u32 {
    0xe300_0000 | ((v >> 12 & 0xf) << 16) | (rd << 12) | (v & 0xfff)
}

fn movt(rd: u32, v: u32) -> u32 {
    0xe340_0000 | ((v >> 28 & 0xf) << 16) | (rd << 12) | (v >> 16 & 0xfff)
}

fn mov32(rd: u32, v: u32) -> [u32; 2] {
    [movw(rd, v & 0xffff), movt(rd, v)]
}

fn ldr(rt: u32, rn: u32, off: u32) -> u32 {
    0xe590_0000 | (rn << 16) | (rt << 12) | off
}

fn str_(rt: u32, rn: u32, off: u32) -> u32 {
    0xe580_0000 | (rn << 16) | (rt << 12) | off
}

fn add(rd: u32, rn: u32, rm: u32) -> u32 {
    0xe080_0000 | (rn << 16) | (rd << 12) | rm
}

fn eor(rd: u32, rn: u32, rm: u32) -> u32 {
    0xe020_0000 | (rn << 16) | (rd << 12) | rm
}

const BX_LR: u32 = 0xe12f_ff1e;
const SVC: u32 = 0xef00_0000;
const UDF: u32 = 0xe7f0_00f0;

/// The stand-ins for the runtime's helpers (rc-emit-native's numbering), which the interpreter
/// does the same as.
fn helpers() -> Vec<Vec<u32>> {
    vec![
        // 0 dispatch: eax += target.
        vec![ldr(2, 0, 0), add(2, 2, 1), str_(2, 0, 0), BX_LR],
        // 1 trap: exit(100 + kind).
        vec![0xe282_0064, 0xe3a0_7001, SVC],
        // 2 cpuid: eax ^= 0x55; ebx = eax + 1; ecx += 7; edx = 0.
        vec![
            ldr(1, 0, 0),
            0xe221_1055,
            str_(1, 0, 0),
            0xe281_2001,
            str_(2, 0, 12),
            ldr(2, 0, 4),
            0xe282_2007,
            str_(2, 0, 4),
            0xe3a0_2000,
            str_(2, 0, 8),
            BX_LR,
        ],
        // 3 rdtsc: eax = 0x1111, edx = 0x2222.
        vec![
            movw(1, 0x1111),
            str_(1, 0, 0),
            movw(1, 0x2222),
            str_(1, 0, 8),
            BX_LR,
        ],
        // 4 fpu: acc = (acc ror 7) ^ code ^ arg.
        vec![
            ldr(3, 0, 116),
            0xe1a0_33e3,
            eor(3, 3, 1),
            eor(3, 3, 2),
            str_(3, 0, 116),
            BX_LR,
        ],
        // 5 fstsw.
        vec![movw(0, 0x5678), movt(0, 0x1234_0000), BX_LR],
        // 6 point: edx += addr.
        vec![ldr(2, 0, 8), add(2, 2, 1), str_(2, 0, 8), BX_LR],
        // 7 mmx: lo = (b.lo + op) ^ a.lo, hi = b.hi + a.hi.
        vec![
            ldr(0, 13, 0),
            add(0, 0, 1),
            eor(0, 0, 2),
            ldr(1, 13, 4),
            add(1, 1, 3),
            BX_LR,
        ],
        // 8 dispatch_jump: ecx ^= target.
        vec![ldr(2, 0, 4), eor(2, 2, 1), str_(2, 0, 4), BX_LR],
        // 9, 10 unwinding: never.
        vec![UDF],
        vec![UDF],
        // 11 div: lo = a.lo ^ b.lo ^ op, hi = a.hi ^ b.hi.
        vec![
            ldr(0, 13, 0),
            eor(0, 0, 2),
            eor(0, 0, 1),
            ldr(12, 13, 4),
            eor(1, 3, 12),
            BX_LR,
        ],
    ]
}

struct Image {
    bytes: Vec<u8>,
    cpu: u32,
    mem: u32,
}

fn put(b: &mut [u8], at: u32, w: u32) {
    b[at as usize..at as usize + 4].copy_from_slice(&w.to_le_bytes());
}

/// A static ARM Linux program: it calls the functions `run` (entries in the blob) one after
/// the other on one CPU state, writing the state and the memory window after each.
fn image(blob: &[u8], run: &[u32], init: &St) -> Image {
    let rd = |o: usize| u32::from_le_bytes(blob[o..o + 4].try_into().unwrap());
    let (nfuncs, code_at, csize) = (rd(24) as usize, rd(36) as usize, rd(40) as usize);
    let table: HashMap<u32, u32> = (0..nfuncs)
        .map(|i| (rd(48 + 8 * i), rd(52 + 8 * i)))
        .collect();
    let helpers = helpers();
    let start_len = 2 + run.len() as u32 * 24 + 3;
    let helpers_at = CODE + start_len * 4;
    let mut at = helpers_at;
    let mut helper_addr = Vec::new();
    for h in &helpers {
        helper_addr.push(BASE + at);
        at += h.len() as u32 * 4;
    }
    let blob_at = at.div_ceil(16) * 16;
    let data = (blob_at + csize as u32).div_ceil(256) * 256;
    let cpu = data;
    let table_at = cpu + 256;
    let mem = table_at + 64;
    let total = mem + MEM_SIZE + 16;
    let mut b = vec![0u8; total as usize];
    // ELF header and one RWX segment.
    b[..16].copy_from_slice(&[0x7f, b'E', b'L', b'F', 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    b[16..18].copy_from_slice(&2u16.to_le_bytes());
    b[18..20].copy_from_slice(&40u16.to_le_bytes());
    put(&mut b, 20, 1);
    put(&mut b, 24, BASE + CODE);
    put(&mut b, 28, 52);
    put(&mut b, 36, 0x0500_0400);
    b[40..42].copy_from_slice(&52u16.to_le_bytes());
    b[42..44].copy_from_slice(&32u16.to_le_bytes());
    b[44..46].copy_from_slice(&1u16.to_le_bytes());
    put(&mut b, 52, 1);
    put(&mut b, 56, 0);
    put(&mut b, 60, BASE);
    put(&mut b, 64, BASE);
    put(&mut b, 68, total);
    put(&mut b, 72, total);
    put(&mut b, 76, 7);
    put(&mut b, 80, 0x1000);
    // The start: for each function, esp reset, the call, then write(cpu), write(memory).
    let mut w: Vec<u32> = vec![0xe3cd_d007, 0xe1a0_0000]; // bic sp, sp, #7; nop
    for f in run {
        let target = BASE + blob_at + table[f];
        w.extend(mov32(1, STACK));
        w.extend(mov32(0, BASE + cpu));
        w.push(str_(1, 0, 16));
        let here = BASE + CODE + w.len() as u32 * 4;
        w.push(0xeb00_0000 | ((target.wrapping_sub(here + 8) >> 2) & 0x00ff_ffff));
        for (addr, len) in [(BASE + cpu, DUMP_CPU), (BASE + mem + WIN.0, WIN.1 - WIN.0)] {
            w.push(0xe3a0_7004); // mov r7, #4
            w.push(0xe3a0_0001); // mov r0, #1
            w.extend(mov32(1, addr));
            w.extend(mov32(2, len));
            w.push(SVC);
        }
        // Padding to 24 words.
        while !(w.len() - 2).is_multiple_of(24) {
            w.push(0xe1a0_0000);
        }
    }
    w.extend([0xe3a0_7001, 0xe3a0_0000, SVC]); // exit(0)
    assert_eq!(w.len() as u32, start_len);
    for h in &helpers {
        w.extend(h);
    }
    for (i, x) in w.iter().enumerate() {
        put(&mut b, CODE + 4 * i as u32, *x);
    }
    b[blob_at as usize..blob_at as usize + csize].copy_from_slice(&blob[code_at..code_at + csize]);
    // The CPU state.
    for (i, r) in init.r.iter().enumerate() {
        put(&mut b, cpu + 4 * i as u32, *r);
    }
    for (i, f) in init.flags.iter().enumerate() {
        b[(cpu + 32) as usize + i] = *f;
    }
    put(&mut b, cpu + 116, init.acc);
    for (i, v) in init.st.iter().enumerate() {
        let o = (cpu + 40) as usize + 8 * i;
        b[o..o + 8].copy_from_slice(&v.to_le_bytes());
    }
    b[(cpu + 104) as usize] = init.top;
    for (o, v) in [(108, init.fpu_status), (110, init.fpu_tag)] {
        b[(cpu + o) as usize..(cpu + o + 2) as usize].copy_from_slice(&v.to_le_bytes());
    }
    b[(cpu + 106) as usize..(cpu + 108) as usize].copy_from_slice(&init.fpu_control.to_le_bytes());
    put(&mut b, cpu + 112, init.fs_base);
    put(&mut b, cpu + 120, BASE + mem);
    put(&mut b, cpu + 124, BASE + table_at);
    for (i, m) in init.mm.iter().enumerate() {
        let o = (cpu + 128) as usize + 8 * i;
        b[o..o + 8].copy_from_slice(&m.to_le_bytes());
    }
    for (i, a) in helper_addr.iter().enumerate() {
        put(&mut b, table_at + 4 * i as u32, *a);
    }
    b[mem as usize..(mem + MEM_SIZE) as usize].copy_from_slice(&init.mem[..MEM_SIZE as usize]);
    Image { bytes: b, cpu, mem }
}

fn runner() -> Option<String> {
    let q = std::env::var("RC_ARM_RUNNER").ok()?;
    Command::new(&q)
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|_| q)
}

fn run_image(q: &str, img: &Image, name: &str) -> (Vec<u8>, i32) {
    let _ = (img.cpu, img.mem);
    let dir = std::env::temp_dir().join(format!("rc-arm32-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    {
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(&img.bytes).unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = Command::new(q)
        .arg(&path)
        .output()
        .expect("the runner runs");
    let _ = std::fs::remove_file(&path);
    (out.stdout, out.status.code().unwrap_or(-1))
}

fn initial(seed: u64) -> St {
    let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut mem = vec![0u8; (MEM_SIZE + 16) as usize];
    for b in &mut mem[0x1000..0x2000] {
        *b = r.below(256) as u8;
    }
    let mut regs = [0u32; 8];
    for x in &mut regs {
        *x = rng_next(&mut r.0) as u32;
    }
    let mut mm = [0u64; 8];
    for m in &mut mm {
        *m = rng_next(&mut r.0);
    }
    St {
        r: regs,
        flags: [1, 0, 1, 0, 1, 0, 0],
        acc: 0x1234_5678,
        st: std::array::from_fn(|i| [1.5, -2.0, 1e10, 0.0, 3.25e-3, -7.75, 100_000.5, 2.5][i]),
        top: 3,
        fpu_status: 0x0004,
        fpu_tag: 0x5aa5,
        fs_base: 0x1100,
        fpu_control: 0x037f,
        mm,
        mem,
    }
}

fn check_seed(q: &str, seed: u64, nfuncs: u32, checked: bool) {
    let funcs = gen_program(seed, nfuncs);
    let entries: BTreeSet<u32> = funcs.iter().map(|f| f.addr).collect();
    let options = Options {
        checked: Some(checked),
        ..Options::default()
    };
    let c = Compiler::new(Target::Arm32Linux, options).unwrap();
    let compiled: Vec<_> = funcs
        .iter()
        .map(|f| c.compile(f, &entries).unwrap())
        .collect();
    let blob = link(Target::Arm32Linux, &compiled, &[]).unwrap();
    let run: Vec<u32> = funcs.iter().map(|f| f.addr).collect();
    let init = initial(seed);
    let img = image(&blob, &run, &init);
    let (out, code) = run_image(q, &img, &format!("seed{seed}"));
    assert_eq!(code, 0, "seed {seed}: the program stopped ({code})");
    let map: HashMap<u32, &Function> = funcs.iter().map(|f| (f.addr, f)).collect();
    // The IR's clean-ups (which the code generator applies) keep what the program does.
    let opt: Vec<Function> = funcs
        .iter()
        .map(|f| {
            let mut o = f.clone();
            rc_ir::opt::optimize(&mut o, |a| entries.contains(&a), true);
            o
        })
        .collect();
    let opt_map: HashMap<u32, &Function> = opt.iter().map(|f| (f.addr, f)).collect();
    let mut it_opt = Interp {
        funcs: &opt_map,
        st: init.clone(),
    };
    let mut it = Interp {
        funcs: &map,
        st: init,
    };
    let chunk = (DUMP_CPU + WIN.1 - WIN.0) as usize;
    assert_eq!(out.len(), chunk * run.len(), "seed {seed}: output size");
    for (k, f) in run.iter().enumerate() {
        it.st.r[usize::from(ESP)] = STACK;
        it.call(*f);
        let before = it_opt.st.clone();
        it_opt.st.r[usize::from(ESP)] = STACK;
        it_opt.call(*f);
        if it_opt.st.r != it.st.r || it_opt.st.flags != it.st.flags || it_opt.st.mem != it.st.mem {
            // Which function's clean-up changed it: each alone.
            for g in &opt {
                let mut m = map.clone();
                m.insert(g.addr, g);
                let mut one = Interp {
                    funcs: &m,
                    st: before.clone(),
                };
                one.st.r[usize::from(ESP)] = STACK;
                one.call(*f);
                if one.st.r != it.st.r || one.st.flags != it.st.flags || one.st.mem != it.st.mem {
                    eprintln!(
                        "seed {seed}: the clean-up of {:#x} changes the result",
                        g.addr
                    );
                }
            }
        }
        assert_eq!(
            it_opt.st.r, it.st.r,
            "seed {seed}, function {k}: registers after the IR's clean-ups"
        );
        assert_eq!(
            it_opt.st.flags, it.st.flags,
            "seed {seed}, function {k}: flags after the IR's clean-ups"
        );
        assert!(
            it_opt.st.mem == it.st.mem,
            "seed {seed}, function {k}: memory after the IR's clean-ups"
        );
        let got = &out[k * chunk..(k + 1) * chunk];
        let rd = |o: usize| u32::from_le_bytes(got[o..o + 4].try_into().unwrap());
        let regs: Vec<u32> = (0..8).map(|i| rd(4 * i)).collect();
        let what = format!("seed {seed}, after function {k} ({f:#x})");
        if let Ok(dir) = std::env::var("RC_ARM32_DUMP") {
            // The functions as generated and as the code generator sees them after the IR's
            // clean-ups, for a failing seed.
            let mut text = String::new();
            for g in &funcs {
                let mut o = g.clone();
                rc_ir::opt::optimize(&mut o, |a| entries.contains(&a), true);
                text.push_str(&format!(
                    "{}---- optimized ----\n{}\n",
                    show_fn(g),
                    show_fn(&o)
                ));
            }
            std::fs::write(format!("{dir}/seed{seed}.txt"), text).unwrap();
        }
        assert_eq!(regs, it.st.r, "{what}: registers");
        assert_eq!(&got[32..39], &it.st.flags, "{what}: flags");
        assert_eq!(rd(116), it.st.acc, "{what}: x87 operations");
        let st = |i: usize| f64::from_le_bytes(got[40 + 8 * i..48 + 8 * i].try_into().unwrap());
        for (i, want) in it.st.st.iter().enumerate() {
            // (A NaN is any NaN.)
            let same = st(i).to_bits() == want.to_bits() || st(i).is_nan() && want.is_nan();
            assert!(same, "{what}: x87 register {i}: {} not {want}", st(i));
        }
        assert_eq!(got[104], it.st.top, "{what}: x87 top");
        let state = [rd(104) >> 16, rd(108) & 0xffff, rd(108) >> 16];
        let want = [it.st.fpu_control, it.st.fpu_status, it.st.fpu_tag].map(u32::from);
        assert_eq!(state, want, "{what}: x87 control, status, tag");
        let mm: Vec<u64> = (0..8)
            .map(|i| u64::from_le_bytes(got[128 + 8 * i..136 + 8 * i].try_into().unwrap()))
            .collect();
        assert_eq!(mm, it.st.mm, "{what}: MMX registers");
        let m = &got[DUMP_CPU as usize..];
        let want = &it.st.mem[WIN.0 as usize..WIN.1 as usize];
        if m != want {
            let i = m.iter().zip(want).position(|(a, b)| a != b).unwrap();
            panic!(
                "{what}: memory at {:#x}: {:#04x}, the interpreter {:#04x}",
                WIN.0 as usize + i,
                m[i],
                want[i]
            );
        }
    }
}

#[test]
fn random_programs_compute_what_the_ir_says() {
    let Some(q) = runner() else {
        eprintln!("no RC_ARM_RUNNER: skipped");
        return;
    };
    // `RC_ARM32_SEEDS=n`, from `RC_ARM32_FIRST` on: more of them, several runs beside each other.
    let number = |name: &str| std::env::var(name).ok()?.parse::<u64>().ok();
    let first = number("RC_ARM32_FIRST").unwrap_or(1);
    let seeds = number("RC_ARM32_SEEDS").unwrap_or(24);
    for seed in first..first + seeds {
        check_seed(&q, seed, 24, seed % 2 == 0);
    }
}

#[test]
fn memory_beyond_the_guest_memory_traps() {
    let Some(q) = runner() else {
        eprintln!("no RC_ARM_RUNNER: skipped");
        return;
    };
    let ins = |addr, stmts, term| Insn {
        addr,
        len: 2,
        text: String::new(),
        stmts,
        term,
    };
    let limit = Target::Arm32Linux.guest_limit().unwrap();
    for (stmts, term, want) in [
        // A load beyond the limit, through a register.
        (
            vec![
                S::SetReg(Reg::d(0), E::c32(limit - 2)),
                S::SetReg(
                    Reg::d(1),
                    E::load(W::B32, E::bin(B::Add, W::B32, E::Reg(Reg::d(0)), E::c32(2))),
                ),
            ],
            Term::Ret(0),
            104,
        ),
        // A store at a constant address beyond it.
        (
            vec![S::Store(E::c32(limit + 0x100), E::c32(1))],
            Term::Ret(0),
            104,
        ),
        // A jump table's value outside its cases.
        (
            vec![],
            Term::JumpTable {
                target: E::c32(0x1234),
                cases: vec![0x40_0002],
            },
            103,
        ),
        // Just below the limit is fine... but beyond this program's memory: not tried. A
        // valid access returns normally.
        (vec![S::Store(E::c32(0x1000), E::c32(1))], Term::Ret(0), 0),
    ] {
        let f = Function {
            addr: 0x40_0000,
            insns: vec![
                ins(0x40_0000, stmts, term),
                ins(0x40_0002, vec![], Term::Ret(0)),
            ],
            labels: vec![0x40_0000, 0x40_0002],
            ..Default::default()
        };
        let entries = BTreeSet::from([f.addr]);
        let c = Compiler::new(Target::Arm32Linux, Options::default()).unwrap();
        let blob = link(Target::Arm32Linux, &[c.compile(&f, &entries).unwrap()], &[]).unwrap();
        let img = image(&blob, &[f.addr], &initial(1));
        let (_, code) = run_image(&q, &img, "trap");
        assert_eq!(code, want);
    }
}
