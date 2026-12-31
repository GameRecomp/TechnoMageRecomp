// SPDX-License-Identifier: MIT
//! IR to 32-bit ARM machine code (ARMv7-A, the A32 instruction set), our own code generator:
//! Cranelift has no 32-bit ARM back end, and the PlayStation Vita (a Cortex-A9) needs one.
//!
//! The contract is the Cranelift back end's: each guest function is a host function
//! `void f(rc_cpu *c)` in the platform's C calling convention (AAPCS), reaching the runtime
//! through `c->helpers`; calls between lifted functions are direct and resolved by [`link`]
//! (crate::link); the blob is position independent.
//!
//! **Registers.** Inside lifted code the eight guest registers live in r4–r11 (eax in r4 to
//! edi in r11), `c` in r12 and the base of guest memory in r3; r0–r2 and lr hold the values an
//! expression is computed in. The arithmetic flags stay in `c` (one byte each), where the
//! runtime and the other back ends keep them; the IR's own clean-ups ([`rc_ir::opt`]) leave few
//! of them to compute, and a compare followed by a conditional jump becomes one comparison.
//! Temporaries live in the function's stack frame.
//!
//! **Two entries.** A function starts with a small C entry (it saves r3–r11 and lr, loads the
//! guest registers from `c`, calls the body and stores them back), which the runtime calls;
//! lifted functions call each other's bodies directly, with the guest registers, `c` and the
//! memory base in place: a call is a `bl`, a tail jump a `b`. The runtime's helpers are called
//! with the guest registers stored into `c` first where the helper reads or writes them
//! (dispatch, patch points, traps, `cpuid`), and read back after.
//!
//! **Guest memory** is checked if asked for ([`Options::checked`]): an access at or above the
//! target's limit (the guest memory the runtime reserves on that system, recorded in the blob's
//! header) stops with a trap that names the function and the address, as the checked accessors of a
//! 32-bit host do. Unchecked, the host address of a constant guest address stays in its register
//! for the accesses near it that follow.
//!
//! **Expressions** are evaluated as trees, into the four scratch registers; a statement whose
//! expression needs more is emitted again with its largest part computed first into a
//! temporary. Values narrower than 32 bits are kept zero-extended; 64-bit values take two
//! registers. ARMv7 without the optional divide instructions (the Cortex-A9 has none): operands of
//! 32 bits are divided in floating point, wider ones by a runtime helper. The common x87 operations
//! are done here in doubles, as the runtime does them (`runtime/abi/src/x87.rs`); the rest and
//! MMX are helpers.

mod asm;

use std::collections::{BTreeSet, HashMap};

use rc_ir::{
    BinOp as B, Expr as E, Function, Helper, MmxOp, Part, Reg, Stmt as S, Term, UnOp as U, W,
};

use crate::{Call, CallKind, Compiled, Error, Options, fpu, helper, trap};
use asm::{Asm, Cond, Dp, Fop, Fun, LR, Label, Mark, Op2, R, R0, R1, R2, R3, R12, SP, Shift};

pub use asm::imm as encodable;

/// Where `rc_cpu`'s fields are on a 32-bit host (runtime/abi/src/cpu.rs).
pub mod layout {
    pub const R: i32 = 0;
    pub const FLAGS: i32 = 32;
    pub const DF: i32 = 38;
    pub const ST: u32 = 40;
    pub const TOP: i32 = 104;
    pub const FPU_CONTROL: i32 = 106;
    pub const FPU_STATUS: i32 = 108;
    pub const FPU_TAG: i32 = 110;
    pub const FS_BASE: i32 = 112;
    pub const MEM: i32 = 120;
    pub const HELPERS: i32 = 124;
    pub const MM: i32 = 128;
    pub const UNWIND: i32 = MM + 64;
    pub const EH_DEPTH: i32 = UNWIND + 12;
    pub const RESUME_EIP: i32 = UNWIND + 20;
}

/// Bytes of the C entry before the body (the offset direct calls add).
pub const BODY: u32 = 28;

/// `c` and the memory base.
const C: R = R12;
const MEM: R = R3;
/// The scratch registers, in the order they are handed out.
const POOL: [R; 4] = [R0, R1, R2, LR];
const ALL_FREE: u8 = 0b1111;
/// r4–r11, the guest registers.
const GUEST: u16 = 0x0ff0;

fn guest(n: u8) -> R {
    4 + (n & 7)
}

fn size(w: W) -> u32 {
    if w == W::B64 { 2 } else { 1 }
}

/// A value in registers: one (owned, or borrowed: a guest register that must not change) or
/// a pair (low, high; always owned).
#[derive(Debug, Clone, Copy)]
enum V {
    R(R, bool),
    P(R, R),
}

impl V {
    fn r(self) -> R {
        match self {
            V::R(r, _) => r,
            V::P(lo, _) => lo,
        }
    }

    fn pair(self) -> (R, R) {
        match self {
            V::P(lo, hi) => (lo, hi),
            V::R(r, _) => (r, r),
        }
    }
}

/// Where a condition holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cc {
    Always,
    Never,
    C(Cond),
}

impl Cc {
    fn invert(self) -> Cc {
        match self {
            Cc::Always => Cc::Never,
            Cc::Never => Cc::Always,
            Cc::C(c) => Cc::C(c.invert()),
        }
    }
}

/// A word passed to a helper: a register or a constant.
#[derive(Debug, Clone, Copy)]
enum Word {
    Reg(R),
    K(u32),
}

/// The runtime's division helper (`u64 (rc_cpu *c, u32 op, u64 a, u64 b)`, rc-emit-native's
/// `helper::DIV`): `op` is the kind (0 unsigned quotient, 1 unsigned remainder, 2 signed
/// quotient, 3 signed remainder) plus the width in bits shifted left by 8.
fn div_code(op: B, w: W) -> u32 {
    let k = match op {
        B::UDiv => 0,
        B::URem => 1,
        B::SDiv => 2,
        _ => 3,
    };
    k | (w.bits() << 8)
}

fn konst(e: &E, w: W) -> Option<u64> {
    match e {
        E::Const(_, v) => Some(v & w.mask()),
        _ => None,
    }
}

fn is_bool(e: &E) -> bool {
    match e {
        E::Flag(_) => true,
        E::Const(W::B8, v) => *v <= 1,
        E::Bin(op, w, a, b) => match op {
            B::Eq | B::Ne | B::Ult | B::Ule | B::Slt | B::Sle => true,
            B::And | B::Or | B::Xor => *w == W::B8 && is_bool(a) && is_bool(b),
            _ => false,
        },
        _ => false,
    }
}

fn is_cmp(op: B) -> bool {
    matches!(op, B::Eq | B::Ne | B::Ult | B::Ule | B::Slt | B::Sle)
}

fn is_div(op: B) -> bool {
    matches!(op, B::UDiv | B::URem | B::SDiv | B::SRem)
}

/// An expression evaluated by calling the runtime (it must not be inside another one).
fn is_call(e: &E) -> bool {
    match e {
        E::Mmx(..) => true,
        E::Bin(op, ..) => is_div(*op),
        _ => false,
    }
}

/// Registers a value needs while it is evaluated (an estimate, for the order of operands).
fn need(e: &E) -> u32 {
    match e {
        E::Reg(Reg { part: Part::D, .. }) => 0,
        E::Const(w, _) | E::Tmp(w, _) => size(*w),
        E::Reg(_) | E::Flag(_) | E::FsBase | E::FpuControl | E::FpuStatus => 1,
        E::Mm(_) | E::Mmx(..) => 2,
        E::Load(w, a) => need(a).max(size(*w)),
        E::Bin(op, w, a, b) => {
            let (na, nb) = (need(a), need(b));
            let h = size(*w);
            let two = (na.max(h + nb)).min(nb.max(h + na));
            let extra = if matches!(op, B::Shl | B::Shr | B::Sar) {
                1
            } else {
                0
            };
            two.max(2 * h + extra)
        }
        E::Un(_, w, a) => need(a).max(size(*w)),
        E::Zext(w, a) | E::Trunc(w, a) | E::Sext(_, w, a) => need(a).max(size(*w)),
        E::Select(w, c, a, b) => 2 * size(*w) + need(c).max(need(a).max(need(b)).saturating_sub(1)),
    }
}

/// Compile one function (rc-emit-native's contract); `limit` is the guest memory every access is
/// checked against, if they are checked.
pub(crate) fn compile(
    f: &Function,
    entries: &BTreeSet<u32>,
    opts: Options,
    limit: Option<u32>,
) -> Result<Compiled, Error> {
    let mut f = f.clone();
    rc_ir::opt::optimize(&mut f, |a| entries.contains(&a), opts.flags_at_return);
    for ins in &mut f.insns {
        remainders(&mut ins.stmts);
        hoist_calls(ins);
    }
    let mut g = Gen::new(&f, entries, limit);
    g.function();
    g.finish()
}

/// The low 32 bits of a 64-bit expression computed in 32 bits, where they do not depend on more.
fn low_half(e: &E) -> Option<E> {
    let word = |e: &E| match e.width() {
        W::B32 => e.clone(),
        _ => E::Zext(W::B32, Box::new(e.clone())),
    };
    if e.width() != W::B64 {
        return None;
    }
    let bin = |op, a, b| E::Bin(op, W::B32, Box::new(a), Box::new(b));
    match e {
        E::Const(_, v) => Some(E::Const(W::B32, v & 0xffff_ffff)),
        E::Tmp(..) => Some(E::Trunc(W::B32, Box::new(e.clone()))),
        E::Load(_, a) => Some(E::Load(W::B32, a.clone())),
        E::Un(op @ (U::Not | U::Neg), _, a) => Some(E::Un(*op, W::B32, Box::new(low_half(a)?))),
        E::Zext(_, a) if a.width() != W::B64 => Some(word(a)),
        E::Sext(W::B32, _, a) if a.width() == W::B32 => Some(a.as_ref().clone()),
        E::Sext(from, _, a) if from.bits() < 32 => Some(E::Sext(*from, W::B32, a.clone())),
        E::Bin(op @ (B::Add | B::Sub | B::And | B::Or | B::Xor | B::Mul), _, a, b) => {
            Some(bin(*op, low_half(a)?, low_half(b)?))
        }
        E::Bin(op @ (B::Shl | B::Shr | B::Sar), _, a, n) => {
            let k = konst(n, n.width()).filter(|k| *k < 32)?;
            let of = match (op, a.as_ref()) {
                (B::Shl, a) => low_half(a)?,
                (B::Shr, E::Zext(_, x)) if x.width() != W::B64 => word(x),
                (B::Sar, E::Sext(W::B32, _, x)) if x.width() == W::B32 => x.as_ref().clone(),
                _ => return None,
            };
            Some(bin(*op, of, E::Const(W::B8, k)))
        }
        _ => None,
    }
}

/// How many bits a 32-bit value may take at most.
fn most_bits(e: &E) -> u32 {
    let all = e.width().bits();
    match e {
        E::Const(w, v) => 64 - (v & w.mask()).leading_zeros(),
        E::Bin(op, ..) if is_cmp(*op) => 1,
        E::Flag(_) => 1,
        E::Bin(B::And, _, a, b) => most_bits(a).min(most_bits(b)),
        E::Bin(B::Or | B::Xor, _, a, b) => most_bits(a).max(most_bits(b)),
        E::Bin(B::Shr, w, a, n) => match konst(n, n.width()) {
            Some(n) if n < u64::from(w.bits()) => most_bits(a).saturating_sub(n as u32),
            _ => all,
        },
        E::Zext(_, a) => most_bits(a),
        E::Trunc(_, a) => most_bits(a).min(all),
        _ => all,
    }
}

/// Where control comes from elsewhere than the instruction before.
fn joins(f: &Function) -> BTreeSet<u32> {
    let mut out: BTreeSet<u32> = f.labels.iter().copied().collect();
    out.extend(f.continuations.iter().copied());
    out.insert(f.addr);
    for i in &f.insns {
        match &i.term {
            Term::Jump(t) | Term::Branch(_, t) => {
                out.insert(*t);
            }
            Term::JumpTable { cases, .. } => out.extend(cases.iter().copied()),
            Term::Call { ret, .. } | Term::CallIndirect { ret, .. } => {
                out.insert(*ret);
                out.insert(i.next());
            }
            _ => {}
        }
    }
    out
}

/// A guest address known by something: a constant, or a guest register's value plus an offset.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Near {
    At(u32),
    From(u8, i32),
}

impl Near {
    fn of(a: &E) -> Option<Near> {
        if let Some(k) = konst(a, W::B32) {
            return Some(Near::At(k as u32));
        }
        let base = |e: &E| match e {
            E::Reg(Reg { n, part: Part::D }) => Some(*n),
            _ => None,
        };
        match a {
            E::Reg(_) => Some(Near::From(base(a)?, 0)),
            E::Bin(op @ (B::Add | B::Sub), W::B32, x, k) => {
                let n = base(x)?;
                let k = konst(k, W::B32)? as u32 as i32;
                let k = if *op == B::Sub { k.wrapping_neg() } else { k };
                Some(Near::From(n, k))
            }
            _ => None,
        }
    }

    /// How far this address lies from `from`, if that is known.
    fn past(self, from: Near) -> Option<i32> {
        match (self, from) {
            (Near::At(a), Near::At(b)) => Some(a.wrapping_sub(b) as i32),
            (Near::From(n, a), Near::From(m, b)) if n == m => Some(a.wrapping_sub(b)),
            _ => None,
        }
    }

    /// After guest register `r` was set to `e`: the same address by its new value, if it is known.
    fn after(self, r: Reg, e: &E) -> Option<Near> {
        match self {
            Near::From(n, d) if n == r.n => match (r.part, Near::of(e)) {
                (Part::D, Some(Near::From(m, k))) if m == n => {
                    Some(Near::From(n, d.wrapping_sub(k)))
                }
                _ => None,
            },
            other => Some(other),
        }
    }

    /// Whether an access there takes more than one instruction without a register for it. (The
    /// value of a guest register is added to the memory's base by the access itself.)
    fn costs(self) -> bool {
        !matches!(self, Near::From(_, 0))
    }
}

/// The known guest addresses the statements access. `moved`: what each guest register's value has
/// grown by since the first (`None`: something else).
fn known_places(stmts: &[S], moved: &mut [Option<i32>; 8], out: &mut Vec<Near>) {
    fn note(a: &E, moved: &[Option<i32>; 8], out: &mut Vec<Near>) {
        match Near::of(a) {
            Some(Near::From(n, k)) if k != 0 => {
                if let Some(by) = moved[usize::from(n & 7)] {
                    out.push(Near::From(n, k.wrapping_add(by)));
                }
            }
            Some(at @ Near::At(_)) => out.push(at),
            _ => {}
        }
    }
    fn ex(e: &E, moved: &[Option<i32>; 8], out: &mut Vec<Near>) {
        match e {
            E::Load(w, a) => {
                if *w != W::B64 {
                    note(a, moved, out);
                }
                ex(a, moved, out);
            }
            E::Un(_, _, a) | E::Zext(_, a) | E::Sext(_, _, a) | E::Trunc(_, a) => ex(a, moved, out),
            E::Bin(_, _, a, b) | E::Mmx(_, a, b) => {
                ex(a, moved, out);
                ex(b, moved, out);
            }
            E::Select(_, c, a, b) => {
                ex(c, moved, out);
                ex(a, moved, out);
                ex(b, moved, out);
            }
            _ => {}
        }
    }
    for s in stmts {
        match s {
            S::Let(_, e) | S::SetFlag(_, e) | S::SetMm(_, e) => ex(e, moved, out),
            S::SetReg(r, e) => {
                ex(e, moved, out);
                let used = |n: &Near| matches!(n, Near::From(m, _) if *m == r.n);
                let by = &mut moved[usize::from(r.n & 7)];
                *by = match (r.part, Near::of(e)) {
                    (Part::D, Some(Near::From(n, k))) if n == r.n => by.map(|b| b.wrapping_add(k)),
                    // (Not used before: what counts is its value from here on.)
                    _ if by.is_some() && !out.iter().any(used) => Some(0),
                    _ => None,
                };
            }
            S::Store(a, v) => {
                if v.width() != W::B64 {
                    note(a, moved, out);
                }
                ex(a, moved, out);
                ex(v, moved, out);
            }
            _ => {}
        }
    }
}

/// A remainder after the quotient of the same two temporaries, from that quotient: the lifter makes
/// both of each division (dividing by 0 traps before).
fn remainders(stmts: &mut [S]) {
    let mut known: Vec<(E, E)> = Vec::new();
    for s in stmts {
        if let S::Let(_, e) | S::SetReg(_, e) | S::SetFlag(_, e) = s {
            of_quotients(e, &known);
        }
        if let S::Let(t, e) = s
            && let E::Bin(op @ (B::SDiv | B::UDiv), w, a, b) = &*e
            && matches!((a.as_ref(), b.as_ref()), (E::Tmp(..), E::Tmp(..)))
        {
            let rem = if *op == B::SDiv { B::SRem } else { B::URem };
            let product = E::Bin(B::Mul, *w, Box::new(E::Tmp(*w, *t)), b.clone());
            known.push((
                E::Bin(rem, *w, a.clone(), b.clone()),
                E::Bin(B::Sub, *w, a.clone(), Box::new(product)),
            ));
        }
    }
}

fn of_quotients(e: &mut E, known: &[(E, E)]) {
    if let Some(k) = known.iter().find(|k| k.0 == *e) {
        *e = k.1.clone();
        return;
    }
    match e {
        E::Load(_, a) | E::Un(_, _, a) | E::Zext(_, a) | E::Sext(_, _, a) | E::Trunc(_, a) => {
            of_quotients(a, known)
        }
        E::Bin(_, _, a, b) => {
            of_quotients(a, known);
            of_quotients(b, known);
        }
        _ => {}
    }
}

// ---- calls out of expressions ----

fn max_tmp(stmts: &[S], m: &mut u32) {
    fn ex(e: &E, m: &mut u32) {
        match e {
            E::Tmp(_, t) => *m = (*m).max(*t + 1),
            E::Load(_, a) | E::Un(_, _, a) | E::Zext(_, a) | E::Sext(_, _, a) | E::Trunc(_, a) => {
                ex(a, m)
            }
            E::Bin(_, _, a, b) | E::Mmx(_, a, b) => {
                ex(a, m);
                ex(b, m);
            }
            E::Select(_, c, a, b) => {
                ex(c, m);
                ex(a, m);
                ex(b, m);
            }
            _ => {}
        }
    }
    for s in stmts {
        match s {
            S::Let(t, e) => {
                *m = (*m).max(*t + 1);
                ex(e, m);
            }
            S::SetReg(_, e) | S::SetFlag(_, e) | S::BreakIf(e) | S::SetMm(_, e) => ex(e, m),
            S::Store(a, v) => {
                ex(a, m);
                ex(v, m);
            }
            S::If(c, b) => {
                ex(c, m);
                max_tmp(b, m);
            }
            S::Loop(b) => max_tmp(b, m),
            S::Fpu(op) => {
                if let Some(e) = op.operand() {
                    ex(e, m);
                }
            }
            _ => {}
        }
    }
}

fn term_max_tmp(t: &Term, m: &mut u32) {
    if let Term::Branch(e, _)
    | Term::CallIndirect { target: e, .. }
    | Term::JumpIndirect(e)
    | Term::JumpTable { target: e, .. } = t
    {
        max_tmp(&[S::BreakIf(e.clone())], m);
    }
}

/// Replace the parts of `e` that `pick` chooses by temporaries set before (`out`); `top`: `e`
/// itself stays.
fn hoist(e: &E, top: bool, pick: &dyn Fn(&E) -> bool, next: &mut u32, out: &mut Vec<S>) -> E {
    let mut h = |a: &E| hoist(a, false, pick, next, out);
    let e2 = match e {
        E::Load(w, a) => E::Load(*w, Box::new(h(a))),
        E::Bin(op, w, a, b) => E::Bin(*op, *w, Box::new(h(a)), Box::new(h(b))),
        E::Un(op, w, a) => E::Un(*op, *w, Box::new(h(a))),
        E::Zext(w, a) => E::Zext(*w, Box::new(h(a))),
        E::Trunc(w, a) => E::Trunc(*w, Box::new(h(a))),
        E::Sext(f, t, a) => E::Sext(*f, *t, Box::new(h(a))),
        E::Select(w, c, a, b) => E::Select(*w, Box::new(h(c)), Box::new(h(a)), Box::new(h(b))),
        E::Mmx(op, a, b) => E::Mmx(*op, Box::new(h(a)), Box::new(h(b))),
        e => e.clone(),
    };
    if !top && pick(&e2) {
        let t = *next;
        *next += 1;
        let w = e2.width();
        out.push(S::Let(t, e2));
        E::Tmp(w, t)
    } else {
        e2
    }
}

fn hoist_stmts(body: &mut Vec<S>, next: &mut u32) {
    let old = std::mem::take(body);
    for mut s in old {
        let mut pre = Vec::new();
        {
            let mut h = |e: &E, top: bool| hoist(e, top, &is_call, next, &mut pre);
            match &mut s {
                S::Let(_, e) | S::SetReg(_, e) | S::SetFlag(_, e) | S::SetMm(_, e) => {
                    *e = h(e, true)
                }
                S::BreakIf(e) => *e = h(e, false),
                S::Store(a, v) => {
                    *a = h(a, false);
                    *v = h(v, false);
                }
                S::If(c, _) => *c = h(c, false),
                S::Fpu(op) => fpu_rewrite(op, &mut |e| h(e, false)),
                _ => {}
            }
        }
        if let S::If(_, b) | S::Loop(b) = &mut s {
            hoist_stmts(b, next);
        }
        body.extend(pre);
        body.push(s);
    }
}

fn fpu_rewrite(op: &mut rc_ir::Fpu, f: &mut dyn FnMut(&E) -> E) {
    use rc_ir::{FLoc, Fpu};
    let loc = |l: &mut FLoc, f: &mut dyn FnMut(&E) -> E| match l {
        FLoc::St(_) => {}
        FLoc::F32(a) | FLoc::F64(a) | FLoc::F80(a) | FLoc::I16(a) | FLoc::I32(a) | FLoc::I64(a) => {
            *a = f(a)
        }
    };
    match op {
        Fpu::Load(l) | Fpu::Store { dst: l, .. } | Fpu::Compare { src: l, .. } => loc(l, f),
        Fpu::Arith { src, .. } => loc(src, f),
        Fpu::Ldcw(e) | Fpu::Stenv(e) | Fpu::Ldenv(e) | Fpu::Save(e) | Fpu::Rstor(e) => *e = f(e),
        _ => {}
    }
}

/// Every call-expression inside another expression becomes a temporary of its own.
fn hoist_calls(ins: &mut rc_ir::Insn) {
    let mut next = 0;
    max_tmp(&ins.stmts, &mut next);
    term_max_tmp(&ins.term, &mut next);
    hoist_stmts(&mut ins.stmts, &mut next);
    let mut pre = Vec::new();
    match &mut ins.term {
        Term::Branch(e, _)
        | Term::CallIndirect { target: e, .. }
        | Term::JumpIndirect(e)
        | Term::JumpTable { target: e, .. } => *e = hoist(e, false, &is_call, &mut next, &mut pre),
        _ => {}
    }
    ins.stmts.extend(pre);
}

/// The statement with its largest proper part (by size) computed first into a temporary;
/// `None` if it has no such part.
fn split(s: &S, next: &mut u32) -> Option<(Vec<S>, S)> {
    fn count(e: &E) -> usize {
        match e {
            E::Load(_, a) | E::Un(_, _, a) | E::Zext(_, a) | E::Sext(_, _, a) | E::Trunc(_, a) => {
                1 + count(a)
            }
            E::Bin(_, _, a, b) | E::Mmx(_, a, b) => 1 + count(a) + count(b),
            E::Select(_, c, a, b) => 1 + count(c) + count(a) + count(b),
            _ => 1,
        }
    }
    fn best<'a>(e: &'a E, top: bool, b: &mut Option<&'a E>) {
        let leaf = matches!(
            e,
            E::Const(..) | E::Tmp(..) | E::Reg(_) | E::Flag(_) | E::FsBase | E::FpuControl
        );
        if !top && !leaf && b.is_none_or(|x| count(e) > count(x)) {
            *b = Some(e);
        }
        match e {
            E::Load(_, a) | E::Un(_, _, a) | E::Zext(_, a) | E::Sext(_, _, a) | E::Trunc(_, a) => {
                best(a, false, b)
            }
            E::Bin(_, _, a, c) | E::Mmx(_, a, c) => {
                best(a, false, b);
                best(c, false, b);
            }
            E::Select(_, c, a, d) => {
                best(c, false, b);
                best(a, false, b);
                best(d, false, b);
            }
            _ => {}
        }
    }
    // The statement's own expressions; a store's two are both parts.
    let roots: Vec<(&E, bool)> = match s {
        S::Let(_, e) | S::SetReg(_, e) | S::SetFlag(_, e) | S::SetMm(_, e) => vec![(e, true)],
        S::BreakIf(e) | S::If(e, _) => vec![(e, true)],
        S::Store(a, v) => vec![(a, false), (v, false)],
        S::Fpu(op) => op.operand().map(|e| (e, false)).into_iter().collect(),
        _ => vec![],
    };
    let mut b = None;
    for (e, top) in roots {
        best(e, top, &mut b);
    }
    let target = b?.clone();
    let mut pre = Vec::new();
    let pick = |e: &E| *e == target;
    let mut done = false;
    let mut h = |e: &E, top: bool| {
        if done {
            return e.clone();
        }
        let r = hoist(e, top, &pick, next, &mut pre);
        done = !pre.is_empty();
        r
    };
    let s2 = match s {
        S::Let(t, e) => S::Let(*t, h(e, true)),
        S::SetReg(r, e) => S::SetReg(*r, h(e, true)),
        S::SetFlag(f, e) => S::SetFlag(*f, h(e, true)),
        S::SetMm(n, e) => S::SetMm(*n, h(e, true)),
        S::BreakIf(e) => S::BreakIf(h(e, true)),
        S::If(e, b) => S::If(h(e, true), b.clone()),
        S::Store(a, v) => {
            let a = h(a, false);
            let v = h(v, false);
            S::Store(a, v)
        }
        S::Fpu(op) => {
            let mut op = op.clone();
            fpu_rewrite(&mut op, &mut |e| h(e, false));
            S::Fpu(op)
        }
        _ => return None,
    };
    (!pre.is_empty()).then_some((pre, s2))
}

// ---- the code generator ----

struct Gen<'a> {
    a: Asm,
    f: &'a Function,
    entries: &'a BTreeSet<u32>,
    limit: Option<u32>,
    /// Free scratch registers (bit `i`: `POOL[i]`).
    free: u8,
    /// Temporaries whose value a free scratch register still holds (their slot holds it too),
    /// and of those the ones read by the statement being emitted (kept until it ends).
    cached: [Option<(u32, W)>; 4],
    locked: u8,
    /// The guest address whose host address a free scratch register still holds.
    near: [Option<Near>; 4],
    /// The known addresses the instructions from here on use, up to where control flow joins
    /// or a call goes out: worth a register when there is another one near.
    soon: Vec<Near>,
    /// Whether temporaries are read from their registers (off while a statement that needs
    /// those registers is emitted again).
    use_cache: bool,
    /// The statement being emitted needed more scratch registers than there are.
    overflow: bool,
    /// Why the function cannot be compiled, if it cannot.
    error: Option<String>,
    blocks: HashMap<u32, Label>,
    body: Label,
    loops: Vec<Label>,
    calls: Vec<Call>,
    traps: Vec<(u32, u32, String)>,
    trap_no: u32,
    /// The instruction being emitted.
    at: u32,
    /// Its temporaries' slots in the frame.
    slots: HashMap<(u32, W), i32>,
    max_slots: u32,
    next_tmp: u32,
    /// Words to patch with the frame's size (`sub sp`/`add sp`).
    frame_fix: Vec<u32>,
    oob: HashMap<R, Label>,
    unwind: Option<Label>,
}

/// The frame: the saved ebp of the last call (for unwinding) at 0, the temporaries from 8.
const EBP_SLOT: i32 = 0;
const SLOTS: i32 = 8;

struct Checkpoint {
    mark: Mark,
    cached: [Option<(u32, W)>; 4],
    locked: u8,
    near: [Option<Near>; 4],
    frame_fix: usize,
    calls: usize,
    traps: usize,
    trap_no: u32,
}

impl<'a> Gen<'a> {
    fn new(f: &'a Function, entries: &'a BTreeSet<u32>, limit: Option<u32>) -> Gen<'a> {
        let mut a = Asm::new();
        let body = a.label();
        Gen {
            a,
            f,
            entries,
            limit,
            free: ALL_FREE,
            cached: [None; 4],
            locked: 0,
            near: [None; 4],
            soon: Vec::new(),
            use_cache: true,
            overflow: false,
            error: None,
            blocks: HashMap::new(),
            body,
            loops: Vec::new(),
            calls: Vec::new(),
            traps: Vec::new(),
            trap_no: 0,
            at: f.addr,
            slots: HashMap::new(),
            max_slots: 0,
            next_tmp: 0,
            frame_fix: Vec::new(),
            oob: HashMap::new(),
            unwind: None,
        }
    }

    /// The function cannot be compiled (reported by [`Gen::finish`]).
    fn fail(&mut self, why: String) {
        self.overflow = false;
        self.free = ALL_FREE;
        self.error.get_or_insert(why);
    }

    fn finish(mut self) -> Result<Compiled, Error> {
        if let Some(e) = self.error.take() {
            return Err(Error(format!("function {:#010x}: {e}", self.f.addr)));
        }
        self.stubs();
        let frame = frame_size(SLOTS as u32 + 8 * self.max_slots);
        for &w in &self.frame_fix {
            let word = &mut self.a.words[w as usize];
            *word = (*word & !0xfff) | asm::imm(frame).expect("frame size");
        }
        let code = self
            .a
            .finish()
            .map_err(|e| Error(format!("function {:#010x}: {e}", self.f.addr)))?;
        Ok(Compiled {
            addr: self.f.addr,
            code,
            calls: self.calls,
            traps: self.traps,
        })
    }

    // ---- registers ----

    /// A free scratch register: one that holds nothing, else one whose cached temporary the
    /// statement does not read.
    fn alloc(&mut self) -> R {
        for pass in 0..2 {
            for (i, &r) in POOL.iter().enumerate() {
                let ok = self.free & (1 << i) != 0
                    && match pass {
                        0 => self.cached[i].is_none() && self.near[i].is_none(),
                        _ => self.locked & (1 << i) == 0,
                    };
                if ok {
                    self.free &= !(1 << i);
                    self.cached[i] = None;
                    self.near[i] = None;
                    return r;
                }
            }
        }
        self.overflow = true;
        R0
    }

    fn take(&mut self, r: R) {
        if let Some(i) = POOL.iter().position(|&p| p == r) {
            if self.free & (1 << i) == 0 || self.locked & (1 << i) != 0 {
                self.overflow = true;
            }
            self.free &= !(1 << i);
            self.cached[i] = None;
            self.near[i] = None;
        }
    }

    /// Forget the cached temporaries (control flow joins here, or a call clobbered them).
    fn uncache(&mut self) {
        self.cached = [None; 4];
        self.near = [None; 4];
        self.locked = 0;
    }

    fn release_r(&mut self, r: R) {
        if let Some(i) = POOL.iter().position(|&p| p == r) {
            self.free |= 1 << i;
        }
    }

    fn release(&mut self, v: V) {
        match v {
            V::R(r, true) => self.release_r(r),
            V::R(_, false) => {}
            V::P(lo, hi) => {
                self.release_r(lo);
                self.release_r(hi);
            }
        }
    }

    /// An owned register with the value of `v` (a borrowed one is copied).
    fn own(&mut self, v: V) -> R {
        match v {
            V::R(r, true) => r,
            V::R(r, false) => {
                let d = self.alloc();
                self.a.mov(d, Op2::Reg(r));
                d
            }
            V::P(lo, hi) => {
                self.release_r(hi);
                lo
            }
        }
    }

    /// The register a result goes to: `dst` if given, else `v`'s if owned, else a new one.
    fn dest(&mut self, v: V, dst: Option<R>) -> R {
        match (dst, v) {
            (Some(d), _) => d,
            (None, V::R(r, true)) => r,
            _ => self.alloc(),
        }
    }

    fn mask(&mut self, r: R, w: W) {
        match w {
            W::B8 => self.a.uxtb(r, r),
            W::B16 => self.a.uxth(r, r),
            _ => {}
        }
    }

    fn mov_k(&mut self, r: R, v: u32) {
        self.a.mov_imm(Cond::Al, r, v);
    }

    // ---- the frame ----

    fn slot(&mut self, t: u32, w: W) -> i32 {
        if let Some(&o) = self.slots.get(&(t, w)) {
            return o;
        }
        let k = self.slots.len() as u32;
        self.max_slots = self.max_slots.max(k + 1);
        let o = SLOTS + 8 * k as i32;
        self.slots.insert((t, w), o);
        o
    }

    fn frame_op(&mut self, op: Dp) {
        self.frame_fix.push(self.a.here());
        self.a.op(op, SP, SP, Op2::Imm(0));
    }

    /// Leave the body: free the frame, return to the caller.
    fn ret(&mut self) {
        self.frame_op(Dp::Add);
        self.a.ldr_post_inc(asm::PC, SP, 8);
    }

    // ---- the runtime ----

    fn spill(&mut self) {
        self.a.stm(C, GUEST);
    }

    fn reload(&mut self) {
        self.a.ldm(C, GUEST);
    }

    /// Call helper `idx` with `c` and `regs` in r1–r3 and `stack` (a 64-bit argument) on the
    /// stack. No scratch register may be in use but the arguments' (released by the caller).
    fn call(&mut self, idx: i32, regs: &[Word], stack: Option<(Word, Word)>) {
        if self.free != ALL_FREE {
            // Something else is live in the scratch registers: emit the statement again with
            // the call first.
            self.overflow = true;
        }
        self.uncache();
        self.a.push((1 << MEM) | (1 << C));
        let mut c_at = 4;
        if let Some((lo, hi)) = stack {
            let r = |w: Word, a: &mut Asm| match w {
                Word::Reg(r) => r,
                Word::K(k) => {
                    a.mov_imm(Cond::Al, R12, k);
                    R12
                }
            };
            let h = r(hi, &mut self.a);
            self.a.str_pre_dec(h, SP, 4);
            let l = r(lo, &mut self.a);
            self.a.str_pre_dec(l, SP, 4);
            c_at += 8;
        }
        // Registers into r1–r3 (a parallel move, r12 breaking cycles), then constants.
        let mut moves: Vec<(R, R)> = Vec::new();
        for (i, w) in regs.iter().enumerate() {
            if let Word::Reg(s) = w
                && *s != (i + 1) as R
            {
                moves.push(((i + 1) as R, *s));
            }
        }
        while !moves.is_empty() {
            if let Some(k) = moves
                .iter()
                .position(|&(d, _)| !moves.iter().any(|&(_, s)| s == d))
            {
                let (d, s) = moves.remove(k);
                self.a.mov(d, Op2::Reg(s));
            } else {
                let (_, s) = moves[0];
                self.a.mov(R12, Op2::Reg(s));
                for m in &mut moves {
                    if m.1 == s {
                        m.1 = R12;
                    }
                }
            }
        }
        for (i, w) in regs.iter().enumerate() {
            if let Word::K(k) = w {
                self.a.mov_imm(Cond::Al, (i + 1) as R, *k);
            }
        }
        self.a.ldr(R0, SP, c_at);
        self.a.ldr(R12, R0, layout::HELPERS);
        self.a.ldr(R12, R12, 4 * idx);
        self.a.blx(R12);
        if stack.is_some() {
            self.a.op(Dp::Add, SP, SP, Op2::Imm(8));
        }
        self.a.pop((1 << MEM) | (1 << C));
    }

    fn trap_call(&mut self, kind: u32, arg: u32) {
        self.spill();
        let at = self.at;
        self.call(
            helper::TRAP,
            &[Word::K(at), Word::K(kind), Word::K(arg)],
            None,
        );
    }

    // ---- guest memory ----

    /// The guest address `a` in a register, checked against the limit.
    fn address(&mut self, a: &E) -> V {
        if let Some(k) = konst(a, W::B32) {
            let r = self.alloc();
            self.mov_k(r, k as u32);
            if self.limit.is_some_and(|l| k as u32 >= l) {
                let l = self.oob_label(r);
                self.a.b(Cond::Al, l);
            }
            return V::R(r, true);
        }
        let v = self.eval_w(a, W::B32);
        let r = v.r();
        self.check(r);
        v
    }

    fn check(&mut self, r: R) {
        if let Some(limit) = self.limit {
            self.a.cmp(r, Op2::Imm(limit));
            let l = self.oob_label(r);
            self.a.b(Cond::Hs, l);
        }
    }

    /// Unchecked: an access of `w` at a known address as a host register (borrowed) and an
    /// offset, where one near it is there already or it is worth one: others near it follow.
    fn place(&mut self, w: W, a: &E, signed: bool) -> Option<(V, i32)> {
        if self.limit.is_some() || w == W::B64 || !self.use_cache {
            return None;
        }
        let most = if w == W::B16 || signed { 255 } else { 4095 };
        let at = Near::of(a).filter(|at| at.costs())?;
        let off = |to: Near, from: Near| to.past(from).filter(|d| d.unsigned_abs() <= most);
        for (i, &r) in POOL.iter().enumerate() {
            if self.free & (1 << i) != 0
                && let Some(d) = self.near[i].and_then(|n| off(at, n))
            {
                // (Kept from this statement's own allocations.)
                self.locked |= 1 << i;
                return Some((V::R(r, false), d));
            }
        }
        if self.soon.iter().filter(|&&s| off(s, at).is_some()).count() < 2 {
            return None;
        }
        let r = self.alloc();
        // (A register's value as it is: every offset from it is small then.)
        let (held, d) = match at {
            Near::At(k) => {
                self.mov_k(r, k);
                self.a.op(Dp::Add, r, r, Op2::Reg(MEM));
                (at, 0)
            }
            Near::From(n, d) if d.unsigned_abs() <= most => {
                self.a.op(Dp::Add, r, MEM, Op2::Reg(guest(n)));
                (Near::From(n, 0), d)
            }
            Near::From(..) => {
                let v = self.address(a);
                self.a.op(Dp::Add, r, MEM, Op2::Reg(v.r()));
                self.release(v);
                (at, 0)
            }
        };
        if let Some(i) = POOL.iter().position(|&p| p == r) {
            self.near[i] = Some(held);
            self.free |= 1 << i;
            self.locked |= 1 << i;
        }
        Some((V::R(r, false), d))
    }

    /// Guest register `r` was set to `e`: what is known by its value.
    fn moved(&mut self, r: Reg, e: &E) {
        for n in &mut self.near {
            *n = n.and_then(|n| n.after(r, e));
        }
    }

    fn oob_label(&mut self, r: R) -> Label {
        if let Some(&l) = self.oob.get(&r) {
            return l;
        }
        let l = self.a.label();
        self.oob.insert(r, l);
        l
    }

    fn load(&mut self, w: W, a: &E, dst: Option<R>) -> V {
        if let Some((at, off)) = self.place(w, a, false) {
            let d = dst.unwrap_or_else(|| self.alloc());
            match w {
                W::B8 => self.a.ldrb(d, at.r(), off),
                W::B16 => self.a.ldrh(d, at.r(), off),
                _ => self.a.ldr(d, at.r(), off),
            }
            return V::R(d, true);
        }
        let v = self.address(a);
        let ra = v.r();
        match w {
            W::B64 => {
                let rh = self.dest(v, None);
                self.a.op(Dp::Add, rh, MEM, Op2::Reg(ra));
                let lo = self.alloc();
                self.a.ldr(lo, rh, 0);
                self.a.ldr(rh, rh, 4);
                V::P(lo, rh)
            }
            _ => {
                let d = self.dest(v, dst);
                match w {
                    W::B8 => self.a.ldrb_r(d, MEM, ra),
                    W::B16 => self.a.ldrh_r(d, MEM, ra),
                    _ => self.a.ldr_r(d, MEM, ra),
                }
                if dst.is_some() {
                    self.release(v);
                }
                V::R(d, true)
            }
        }
    }

    /// A byte or halfword at `a` loaded with its sign, to 32 bits.
    fn load_signed(&mut self, w: W, a: &E, dst: Option<R>) -> V {
        if let Some((at, off)) = self.place(w, a, true) {
            let d = dst.unwrap_or_else(|| self.alloc());
            self.a.ldrs(w == W::B8, d, at.r(), off);
            return V::R(d, true);
        }
        let v = self.address(a);
        let d = self.dest(v, dst);
        self.a.ldrs_r(w == W::B8, d, MEM, v.r());
        if dst.is_some() {
            self.release(v);
        }
        V::R(d, true)
    }

    fn store(&mut self, a: &E, val: &E) {
        let w = val.width();
        if self.limit.is_none() && w != W::B64 && Near::of(a).is_some_and(Near::costs) {
            let v = self.eval_low(val, w);
            if let Some((at, off)) = self.place(w, a, false) {
                match w {
                    W::B8 => self.a.strb(v.r(), at.r(), off),
                    W::B16 => self.a.strh(v.r(), at.r(), off),
                    _ => self.a.str(v.r(), at.r(), off),
                }
            } else {
                let at = self.address(a);
                match w {
                    W::B8 => self.a.strb_r(v.r(), MEM, at.r()),
                    W::B16 => self.a.strh_r(v.r(), MEM, at.r()),
                    _ => self.a.str_r(v.r(), MEM, at.r()),
                }
                self.release(at);
            }
            self.release(v);
            return;
        }
        let (vv, va) = if need(a) > need(val) {
            let va = self.address(a);
            let vv = self.eval_low(val, w);
            (vv, va)
        } else {
            let vv = self.eval_low(val, w);
            let va = self.address(a);
            (vv, va)
        };
        let ra = va.r();
        match w {
            W::B64 => {
                let rh = self.dest(va, None);
                self.a.op(Dp::Add, rh, MEM, Op2::Reg(ra));
                let (lo, hi) = vv.pair();
                self.a.str(lo, rh, 0);
                self.a.str(hi, rh, 4);
                self.release_r(rh);
            }
            W::B8 => self.a.strb_r(vv.r(), MEM, ra),
            W::B16 => self.a.strh_r(vv.r(), MEM, ra),
            W::B32 => self.a.str_r(vv.r(), MEM, ra),
        }
        self.release(vv);
        self.release(va);
    }

    // ---- expressions ----

    /// `e` as a value of width `w` (zero-extended or truncated).
    fn eval_w(&mut self, e: &E, w: W) -> V {
        if w != W::B64 && e.width().bits() > w.bits() {
            if let Some(low) = low_half(e) {
                return self.eval_w(&low, w);
            }
            if e.width() == W::B32 && most_bits(e) <= w.bits() {
                return self.eval(e);
            }
        }
        let v = self.eval(e);
        self.fit(v, e.width(), w)
    }

    /// `e` as a value whose lowest `w` bits are right, whatever is above them: for what takes no more
    /// (a narrow store, a part of a register).
    fn eval_low(&mut self, e: &E, w: W) -> V {
        let (bits, all) = (w.bits(), e.width());
        if w == W::B64 || all == W::B64 {
            return self.eval_w(e, w);
        }
        if all.bits() < bits {
            return self.eval(e);
        }
        match e {
            E::Reg(r) if r.part != Part::H => V::R(guest(r.n), false),
            E::Trunc(_, a) | E::Zext(_, a) if a.width() != W::B64 && a.width().bits() >= bits => {
                self.eval_low(a, w)
            }
            E::Bin(op @ (B::Add | B::Sub | B::And | B::Or | B::Xor), n, a, b)
                if *n != W::B32 && a.width().bits() >= bits && b.width().bits() >= bits =>
            {
                let dp = match op {
                    B::Add => Dp::Add,
                    B::Sub => Dp::Sub,
                    B::And => Dp::And,
                    B::Or => Dp::Orr,
                    _ => Dp::Eor,
                };
                if let Some(k) = konst(b, *n).filter(|k| asm::imm(*k as u32).is_some()) {
                    let x = self.eval_low(a, w);
                    let d = self.dest(x, None);
                    self.a.op(dp, d, x.r(), Op2::Imm(k as u32));
                    return V::R(d, true);
                }
                let (x, y) = if need(b) > need(a) {
                    let y = self.eval_low(b, w);
                    (self.eval_low(a, w), y)
                } else {
                    let x = self.eval_low(a, w);
                    (x, self.eval_low(b, w))
                };
                let d = match (x, y) {
                    (V::R(r, true), _) | (_, V::R(r, true)) => r,
                    _ => self.alloc(),
                };
                self.a.op(dp, d, x.r(), Op2::Reg(y.r()));
                self.done2(x, y, d);
                V::R(d, true)
            }
            _ => self.eval(e),
        }
    }

    fn fit(&mut self, v: V, from: W, to: W) -> V {
        use std::cmp::Ordering::*;
        if from == to {
            return v;
        }
        if to == W::B64 {
            let lo = self.own(v);
            let hi = self.alloc();
            self.mov_k(hi, 0);
            return V::P(lo, hi);
        }
        if from == W::B64 {
            let (lo, hi) = v.pair();
            self.release_r(hi);
            self.mask(lo, to);
            return V::R(lo, true);
        }
        match from.bits().cmp(&to.bits()) {
            Less | Equal => v,
            Greater => {
                let d = self.dest(v, None);
                match to {
                    W::B8 => self.a.uxtb(d, v.r()),
                    _ => self.a.uxth(d, v.r()),
                }
                V::R(d, true)
            }
        }
    }

    /// Evaluate two operands (fitted to their widths), the one needing more registers first.
    fn two(&mut self, a: &E, wa: W, b: &E, wb: W) -> (V, V) {
        if need(b) > need(a) {
            let vb = self.eval_w(b, wb);
            let va = self.eval_w(a, wa);
            (va, vb)
        } else {
            let va = self.eval_w(a, wa);
            let vb = self.eval_w(b, wb);
            (va, vb)
        }
    }

    fn eval(&mut self, e: &E) -> V {
        self.eval_to(e, None)
    }

    /// Evaluate `e`; a 32-bit result goes to `dst` if given (a guest register).
    fn eval_to(&mut self, e: &E, dst: Option<R>) -> V {
        let v = match e {
            E::Const(W::B64, v) => {
                let lo = self.alloc();
                let hi = self.alloc();
                self.mov_k(lo, *v as u32);
                self.mov_k(hi, (*v >> 32) as u32);
                V::P(lo, hi)
            }
            E::Const(w, v) => {
                let r = dst.unwrap_or_else(|| self.alloc());
                self.mov_k(r, (v & w.mask()) as u32);
                V::R(r, true)
            }
            E::Tmp(w, t)
                if let Some(i) = self
                    .cached
                    .iter()
                    .position(|c| self.use_cache && *c == Some((*t, *w))) =>
            {
                // Still in a scratch register.
                self.locked |= 1 << i;
                V::R(POOL[i], false)
            }
            E::Tmp(w, t) => {
                let o = self.slot(*t, *w);
                if *w == W::B64 {
                    let lo = self.alloc();
                    let hi = self.alloc();
                    self.a.ldr(lo, SP, o);
                    self.a.ldr(hi, SP, o + 4);
                    V::P(lo, hi)
                } else {
                    let r = dst.unwrap_or_else(|| self.alloc());
                    self.a.ldr(r, SP, o);
                    V::R(r, true)
                }
            }
            E::Reg(r) => {
                let g = guest(r.n);
                match r.part {
                    Part::D => V::R(g, false),
                    p => {
                        let d = dst.unwrap_or_else(|| self.alloc());
                        match p {
                            Part::X => self.a.uxth(d, g),
                            Part::L => self.a.uxtb(d, g),
                            _ => self.a.ubfx(d, g, 8, 8),
                        }
                        V::R(d, true)
                    }
                }
            }
            E::Flag(f) => {
                let off = match rc_ir::flags::flag_index(*f) {
                    Some(i) => layout::FLAGS + i as i32,
                    None => layout::DF,
                };
                let d = dst.unwrap_or_else(|| self.alloc());
                self.a.ldrb(d, C, off);
                V::R(d, true)
            }
            E::FsBase => {
                let d = dst.unwrap_or_else(|| self.alloc());
                self.a.ldr(d, C, layout::FS_BASE);
                V::R(d, true)
            }
            E::FpuControl => {
                let d = dst.unwrap_or_else(|| self.alloc());
                self.a.ldrh(d, C, layout::FPU_CONTROL);
                V::R(d, true)
            }
            E::FpuStatus => {
                let d = dst.unwrap_or_else(|| self.alloc());
                let t = self.alloc();
                self.a.ldrh(d, C, layout::FPU_STATUS);
                self.a.ldrb(t, C, layout::TOP);
                self.a.op(Dp::Bic, d, d, Op2::Imm(0x3800));
                self.a.op(Dp::Orr, d, d, Op2::Sh(t, Shift::Lsl, 11));
                self.release_r(t);
                V::R(d, true)
            }
            E::Mm(n) => {
                let lo = self.alloc();
                let hi = self.alloc();
                let o = rc_mm(*n);
                self.a.ldr(lo, C, o);
                self.a.ldr(hi, C, o + 4);
                V::P(lo, hi)
            }
            E::Mmx(op, a, b) => {
                let (x, y) = self.two(a, W::B64, b, W::B64);
                self.call64(helper::MMX, mmx_index(*op), x, y)
            }
            E::Load(w, a) => self.load(*w, a, dst),
            E::Bin(op, w, a, b) => self.bin(*op, *w, a, b, dst),
            E::Un(op, w, a) => self.un(*op, *w, a, dst),
            E::Zext(to, a) | E::Trunc(to, a) if *to != W::B64 && a.width() == *to => {
                self.eval_to(a, dst)
            }
            E::Zext(W::B32, a) if a.width() != W::B64 => self.eval_to(a, dst),
            E::Trunc(W::B32, a) if let E::Tmp(W::B64, t) = a.as_ref() => {
                let o = self.slot(*t, W::B64);
                let r = dst.unwrap_or_else(|| self.alloc());
                self.a.ldr(r, SP, o);
                V::R(r, true)
            }
            E::Trunc(to, a) if a.width() == W::B64 && *to == W::B32 => match low_half(a) {
                Some(low) => self.eval_to(&low, dst),
                None => self.eval_w(a, *to),
            },
            E::Zext(to, a) | E::Trunc(to, a) => self.eval_w(a, *to),
            E::Sext(from, to, a) => self.sext(*from, *to, a, dst),
            E::Select(w, c, a, b) => self.select(*w, c, a, b),
        };
        if let Some(d) = dst
            && e.width() != W::B64
            && v.r() != d
        {
            self.a.mov(d, Op2::Reg(v.r()));
            self.release(v);
            return V::R(d, true);
        }
        v
    }

    /// `x op y` in 64 bits (`w`: the operands' width, for the helper): operands that fit 32 bits
    /// divided as doubles, which hold them and enough of the quotient to cut it off right; others,
    /// 0 and the one quotient that does not fit by the helper.
    fn divide(&mut self, op: B, w: W, x: V, y: V) -> V {
        let signed = matches!(op, B::SDiv | B::SRem);
        let ((xl, xh), (yl, yh)) = (x.pair(), y.pair());
        if signed && w != W::B64 {
            // (Narrower ones come zero-extended.)
            return self.call64(helper::DIV, div_code(op, w), x, y);
        }
        let slow = self.a.label();
        let done = self.a.label();
        if signed {
            self.a.cmp(xh, Op2::Sh(xl, Shift::Asr, 31));
            self.a
                .dp(Cond::Eq, Dp::Cmp, true, 0, yh, Op2::Sh(yl, Shift::Asr, 31));
            self.a.b(Cond::Ne, slow);
            self.a.cmp(xl, Op2::Imm(0x8000_0000));
            self.a.b(Cond::Eq, slow);
        } else {
            self.a.cmp(xh, Op2::Imm(0));
            self.a.dp(Cond::Eq, Dp::Cmp, true, 0, yh, Op2::Imm(0));
            self.a.b(Cond::Ne, slow);
        }
        self.a.cmp(yl, Op2::Imm(0));
        self.a.b(Cond::Eq, slow);
        self.a.fput(0, xl);
        self.a.fput(1, yl);
        let (from, to) = if signed {
            (Fun::FromI32, Fun::ToI32)
        } else {
            (Fun::FromU32, Fun::ToU32)
        };
        self.a.fun(Cond::Al, from, 0, 0);
        self.a.fun(Cond::Al, from, 1, 1);
        self.a.fop(Fop::Div, 0, 0, 1);
        self.a.fun(Cond::Al, to, 0, 0);
        // The result where the helper leaves it.
        let rem = matches!(op, B::SRem | B::URem);
        self.a.fget(xh, 0);
        if rem {
            self.a.mls(xh, xh, yl, xl);
        }
        self.a.mov(R0, Op2::Reg(xh));
        if signed {
            self.a.mov(R1, Op2::Sh(R0, Shift::Asr, 31));
        } else {
            self.mov_k(R1, 0);
        }
        self.a.b(Cond::Al, done);
        self.a.bind(slow);
        let v = self.call64(helper::DIV, div_code(op, w), x, y);
        self.a.bind(done);
        v
    }

    // ---- x87, in doubles ----

    /// The top of the stack's number in a new register.
    fn top(&mut self) -> R {
        let t = self.alloc();
        self.a.ldrb(t, C, layout::TOP);
        t
    }

    /// `st(i)` loaded into `f`, or stored from it, with the top's number in `t`.
    fn st(&mut self, store: bool, f: u8, t: R, i: u8) {
        let p = self.alloc();
        if i & 7 == 0 {
            self.a.op(Dp::Add, p, C, Op2::Sh(t, Shift::Lsl, 3));
        } else {
            self.a.op(Dp::Add, p, t, Op2::Imm(u32::from(i & 7)));
            self.a.op(Dp::And, p, p, Op2::Imm(7));
            self.a.op(Dp::Add, p, C, Op2::Sh(p, Shift::Lsl, 3));
        }
        if store {
            self.a.fstr(f, p, layout::ST);
        } else {
            self.a.fldr(f, p, layout::ST);
        }
        self.release_r(p);
    }

    /// The tag of register `t` set (free) or cleared.
    fn tag(&mut self, t: R, free: bool) {
        let (tags, three) = (self.alloc(), self.alloc());
        self.a.ldrh(tags, C, layout::FPU_TAG);
        self.mov_k(three, 3);
        // (Shifted by the number twice: by twice the number.)
        self.a.mov(three, Op2::ShR(three, Shift::Lsl, t));
        self.a.mov(three, Op2::ShR(three, Shift::Lsl, t));
        let op = if free { Dp::Orr } else { Dp::Bic };
        self.a.op(op, tags, tags, Op2::Reg(three));
        self.a.strh(tags, C, layout::FPU_TAG);
        self.release_r(three);
        self.release_r(tags);
    }

    fn push_st(&mut self, f: u8) {
        let t = self.top();
        self.a.op(Dp::Sub, t, t, Op2::Imm(1));
        self.a.op(Dp::And, t, t, Op2::Imm(7));
        self.a.strb(t, C, layout::TOP);
        self.st(true, f, t, 0);
        self.tag(t, false);
        self.release_r(t);
    }

    /// Popped; `t` is the top's number, and the new one after.
    fn pop_st(&mut self, t: R) {
        self.tag(t, true);
        self.a.op(Dp::Add, t, t, Op2::Imm(1));
        self.a.op(Dp::And, t, t, Op2::Imm(7));
        self.a.strb(t, C, layout::TOP);
    }

    /// `f` rounded to single precision when the control word asks for it.
    fn precision(&mut self, f: u8) {
        let t = self.alloc();
        self.a.ldrh(t, C, layout::FPU_CONTROL);
        self.a.tst(t, Op2::Imm(0x300));
        self.a.fun(Cond::Eq, Fun::ToSingle, f, f);
        self.a.fun(Cond::Eq, Fun::ToDouble, f, f);
        self.release_r(t);
    }

    /// An operand into `f`; false if it is of a kind left to the helper. (Loaded as integers: a
    /// guest address need not be aligned.)
    fn operand(&mut self, f: u8, l: &rc_ir::FLoc) -> bool {
        use rc_ir::FLoc;
        match l {
            FLoc::St(i) => {
                let t = self.top();
                self.st(false, f, t, *i);
                self.release_r(t);
            }
            FLoc::F32(a) | FLoc::I32(a) => {
                let v = self.load(W::B32, a, None);
                self.a.fput(f, v.r());
                self.release(v);
                let how = if matches!(l, FLoc::F32(_)) {
                    Fun::ToDouble
                } else {
                    Fun::FromI32
                };
                self.a.fun(Cond::Al, how, f, f);
            }
            FLoc::I16(a) => {
                let v = self.load_signed(W::B16, a, None);
                self.a.fput(f, v.r());
                self.release(v);
                self.a.fun(Cond::Al, Fun::FromI32, f, f);
            }
            FLoc::F64(a) => {
                let v = self.load(W::B64, a, None);
                let (lo, hi) = v.pair();
                self.a.fput2(f, lo, hi);
                self.release(v);
            }
            FLoc::F80(_) | FLoc::I64(_) => return false,
        }
        true
    }

    /// An x87 operation done here (`rc_runtime::native`'s `h_fpu` and `x87.rs` in the same steps),
    /// if it is a common one.
    fn x87(&mut self, op: &rc_ir::Fpu) -> bool {
        use rc_ir::{FArith, FConst, FLoc, FUnary, Fpu};
        match op {
            Fpu::Load(l) => {
                if !self.operand(0, l) {
                    return false;
                }
                self.push_st(0);
            }
            Fpu::Const(k @ (FConst::One | FConst::Zero)) => {
                if *k == FConst::One {
                    self.a.fone(0);
                } else {
                    let z = self.alloc();
                    self.mov_k(z, 0);
                    self.a.fput2(0, z, z);
                    self.release_r(z);
                }
                self.push_st(0);
            }
            Fpu::Store { dst, pop } => {
                if let FLoc::I32(a) | FLoc::I64(a) = dst {
                    self.store_integer(op, a, matches!(dst, FLoc::I64(_)), *pop);
                    return true;
                }
                if !matches!(dst, FLoc::St(_) | FLoc::F32(_) | FLoc::F64(_)) {
                    return false;
                }
                let t = self.top();
                self.st(false, 0, t, 0);
                if let FLoc::St(i) = dst {
                    self.st(true, 0, t, *i);
                }
                self.release_r(t);
                match dst {
                    FLoc::F32(a) => {
                        self.a.fun(Cond::Al, Fun::ToSingle, 0, 0);
                        let at = self.address(a);
                        let v = self.alloc();
                        self.a.fget(v, 0);
                        self.a.str_r(v, MEM, at.r());
                        self.release_r(v);
                        self.release(at);
                    }
                    FLoc::F64(a) => {
                        let at = self.address(a);
                        let h = self.dest(at, None);
                        self.a.op(Dp::Add, h, MEM, Op2::Reg(at.r()));
                        let (lo, hi) = (self.alloc(), self.alloc());
                        self.a.fget2(lo, hi, 0);
                        self.a.str(lo, h, 0);
                        self.a.str(hi, h, 4);
                        for r in [lo, hi, h] {
                            self.release_r(r);
                        }
                    }
                    _ => {}
                }
                if *pop {
                    let t = self.top();
                    self.pop_st(t);
                    self.release_r(t);
                }
            }
            Fpu::Arith { op, dst, src, pop } => {
                if !self.operand(1, src) {
                    return false;
                }
                let t = self.top();
                self.st(false, 0, t, *dst);
                match op {
                    FArith::Add => self.a.fop(Fop::Add, 0, 0, 1),
                    FArith::Mul => self.a.fop(Fop::Mul, 0, 0, 1),
                    FArith::Sub => self.a.fop(Fop::Sub, 0, 0, 1),
                    FArith::SubR => self.a.fop(Fop::Sub, 0, 1, 0),
                    FArith::Div => self.a.fop(Fop::Div, 0, 0, 1),
                    FArith::DivR => self.a.fop(Fop::Div, 0, 1, 0),
                }
                self.precision(0);
                self.st(true, 0, t, *dst);
                if *pop {
                    self.pop_st(t);
                }
                self.release_r(t);
            }
            Fpu::Unary(u @ (FUnary::Chs | FUnary::Abs | FUnary::Sqrt)) => {
                let t = self.top();
                self.st(false, 0, t, 0);
                let how = match u {
                    FUnary::Chs => Fun::Neg,
                    FUnary::Abs => Fun::Abs,
                    _ => Fun::Sqrt,
                };
                self.a.fun(Cond::Al, how, 0, 0);
                if *u == FUnary::Sqrt {
                    self.precision(0);
                }
                self.st(true, 0, t, 0);
                self.release_r(t);
            }
            Fpu::Compare { src, pops } => {
                if !self.operand(1, src) {
                    return false;
                }
                let t = self.top();
                self.st(false, 0, t, 0);
                let (cc, was) = (self.alloc(), self.alloc());
                self.a.ldrh(was, C, layout::FPU_STATUS);
                self.a.op(Dp::Bic, was, was, Op2::Imm(0x4700));
                self.mov_k(cc, 0);
                self.a.fcmp(0, 1);
                self.a.mov_if(Cond::Mi, cc, Op2::Imm(0x100));
                self.a.mov_if(Cond::Eq, cc, Op2::Imm(0x4000));
                self.a.mov_if(Cond::Vs, cc, Op2::Imm(0x4500));
                self.a.op(Dp::Orr, was, was, Op2::Reg(cc));
                self.a.strh(was, C, layout::FPU_STATUS);
                self.release_r(cc);
                self.release_r(was);
                for _ in 0..*pops {
                    self.pop_st(t);
                }
                self.release_r(t);
            }
            Fpu::Xch(i) => {
                let t = self.top();
                self.st(false, 0, t, 0);
                self.st(false, 1, t, *i);
                self.st(true, 1, t, 0);
                self.st(true, 0, t, *i);
                self.release_r(t);
            }
            Fpu::Ldcw(e) => {
                let v = self.eval_w(e, W::B32);
                self.a.strh(v.r(), C, layout::FPU_CONTROL);
                self.release(v);
            }
            _ => return false,
        }
        true
    }

    /// `st(0)` stored as an integer of 32 (or 64) bits, rounded to nearest or cut off as the
    /// control word says; the other roundings, NaN and what does not fit 32 bits by the helper.
    fn store_integer(&mut self, op: &rc_ir::Fpu, a: &E, wide: bool, pop: bool) {
        let at = self.address(a);
        let slow = self.a.label();
        let done = self.a.label();
        let t = self.top();
        self.st(false, 0, t, 0);
        self.release_r(t);
        let (v, u) = (self.alloc(), self.alloc());
        self.a.ldrh(u, C, layout::FPU_CONTROL);
        self.a.op(Dp::And, u, u, Op2::Imm(0xc00));
        self.a.fun(Cond::Al, Fun::ToNearestI32, 1, 0);
        self.a.cmp(u, Op2::Imm(0xc00));
        self.a.fun(Cond::Eq, Fun::ToI32, 1, 0);
        self.a.dp(Cond::Ne, Dp::Cmp, true, 0, u, Op2::Imm(0));
        self.a.b(Cond::Ne, slow);
        self.a.fcmp(0, 0);
        self.a.b(Cond::Vs, slow);
        self.a.fget(v, 1);
        // The least and the largest stand for what does not fit, too.
        self.a.ops(Dp::Add, u, v, Op2::Imm(1));
        self.a.b(Cond::Vs, slow);
        self.a.ops(Dp::Sub, u, v, Op2::Imm(1));
        self.a.b(Cond::Vs, slow);
        if wide {
            self.a.op(Dp::Add, u, MEM, Op2::Reg(at.r()));
            self.a.str(v, u, 0);
            self.a.mov(v, Op2::Sh(v, Shift::Asr, 31));
            self.a.str(v, u, 4);
        } else {
            self.a.str_r(v, MEM, at.r());
        }
        self.release_r(v);
        self.release_r(u);
        self.release(at);
        if pop {
            let t = self.top();
            self.pop_st(t);
            self.release_r(t);
        }
        self.a.b(Cond::Al, done);
        self.a.bind(slow);
        let (code, _) = fpu::encode(op);
        self.call(helper::FPU, &[Word::K(code), Word::Reg(at.r())], None);
        self.a.bind(done);
        self.uncache();
    }

    /// A helper taking `(c, op, a: u64, b: u64)` and returning a u64.
    fn call64(&mut self, idx: i32, op: u32, x: V, y: V) -> V {
        let (xl, xh) = x.pair();
        let (yl, yh) = y.pair();
        self.release(x);
        self.release(y);
        self.call(
            idx,
            &[Word::K(op), Word::Reg(xl), Word::Reg(xh)],
            Some((Word::Reg(yl), Word::Reg(yh))),
        );
        self.take(R0);
        self.take(R1);
        V::P(R0, R1)
    }

    fn sext(&mut self, from: W, to: W, a: &E, dst: Option<R>) -> V {
        if to == W::B32 && from.bits() < 32 {
            if let E::Load(w, at) = a
                && *w == from
            {
                return self.load_signed(from, at, dst);
            }
            // (What lies above `from` in the value does not matter.)
            let v = match a {
                E::Trunc(_, x) if x.width() == W::B32 => self.eval(x),
                a => self.eval_w(a, from),
            };
            let d = self.dest(v, dst);
            self.sext_in(d, v.r(), from);
            if d != v.r() {
                self.release(v);
            }
            return V::R(d, true);
        }
        let v = self.eval_w(a, from);
        if from.bits() >= to.bits() {
            return self.fit(v, from, to);
        }
        let ext = |g: &mut Gen, v: V| -> R {
            match from {
                W::B32 => g.own(v),
                _ => {
                    let d = g.dest(v, None);
                    if from == W::B8 {
                        g.a.sxtb(d, v.r());
                    } else {
                        g.a.sxth(d, v.r());
                    }
                    d
                }
            }
        };
        let lo = ext(self, v);
        if to == W::B64 {
            let hi = self.alloc();
            self.a.mov(hi, Op2::Sh(lo, Shift::Asr, 31));
            V::P(lo, hi)
        } else {
            self.mask(lo, to);
            V::R(lo, true)
        }
    }

    fn select(&mut self, w: W, c: &E, a: &E, b: &E) -> V {
        let leaf = |e: &E| matches!(e, E::Const(..) | E::Tmp(..) | E::Reg(_) | E::Flag(_));
        let (x, y, cc) = if leaf(a) && leaf(b) {
            // The condition first: loading the operands does not touch the flags.
            let cc = self.cond(c);
            let x = self.eval_w(a, w);
            let y = self.eval_w(b, w);
            (x, y, cc)
        } else {
            let (x, y) = self.two(a, w, b, w);
            let cc = self.cond(c);
            (x, y, cc)
        };
        let x = match x {
            V::R(..) => V::R(self.own(x), true),
            p => p,
        };
        match cc {
            Cc::Always => {}
            Cc::Never => {
                self.release(x);
                return match y {
                    V::R(..) => V::R(self.own(y), true),
                    p => p,
                };
            }
            Cc::C(cond) => match (x, y) {
                (V::P(xl, xh), V::P(yl, yh)) => {
                    self.a.mov_if(cond.invert(), xl, Op2::Reg(yl));
                    self.a.mov_if(cond.invert(), xh, Op2::Reg(yh));
                }
                _ => self.a.mov_if(cond.invert(), x.r(), Op2::Reg(y.r())),
            },
        }
        self.release(y);
        x
    }

    /// A 0/1 value of a condition.
    fn materialize(&mut self, cc: Cc, dst: Option<R>) -> V {
        let d = dst.unwrap_or_else(|| self.alloc());
        match cc {
            Cc::Always => self.mov_k(d, 1),
            Cc::Never => self.mov_k(d, 0),
            Cc::C(c) => {
                self.mov_k(d, 0);
                self.a.mov_if(c, d, Op2::Imm(1));
            }
        }
        V::R(d, true)
    }

    fn bin(&mut self, op: B, w: W, a: &E, b: &E, dst: Option<R>) -> V {
        if is_cmp(op) {
            let cc = self.cmp(op, w, a, b);
            return self.materialize(cc, dst);
        }
        if is_div(op) {
            let x = self.eval_w(a, w);
            let x = self.fit(x, w, W::B64);
            let y = self.eval_w(b, w);
            let y = self.fit(y, w, W::B64);
            let v = self.divide(op, w, x, y);
            return if w == W::B64 {
                v
            } else {
                self.fit(v, W::B64, w)
            };
        }
        if matches!(op, B::Shl | B::Shr | B::Sar) {
            return if w == W::B64 {
                self.shift64(op, a, b)
            } else {
                self.shift(op, w, a, b, dst)
            };
        }
        if w == W::B64 {
            return self.bin64(op, a, b);
        }
        let dp = match op {
            B::Add => Dp::Add,
            B::Sub => Dp::Sub,
            B::And => Dp::And,
            B::Or => Dp::Orr,
            B::Xor => Dp::Eor,
            _ => {
                // Mul.
                let (x, y) = self.two(a, w, b, w);
                let d = match (dst, x, y) {
                    (Some(d), ..) => d,
                    (None, V::R(r, true), _) | (None, _, V::R(r, true)) => r,
                    _ => self.alloc(),
                };
                self.a.mul(d, x.r(), y.r());
                self.done2(x, y, d);
                self.mask(d, w);
                return V::R(d, true);
            }
        };
        let dirty = matches!(op, B::Add | B::Sub) && w != W::B32;
        // An immediate operand.
        let imm_form = |op: B, k: u32| -> Option<(Dp, u32)> {
            let neg = k.wrapping_neg();
            match op {
                B::Add if asm::imm(k).is_some() => Some((Dp::Add, k)),
                B::Add if asm::imm(neg).is_some() => Some((Dp::Sub, neg)),
                B::Sub if asm::imm(k).is_some() => Some((Dp::Sub, k)),
                B::Sub if asm::imm(neg).is_some() => Some((Dp::Add, neg)),
                B::And if asm::imm(k).is_some() => Some((Dp::And, k)),
                B::And if asm::imm(!k).is_some() => Some((Dp::Bic, !k)),
                B::Or if asm::imm(k).is_some() => Some((Dp::Orr, k)),
                B::Xor if asm::imm(k).is_some() => Some((Dp::Eor, k)),
                _ => None,
            }
        };
        // Nothing added; a sign bit's `and 1`.
        if w == W::B32
            && a.width() == w
            && konst(b, w) == Some(0)
            && matches!(op, B::Add | B::Sub | B::Or | B::Xor)
        {
            return self.eval_to(a, dst);
        }
        if op == B::And && a.width() != W::B64 && konst(b, w) == Some(1) && most_bits(a) == 1 {
            return self.eval_to(a, dst);
        }
        let commutes = !matches!(op, B::Sub);
        let kb = konst(b, w).and_then(|k| imm_form(op, k as u32));
        let ka = konst(a, w).and_then(|k| {
            if commutes {
                imm_form(op, k as u32)
            } else {
                asm::imm(k as u32).map(|_| (Dp::Rsb, k as u32))
            }
        });
        let (var, form) = match (kb, ka) {
            (Some(f), _) => (Some(a), Some(f)),
            (None, Some(f)) => (Some(b), Some(f)),
            _ => (None, None),
        };
        if let (Some(e), Some((dp, k))) = (var, form) {
            let x = self.eval_w(e, w);
            let d = self.dest(x, dst);
            self.a.op(dp, d, x.r(), Op2::Imm(k));
            if dst.is_some() || d != x.r() {
                self.release(x);
            }
            if dirty {
                self.mask(d, w);
            }
            return V::R(d, true);
        }
        // One operand shifted by a constant: in the same instruction.
        let shifted = |e: &E| match e {
            E::Bin(s @ (B::Shl | B::Shr | B::Sar), W::B32, x, n) if w == W::B32 => {
                let n = konst(n, n.width()).filter(|n| (1..32).contains(n))?;
                let s = match s {
                    B::Shl => Shift::Lsl,
                    B::Shr => Shift::Lsr,
                    _ => Shift::Asr,
                };
                Some((x.as_ref().clone(), s, n as u32))
            }
            _ => None,
        };
        let form = match (shifted(b), shifted(a)) {
            (Some(s), _) => Some((dp, a, s)),
            (None, Some(s)) if commutes => Some((dp, b, s)),
            (None, Some(s)) => Some((Dp::Rsb, b, s)),
            _ => None,
        };
        if let Some((dp, plain, (e, s, n))) = form {
            let (x, y) = self.two(plain, w, &e, w);
            let d = match (dst, x, y) {
                (Some(d), ..) => d,
                (None, V::R(r, true), _) | (None, _, V::R(r, true)) => r,
                _ => self.alloc(),
            };
            self.a.op(dp, d, x.r(), Op2::Sh(y.r(), s, n));
            self.done2(x, y, d);
            return V::R(d, true);
        }
        let (x, y) = self.two(a, w, b, w);
        let d = match (dst, x, y) {
            (Some(d), ..) => d,
            (None, V::R(r, true), _) | (None, _, V::R(r, true)) => r,
            _ => self.alloc(),
        };
        self.a.op(dp, d, x.r(), Op2::Reg(y.r()));
        self.done2(x, y, d);
        if dirty {
            self.mask(d, w);
        }
        V::R(d, true)
    }

    /// Release two operands, but not the register the result went to.
    fn done2(&mut self, x: V, y: V, d: R) {
        for v in [x, y] {
            match v {
                V::R(r, true) if r == d => {}
                v => self.release(v),
            }
        }
    }

    fn bin64(&mut self, op: B, a: &E, b: &E) -> V {
        // 32 × 32 → 64 multiplies.
        if op == B::Mul {
            let half = |e: &E| -> Option<(bool, E)> {
                match e {
                    E::Zext(W::B64, x) if x.width().bits() <= 32 => {
                        Some((false, x.as_ref().clone().zext(W::B32)))
                    }
                    E::Sext(from, W::B64, x) if from.bits() <= 32 => {
                        Some((true, E::Sext(*from, W::B32, x.clone()).sext(W::B32)))
                    }
                    _ => None,
                }
            };
            if let (Some((sa, xa)), Some((sb, xb))) = (half(a), half(b))
                && sa == sb
            {
                let (x, y) = self.two(&xa, W::B32, &xb, W::B32);
                let (lo, hi) = match (x, y) {
                    (V::R(p, true), V::R(q, true)) => (p, q),
                    _ => {
                        let lo = self.alloc();
                        let hi = self.alloc();
                        (lo, hi)
                    }
                };
                self.a.mull(sa, lo, hi, x.r(), y.r());
                for v in [x, y] {
                    if !matches!(v, V::R(r, true) if r == lo || r == hi) {
                        self.release(v);
                    }
                }
                return V::P(lo, hi);
            }
        }
        let (x, y) = self.two(a, W::B64, b, W::B64);
        let ((xl, xh), (yl, yh)) = (x.pair(), y.pair());
        let r = match op {
            B::Add => {
                self.a.ops(Dp::Add, xl, xl, Op2::Reg(yl));
                self.a.op(Dp::Adc, xh, xh, Op2::Reg(yh));
                x
            }
            B::Sub => {
                self.a.ops(Dp::Sub, xl, xl, Op2::Reg(yl));
                self.a.op(Dp::Sbc, xh, xh, Op2::Reg(yh));
                x
            }
            B::And | B::Or | B::Xor => {
                let dp = match op {
                    B::And => Dp::And,
                    B::Or => Dp::Orr,
                    _ => Dp::Eor,
                };
                self.a.op(dp, xl, xl, Op2::Reg(yl));
                self.a.op(dp, xh, xh, Op2::Reg(yh));
                x
            }
            _ => {
                // Mul: xh*yl + xl*yh into the high word, then the low words' full product.
                self.a.mul(xh, xh, yl);
                self.a.mla(xh, xl, yh, xh);
                self.a.mull(false, yl, yh, xl, yl);
                self.a.op(Dp::Add, yh, yh, Op2::Reg(xh));
                self.release(x);
                return y;
            }
        };
        self.release(y);
        r
    }

    fn shift(&mut self, op: B, w: W, a: &E, b: &E, dst: Option<R>) -> V {
        let bits = w.bits();
        let sh = match op {
            B::Shl => Shift::Lsl,
            B::Shr => Shift::Lsr,
            _ => Shift::Asr,
        };
        if let E::Const(_, n) = b {
            let x = self.eval_w(a, w);
            let n = *n;
            if n == 0 {
                return x;
            }
            let n = if n >= u64::from(bits) {
                if op != B::Sar {
                    self.release(x);
                    let d = dst.unwrap_or_else(|| self.alloc());
                    self.mov_k(d, 0);
                    return V::R(d, true);
                }
                bits - 1
            } else {
                n as u32
            };
            let d = self.dest(x, dst);
            let src = if op == B::Sar && w != W::B32 {
                self.sext_in(d, x.r(), w);
                d
            } else {
                x.r()
            };
            if n != 0 {
                self.a.mov(d, Op2::Sh(src, sh, n));
            } else if d != src {
                self.a.mov(d, Op2::Reg(src));
            }
            if dst.is_some() || d != x.r() {
                self.release(x);
            }
            if op != B::Shr {
                self.mask(d, w);
            }
            return V::R(d, true);
        }
        let wide = b.width() != W::B8;
        let (x, n) = self.two(a, w, b, b.width());
        let n = self.fit(n, b.width(), W::B32);
        let d = match (dst, x) {
            (Some(d), _) => d,
            (None, V::R(r, true)) => r,
            _ => self.alloc(),
        };
        let src = if op == B::Sar && w != W::B32 {
            self.sext_in(d, x.r(), w);
            d
        } else {
            x.r()
        };
        if wide {
            self.a.cmp(n.r(), Op2::Imm(bits));
        }
        self.a.mov(d, Op2::ShR(src, sh, n.r()));
        if wide {
            match op {
                B::Sar => self.a.mov_if(Cond::Hs, d, Op2::Sh(src, Shift::Asr, 31)),
                _ => self.a.mov_if(Cond::Hs, d, Op2::Imm(0)),
            }
        }
        if !matches!(x, V::R(r, true) if r == d) {
            self.release(x);
        }
        self.release(n);
        if op != B::Shr {
            self.mask(d, w);
        }
        V::R(d, true)
    }

    /// `d = s` sign-extended from `w`.
    fn sext_in(&mut self, d: R, s: R, w: W) {
        match w {
            W::B8 => self.a.sxtb(d, s),
            W::B16 => self.a.sxth(d, s),
            _ => {
                if d != s {
                    self.a.mov(d, Op2::Reg(s));
                }
            }
        }
    }

    fn shift64(&mut self, op: B, a: &E, b: &E) -> V {
        if let E::Const(_, n) = b {
            let x = self.eval_w(a, W::B64);
            let (lo, hi) = x.pair();
            let n = if *n >= 64 {
                if op != B::Sar {
                    self.mov_k(lo, 0);
                    self.mov_k(hi, 0);
                    return x;
                }
                63
            } else {
                *n as u32
            };
            match (op, n) {
                (_, 0) => {}
                (B::Shl, 1..=31) => {
                    self.a.mov(hi, Op2::Sh(hi, Shift::Lsl, n));
                    self.a.op(Dp::Orr, hi, hi, Op2::Sh(lo, Shift::Lsr, 32 - n));
                    self.a.mov(lo, Op2::Sh(lo, Shift::Lsl, n));
                }
                (B::Shl, _) => {
                    if n == 32 {
                        self.a.mov(hi, Op2::Reg(lo));
                    } else {
                        self.a.mov(hi, Op2::Sh(lo, Shift::Lsl, n - 32));
                    }
                    self.mov_k(lo, 0);
                }
                (_, 1..=31) => {
                    let s = if op == B::Sar { Shift::Asr } else { Shift::Lsr };
                    self.a.mov(lo, Op2::Sh(lo, Shift::Lsr, n));
                    self.a.op(Dp::Orr, lo, lo, Op2::Sh(hi, Shift::Lsl, 32 - n));
                    self.a.mov(hi, Op2::Sh(hi, s, n));
                }
                (_, _) => {
                    let s = if op == B::Sar { Shift::Asr } else { Shift::Lsr };
                    if n == 32 {
                        self.a.mov(lo, Op2::Reg(hi));
                    } else {
                        self.a.mov(lo, Op2::Sh(hi, s, n - 32));
                    }
                    if op == B::Sar {
                        self.a.mov(hi, Op2::Sh(hi, Shift::Asr, 31));
                    } else {
                        self.mov_k(hi, 0);
                    }
                }
            }
            return x;
        }
        let wide = b.width() != W::B8;
        let (x, n) = self.two(a, W::B64, b, b.width());
        let n = self.fit(n, b.width(), W::B32);
        let c = self.own(n);
        let (lo, hi) = x.pair();
        if wide {
            // Counts from 64 up all shift everything out; keep them below 256.
            self.a.cmp(c, Op2::Imm(255));
            self.a.mov_if(Cond::Hi, c, Op2::Imm(255));
        }
        let t = self.alloc();
        match op {
            B::Shl => {
                self.a.mov(hi, Op2::ShR(hi, Shift::Lsl, c));
                self.a.op(Dp::Sub, t, c, Op2::Imm(32));
                self.a.op(Dp::Orr, hi, hi, Op2::ShR(lo, Shift::Lsl, t));
                self.a.op(Dp::Rsb, t, c, Op2::Imm(32));
                self.a.op(Dp::Orr, hi, hi, Op2::ShR(lo, Shift::Lsr, t));
                self.a.mov(lo, Op2::ShR(lo, Shift::Lsl, c));
            }
            B::Shr => {
                self.a.mov(lo, Op2::ShR(lo, Shift::Lsr, c));
                self.a.op(Dp::Sub, t, c, Op2::Imm(32));
                self.a.op(Dp::Orr, lo, lo, Op2::ShR(hi, Shift::Lsr, t));
                self.a.op(Dp::Rsb, t, c, Op2::Imm(32));
                self.a.op(Dp::Orr, lo, lo, Op2::ShR(hi, Shift::Lsl, t));
                self.a.mov(hi, Op2::ShR(hi, Shift::Lsr, c));
            }
            _ => {
                self.a.dp(Cond::Al, Dp::Sub, true, t, c, Op2::Imm(32));
                self.a.mov_if(Cond::Pl, lo, Op2::ShR(hi, Shift::Asr, t));
                self.a.mov_if(Cond::Pl, hi, Op2::Sh(hi, Shift::Asr, 31));
                self.a.mov_if(Cond::Mi, lo, Op2::ShR(lo, Shift::Lsr, c));
                self.a.dp(Cond::Mi, Dp::Rsb, false, t, c, Op2::Imm(32));
                self.a.dp(
                    Cond::Mi,
                    Dp::Orr,
                    false,
                    lo,
                    lo,
                    Op2::ShR(hi, Shift::Lsl, t),
                );
                self.a.mov_if(Cond::Mi, hi, Op2::ShR(hi, Shift::Asr, c));
            }
        }
        self.release_r(t);
        self.release_r(c);
        x
    }

    fn un(&mut self, op: U, w: W, a: &E, dst: Option<R>) -> V {
        if op == U::Parity {
            let x = self.eval_w(a, W::B8);
            let d = self.dest(x, dst);
            self.a.op(Dp::Eor, d, x.r(), Op2::Sh(x.r(), Shift::Lsr, 4));
            self.a.op(Dp::Eor, d, d, Op2::Sh(d, Shift::Lsr, 2));
            self.a.op(Dp::Eor, d, d, Op2::Sh(d, Shift::Lsr, 1));
            self.a.op(Dp::And, d, d, Op2::Imm(1));
            self.a.op(Dp::Eor, d, d, Op2::Imm(1));
            if d != x.r() {
                self.release(x);
            }
            return V::R(d, true);
        }
        if w == W::B64 {
            let x = self.eval_w(a, W::B64);
            let (lo, hi) = x.pair();
            match op {
                U::Not => {
                    self.a.op(Dp::Mvn, lo, 0, Op2::Reg(lo));
                    self.a.op(Dp::Mvn, hi, 0, Op2::Reg(hi));
                }
                U::Neg => {
                    self.a.ops(Dp::Rsb, lo, lo, Op2::Imm(0));
                    self.a.op(Dp::Rsc, hi, hi, Op2::Imm(0));
                }
                U::Ctz => {
                    self.a.cmp(lo, Op2::Imm(0));
                    self.a.rbit(Cond::Ne, lo, lo);
                    self.a.clz(Cond::Ne, lo, lo);
                    self.a.rbit(Cond::Eq, lo, hi);
                    self.a.clz(Cond::Eq, lo, lo);
                    self.a.dp(Cond::Eq, Dp::Add, false, lo, lo, Op2::Imm(32));
                    self.mov_k(hi, 0);
                }
                U::Clz => {
                    self.a.cmp(hi, Op2::Imm(0));
                    self.a.clz(Cond::Ne, lo, hi);
                    self.a.clz(Cond::Eq, lo, lo);
                    self.a.dp(Cond::Eq, Dp::Add, false, lo, lo, Op2::Imm(32));
                    self.mov_k(hi, 0);
                }
                U::Bswap => {
                    self.a.rev(lo, lo);
                    self.a.rev(hi, hi);
                    return V::P(hi, lo);
                }
                U::Parity => unreachable!(),
            }
            return x;
        }
        let x = self.eval_w(a, w);
        let d = self.dest(x, dst);
        let s = x.r();
        match op {
            U::Not => {
                self.a.op(Dp::Mvn, d, 0, Op2::Reg(s));
                self.mask(d, w);
            }
            U::Neg => {
                self.a.op(Dp::Rsb, d, s, Op2::Imm(0));
                self.mask(d, w);
            }
            U::Ctz => {
                if w == W::B32 {
                    self.a.rbit(Cond::Al, d, s);
                } else {
                    self.a.op(Dp::Orr, d, s, Op2::Imm(1 << w.bits()));
                    self.a.rbit(Cond::Al, d, d);
                }
                self.a.clz(Cond::Al, d, d);
            }
            U::Clz => {
                self.a.clz(Cond::Al, d, s);
                if w != W::B32 {
                    self.a.op(Dp::Sub, d, d, Op2::Imm(32 - w.bits()));
                }
            }
            U::Bswap => match w {
                W::B32 => self.a.rev(d, s),
                W::B16 => {
                    self.a.rev16(d, s);
                    self.a.uxth(d, d);
                }
                _ => {
                    if d != s {
                        self.a.mov(d, Op2::Reg(s));
                    }
                }
            },
            U::Parity => unreachable!(),
        }
        if dst.is_some() || d != s {
            self.release(x);
        }
        V::R(d, true)
    }

    // ---- conditions ----

    /// Set the processor's flags so that the returned condition holds where `e != 0`.
    fn cond(&mut self, e: &E) -> Cc {
        match e {
            E::Const(w, v) => {
                if v & w.mask() != 0 {
                    Cc::Always
                } else {
                    Cc::Never
                }
            }
            E::Bin(op, w, a, b) if is_cmp(*op) => {
                if matches!(op, B::Eq | B::Ne) && konst(b, *w) == Some(0) && *w != W::B64 {
                    let eq = *op == B::Eq;
                    if let E::Bin(B::And, w2, x, y) = a.as_ref()
                        && w2 == w
                    {
                        if let Some(k) = konst(y, *w).filter(|k| asm::imm(*k as u32).is_some()) {
                            let vx = self.eval_w(x, *w);
                            self.a.tst(vx.r(), Op2::Imm(k as u32));
                            self.release(vx);
                        } else {
                            let (vx, vy) = self.two(x, *w, y, *w);
                            self.a.tst(vx.r(), Op2::Reg(vy.r()));
                            self.release(vx);
                            self.release(vy);
                        }
                        return Cc::C(if eq { Cond::Eq } else { Cond::Ne });
                    }
                    if is_bool(a) {
                        let c = self.cond(a);
                        return if eq { c.invert() } else { c };
                    }
                }
                self.cmp(*op, *w, a, b)
            }
            E::Bin(B::Xor, W::B8, a, b) if is_bool(a) && konst(b, W::B8) == Some(1) => {
                self.cond(a).invert()
            }
            _ => {
                let v = self.eval(e);
                match v {
                    V::P(lo, hi) => self.a.ops(Dp::Orr, lo, lo, Op2::Reg(hi)),
                    V::R(r, _) => self.a.cmp(r, Op2::Imm(0)),
                }
                self.release(v);
                Cc::C(Cond::Ne)
            }
        }
    }

    fn cmp(&mut self, op: B, w: W, a: &E, b: &E) -> Cc {
        let cond = |op: B, swapped: bool| -> Cond {
            match (op, swapped) {
                (B::Eq, _) => Cond::Eq,
                (B::Ne, _) => Cond::Ne,
                (B::Ult, false) => Cond::Lo,
                (B::Ult, true) => Cond::Hi,
                (B::Ule, false) => Cond::Ls,
                (B::Ule, true) => Cond::Hs,
                (B::Slt, false) => Cond::Lt,
                (B::Slt, true) => Cond::Gt,
                (B::Sle, false) => Cond::Le,
                _ => Cond::Ge,
            }
        };
        if w == W::B64 {
            let (x, y) = self.two(a, W::B64, b, W::B64);
            let ((xl, xh), (yl, yh)) = (x.pair(), y.pair());
            let c = match op {
                B::Eq | B::Ne => {
                    self.a.cmp(xl, Op2::Reg(yl));
                    self.a.dp(Cond::Eq, Dp::Cmp, true, 0, xh, Op2::Reg(yh));
                    cond(op, false)
                }
                B::Ult | B::Slt => {
                    self.a.cmp(xl, Op2::Reg(yl));
                    self.a.ops(Dp::Sbc, xh, xh, Op2::Reg(yh));
                    cond(op, false)
                }
                _ => {
                    // a <= b: not b < a.
                    self.a.cmp(yl, Op2::Reg(xl));
                    self.a.ops(Dp::Sbc, yh, yh, Op2::Reg(xh));
                    if op == B::Ule { Cond::Hs } else { Cond::Ge }
                }
            };
            self.release(x);
            self.release(y);
            return Cc::C(c);
        }
        let signed = matches!(op, B::Slt | B::Sle) && w != W::B32;
        let sh = 32 - w.bits();
        // A constant operand as an immediate.
        for (var, k, swapped) in [(a, konst(b, w), false), (b, konst(a, w), true)] {
            let Some(k) = k else { continue };
            let k = (k as u32) << if signed { sh } else { 0 };
            let form = if asm::imm(k).is_some() {
                Some((Dp::Cmp, k))
            } else if asm::imm(k.wrapping_neg()).is_some() {
                Some((Dp::Cmn, k.wrapping_neg()))
            } else {
                None
            };
            let Some((dp, k)) = form else { continue };
            let x = self.eval_w(var, w);
            let r = if signed {
                let d = self.dest(x, None);
                self.a.mov(d, Op2::Sh(x.r(), Shift::Lsl, sh));
                if d != x.r() {
                    self.release(x);
                }
                V::R(d, true)
            } else {
                x
            };
            self.a.dp(Cond::Al, dp, true, 0, r.r(), Op2::Imm(k));
            self.release(r);
            return Cc::C(cond(op, swapped));
        }
        let (x, y) = self.two(a, w, b, w);
        if signed {
            let d = self.dest(x, None);
            self.a.mov(d, Op2::Sh(x.r(), Shift::Lsl, sh));
            self.a.cmp(d, Op2::Sh(y.r(), Shift::Lsl, sh));
            if d != x.r() {
                self.release_r(d);
            }
        } else {
            self.a.cmp(x.r(), Op2::Reg(y.r()));
        }
        self.release(x);
        self.release(y);
        Cc::C(cond(op, false))
    }

    // ---- statements ----

    fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            mark: self.a.mark(),
            cached: self.cached,
            locked: self.locked,
            near: self.near,
            frame_fix: self.frame_fix.len(),
            calls: self.calls.len(),
            traps: self.traps.len(),
            trap_no: self.trap_no,
        }
    }

    fn rollback(&mut self, c: &Checkpoint) {
        self.a.reset(c.mark);
        self.cached = c.cached;
        self.locked = c.locked;
        self.near = c.near;
        self.frame_fix.truncate(c.frame_fix);
        self.calls.truncate(c.calls);
        self.traps.truncate(c.traps);
        self.trap_no = c.trap_no;
        self.free = ALL_FREE;
    }

    fn stmts(&mut self, body: &[S]) {
        for s in body {
            self.stmt_fit(s.clone());
        }
    }

    /// Emit a statement; if its expressions need more scratch registers than there are, emit
    /// it again reading its temporaries from the frame, then with a part computed first.
    fn stmt_fit(&mut self, mut s: S) {
        let outer = self.overflow;
        // Nothing of an enclosing statement is being evaluated (a body runs after its
        // condition).
        self.locked = 0;
        loop {
            let cp = self.checkpoint();
            self.overflow = false;
            self.stmt(&s);
            if !self.overflow {
                break;
            }
            self.rollback(&cp);
            if self.use_cache {
                self.use_cache = false;
                self.overflow = false;
                self.stmt(&s);
                self.use_cache = true;
                if !self.overflow {
                    break;
                }
                self.rollback(&cp);
            }
            let Some((pre, s2)) = split(&s, &mut self.next_tmp) else {
                self.fail(format!(
                    "a statement at {:#010x} needs more registers than there are: {s:?}",
                    self.at
                ));
                break;
            };
            self.overflow = false;
            for p in pre {
                self.stmt_fit(p);
            }
            s = s2;
        }
        self.overflow = outer;
        debug_assert_eq!(self.free, ALL_FREE, "registers left in use after {s:?}");
        self.free = ALL_FREE;
        self.locked = 0;
    }

    fn stmt(&mut self, s: &S) {
        match s {
            S::Let(t, e) => {
                let w = e.width();
                let o = self.slot(*t, w);
                let mut v = self.eval(e);
                // A guest register's value: into a register that holds nothing, to stay there.
                if let V::R(g, false) = v
                    && (4..12).contains(&g)
                    && (0..4).any(|i| {
                        self.free & (1 << i) != 0
                            && self.cached[i].is_none()
                            && self.near[i].is_none()
                    })
                {
                    v = V::R(self.own(v), true);
                }
                for c in &mut self.cached {
                    if *c == Some((*t, w)) {
                        *c = None;
                    }
                }
                match v {
                    V::P(lo, hi) => {
                        self.a.str(lo, SP, o);
                        self.a.str(hi, SP, o + 4);
                    }
                    V::R(r, _) => self.a.str(r, SP, o),
                }
                self.release(v);
                // The value stays in its register for the statements after, while it is free.
                if let V::R(r, true) = v
                    && let Some(i) = POOL.iter().position(|&p| p == r)
                {
                    self.cached[i] = Some((*t, w));
                }
            }
            S::SetReg(r, e) => {
                let g = guest(r.n);
                match r.part {
                    Part::D => {
                        let v = self.eval_to_w(e, W::B32, g);
                        self.release(v);
                    }
                    p => {
                        let v = self.eval_low(e, p.width());
                        let (lsb, width) = match p {
                            Part::X => (0, 16),
                            Part::L => (0, 8),
                            _ => (8, 8),
                        };
                        self.a.bfi(g, v.r(), lsb, width);
                        self.release(v);
                    }
                }
                self.moved(*r, e);
            }
            S::SetFlag(f, e) => {
                let off = match rc_ir::flags::flag_index(*f) {
                    Some(i) => layout::FLAGS + i as i32,
                    None => layout::DF,
                };
                let v = self.eval_low(e, W::B8);
                self.a.strb(v.r(), C, off);
                self.release(v);
            }
            S::Store(a, v) => self.store(a, v),
            S::If(c, body) => {
                let cc = self.cond(c);
                match cc {
                    Cc::Never => {}
                    Cc::Always => self.stmts(body),
                    Cc::C(cond) => {
                        let skip = self.a.label();
                        self.a.b(cond.invert(), skip);
                        self.stmts(body);
                        self.a.bind(skip);
                    }
                }
                self.uncache();
            }
            S::Loop(body) => {
                let head = self.a.label();
                let exit = self.a.label();
                self.uncache();
                self.a.bind(head);
                self.loops.push(exit);
                self.stmts(body);
                self.loops.pop();
                self.a.b(Cond::Al, head);
                self.a.bind(exit);
                self.uncache();
            }
            S::BreakIf(c) => {
                let exit = *self.loops.last().expect("BreakIf inside a Loop");
                match self.cond(c) {
                    Cc::Never => {}
                    Cc::Always => self.a.b(Cond::Al, exit),
                    Cc::C(cond) => self.a.b(cond, exit),
                }
            }
            S::Helper(h) => {
                self.spill();
                let idx = match h {
                    Helper::Cpuid => helper::CPUID,
                    Helper::Rdtsc => helper::RDTSC,
                };
                self.call(idx, &[], None);
                self.reload();
            }
            S::Fpu(op) if self.x87(op) => {}
            S::Fpu(op) => {
                let (code, arg) = fpu::encode(op);
                match arg {
                    Some(e) => {
                        let v = self.eval_w(e, W::B32);
                        self.release(v);
                        self.call(helper::FPU, &[Word::K(code), Word::Reg(v.r())], None);
                    }
                    None => self.call(helper::FPU, &[Word::K(code), Word::K(0)], None),
                }
            }
            S::SetMm(n, e) => {
                let v = self.eval_w(e, W::B64);
                let (lo, hi) = v.pair();
                let o = rc_mm(*n);
                self.a.str(lo, C, o);
                self.a.str(hi, C, o + 4);
                self.release(v);
            }
            S::Point(at) => {
                self.spill();
                self.call(helper::POINT, &[Word::K(*at)], None);
                self.reload();
            }
            S::Trap(why) => {
                let n = self.trap_no;
                self.trap_no += 1;
                self.traps.push((self.at, n, why.clone()));
                self.trap_call(trap::IR, n);
                self.ret();
            }
        }
    }

    /// `e` (fitted to `w`) computed into guest register `g`.
    fn eval_to_w(&mut self, e: &E, w: W, g: R) -> V {
        if e.width() == w {
            return self.eval_to(e, Some(g));
        }
        let v = self.eval_w(e, w);
        if v.r() != g {
            self.a.mov(g, Op2::Reg(v.r()));
        }
        self.release(v);
        V::R(g, true)
    }

    // ---- the function ----

    fn block(&self, a: u32) -> Label {
        self.blocks[&a]
    }

    fn function(&mut self) {
        let f = self.f;
        for ins in &f.insns {
            let l = self.a.label();
            self.blocks.insert(ins.addr, l);
        }
        // The C entry.
        self.a.push(0x4ff8); // r3-r11, lr
        self.a.mov(C, Op2::Reg(R0));
        self.a.ldr(MEM, C, layout::MEM);
        self.reload();
        let body = self.body;
        self.a.bl(body);
        self.spill();
        self.a.pop(0x8ff8); // r3-r11, pc
        debug_assert_eq!(self.a.here() * 4, BODY);
        // The body.
        self.a.bind(body);
        self.a.str_pre_dec(LR, SP, 8);
        self.frame_op(Dp::Sub);
        if f.except_block {
            self.except_prologue();
        }
        // The entry need not be the lowest instruction (a shared tail below it).
        match f.insns.first() {
            None => self.ret(),
            Some(first) if first.addr != f.addr && self.blocks.contains_key(&f.addr) => {
                let l = self.block(f.addr);
                self.a.b(Cond::Al, l);
            }
            Some(_) => {}
        }
        let joins = joins(f);
        for (i, ins) in f.insns.iter().enumerate() {
            let l = self.block(ins.addr);
            self.a.bind(l);
            self.at = ins.addr;
            self.trap_no = 0;
            self.slots.clear();
            let follows = i > 0 && f.insns[i - 1].next() == ins.addr && !joins.contains(&ins.addr);
            let near = self.near;
            self.uncache();
            if follows {
                self.near = near;
            }
            self.soon.clear();
            if self.limit.is_none() {
                let mut moved = [Some(0); 8];
                for (k, n) in f.insns[i..].iter().take(12).enumerate() {
                    if k > 0 && (joins.contains(&n.addr) || f.insns[i + k - 1].next() != n.addr) {
                        break;
                    }
                    known_places(&n.stmts, &mut moved, &mut self.soon);
                    if !matches!(n.term, Term::Next | Term::Branch(..)) {
                        break;
                    }
                }
            }
            let mut next = 0;
            max_tmp(&ins.stmts, &mut next);
            term_max_tmp(&ins.term, &mut next);
            self.next_tmp = next;
            self.stmts(&ins.stmts);
            let next = ins.next();
            let next_emitted = f.insns.get(i + 1).map(|n| n.addr);
            self.term_fit(&ins.term, next, next_emitted);
        }
    }

    fn term_fit(&mut self, t: &Term, next: u32, next_emitted: Option<u32>) {
        let mut t = t.clone();
        loop {
            let cp = self.checkpoint();
            self.overflow = false;
            self.term(&t, next, next_emitted);
            if !self.overflow {
                self.free = ALL_FREE;
                return;
            }
            self.rollback(&cp);
            // As a statement: its temporaries read from the frame.
            self.use_cache = false;
            self.overflow = false;
            self.term(&t, next, next_emitted);
            self.use_cache = true;
            if !self.overflow {
                self.free = ALL_FREE;
                return;
            }
            self.rollback(&cp);
            let e = match &mut t {
                Term::Branch(e, _)
                | Term::CallIndirect { target: e, .. }
                | Term::JumpIndirect(e)
                | Term::JumpTable { target: e, .. } => e,
                _ => {
                    self.fail(format!("{t:?} out of registers"));
                    return;
                }
            };
            let Some((pre, s2)) = split(&S::BreakIf(e.clone()), &mut self.next_tmp) else {
                self.fail(format!("{t:?} out of registers"));
                return;
            };
            let S::BreakIf(e2) = s2 else { unreachable!() };
            *e = e2;
            self.overflow = false;
            for p in pre {
                self.stmt_fit(p);
            }
        }
    }

    fn term(&mut self, t: &Term, next: u32, next_emitted: Option<u32>) {
        match t {
            Term::Next => self.fall(next, next_emitted),
            Term::Jump(t) => self.transfer(*t),
            Term::Branch(c, t) => {
                match self.cond(c) {
                    Cc::Never => {}
                    Cc::Always => {
                        self.transfer(*t);
                        return;
                    }
                    Cc::C(cond) => {
                        if let Some(&l) = self.blocks.get(t) {
                            self.a.b(cond, l);
                        } else {
                            let skip = self.a.label();
                            self.a.b(cond.invert(), skip);
                            self.transfer(*t);
                            self.a.bind(skip);
                        }
                    }
                }
                self.fall(next, next_emitted);
            }
            Term::Call { target, ret } => {
                if self.entries.contains(target) {
                    self.push_ret(*ret);
                    self.a.str(guest(rc_ir::EBP), SP, EBP_SLOT);
                    let at = self.a.b_far(Cond::Al, true);
                    self.calls.push(Call {
                        offset: at,
                        kind: CallKind::Arm32Branch24,
                        target: *target,
                        addend: i64::from(BODY),
                    });
                    self.unwind_check();
                } else {
                    self.trap_call(trap::CALL, *target);
                    self.ret();
                    return;
                }
                self.fall(next, next_emitted);
            }
            Term::CallIndirect { target, ret } => {
                let v = self.eval_w(target, W::B32);
                let v = V::R(self.own(v), true);
                self.push_ret(*ret);
                self.a.str(guest(rc_ir::EBP), SP, EBP_SLOT);
                self.spill();
                self.release(v);
                self.call(helper::DISPATCH, &[Word::Reg(v.r())], None);
                self.reload();
                self.unwind_check();
                self.fall(next, next_emitted);
            }
            Term::Ret(n) => {
                let k = 4 + u32::from(*n);
                let esp = guest(rc_ir::ESP);
                if asm::imm(k).is_some() {
                    self.a.op(Dp::Add, esp, esp, Op2::Imm(k));
                } else {
                    self.mov_k(R0, k);
                    self.a.op(Dp::Add, esp, esp, Op2::Reg(R0));
                }
                self.ret();
            }
            Term::JumpIndirect(t) => {
                let v = self.eval_w(t, W::B32);
                self.spill();
                self.release(v);
                self.call(helper::DISPATCH_JUMP, &[Word::Reg(v.r())], None);
                self.reload();
                self.ret();
            }
            Term::JumpTable { target, cases } => {
                let v = self.eval_w(target, W::B32);
                let r = self.own(v);
                let mut seen = BTreeSet::new();
                let mut arms: Vec<(u32, Label)> = Vec::new();
                let mut far: Vec<(u32, Label)> = Vec::new();
                for &c in cases {
                    if !seen.insert(c) {
                        continue;
                    }
                    let l = match self.blocks.get(&c) {
                        Some(&l) => l,
                        None => {
                            let l = self.a.label();
                            far.push((c, l));
                            l
                        }
                    };
                    arms.push((c, l));
                }
                arms.sort_by_key(|a| a.0);
                let default = self.a.label();
                self.table(r, &arms, default);
                self.release_r(r);
                for (c, l) in far {
                    self.a.bind(l);
                    self.transfer(c);
                }
                self.a.bind(default);
                self.trap_call(trap::TABLE, 0);
                self.ret();
            }
            Term::Stop => {
                if next_emitted.is_none() {
                    self.ret();
                }
            }
        }
    }

    /// Compare `r` with the cases (sorted) and branch to the matching one.
    fn table(&mut self, r: R, arms: &[(u32, Label)], default: Label) {
        let cmpk = |g: &mut Gen, k: u32| {
            if asm::imm(k).is_some() {
                g.a.cmp(r, Op2::Imm(k));
            } else {
                let t = g.alloc();
                g.mov_k(t, k);
                g.a.cmp(r, Op2::Reg(t));
                g.release_r(t);
            }
        };
        if arms.len() <= 3 {
            for &(k, l) in arms {
                cmpk(self, k);
                self.a.b(Cond::Eq, l);
            }
            self.a.b(Cond::Al, default);
            return;
        }
        let mid = arms.len() / 2;
        let (k, l) = arms[mid];
        cmpk(self, k);
        self.a.b(Cond::Eq, l);
        let high = self.a.label();
        self.a.b(Cond::Hi, high);
        self.table(r, &arms[..mid], default);
        self.a.bind(high);
        self.table(r, &arms[mid + 1..], default);
    }

    fn push_ret(&mut self, ret: u32) {
        let esp = guest(rc_ir::ESP);
        self.a.op(Dp::Sub, esp, esp, Op2::Imm(4));
        self.check(esp);
        let t = self.alloc();
        self.mov_k(t, ret);
        self.a.str_r(t, MEM, esp);
        self.release_r(t);
    }

    fn unwind_check(&mut self) {
        let l = match self.unwind {
            Some(l) => l,
            None => {
                let l = self.a.label();
                self.unwind = Some(l);
                l
            }
        };
        self.a.ldr(R0, C, layout::UNWIND);
        self.a.cmp(R0, Op2::Imm(0));
        self.a.b(Cond::Ne, l);
    }

    /// Continue with the next instruction: it follows in the code, or a transfer to it.
    fn fall(&mut self, next: u32, next_emitted: Option<u32>) {
        if next_emitted != Some(next) {
            self.transfer(next);
        }
    }

    /// Control goes to `t`: an instruction of this function, a tail call, or a trap.
    fn transfer(&mut self, t: u32) {
        if let Some(&l) = self.blocks.get(&t) {
            self.a.b(Cond::Al, l);
        } else if self.entries.contains(&t) {
            self.frame_op(Dp::Add);
            self.a.ldr_post_inc(LR, SP, 8);
            let at = self.a.b_far(Cond::Al, false);
            self.calls.push(Call {
                offset: at,
                kind: CallKind::Arm32Branch24,
                target: t,
                addend: i64::from(BODY),
            });
        } else {
            self.trap_call(trap::TRANSFER, t);
            self.ret();
        }
    }

    /// An `__except` block: entered during an exception (called by `__except_handler3`), it
    /// starts the unwinding to its frame; entered by that frame (`resume_eip`), it runs.
    fn except_prologue(&mut self) {
        let run = self.a.label();
        let other = self.a.label();
        self.a.ldr(R0, C, layout::RESUME_EIP);
        self.mov_k(R1, self.f.addr);
        self.a.cmp(R0, Op2::Reg(R1));
        self.a.b(Cond::Ne, other);
        self.mov_k(R0, 0);
        self.a.str(R0, C, layout::RESUME_EIP);
        self.a.b(Cond::Al, run);
        self.a.bind(other);
        self.a.ldr(R0, C, layout::EH_DEPTH);
        self.a.cmp(R0, Op2::Imm(0));
        self.a.b(Cond::Eq, run);
        self.a
            .str(guest(rc_ir::EBP), C, layout::R + 4 * i32::from(rc_ir::EBP));
        let addr = self.f.addr;
        self.call(helper::UNWIND_BEGIN, &[Word::K(addr)], None);
        self.ret();
        self.a.bind(run);
    }

    /// The code reached by branches out of the body: guest memory faults and unwinding.
    fn stubs(&mut self) {
        let mut oob: Vec<(R, Label)> = self.oob.iter().map(|(&r, &l)| (r, l)).collect();
        oob.sort_by_key(|o| o.0);
        for (r, l) in oob {
            self.a.bind(l);
            self.spill();
            self.a.mov(R3, Op2::Reg(r));
            self.a.mov(R0, Op2::Reg(C));
            self.mov_k(R1, self.f.addr);
            self.mov_k(R2, trap::MEMORY);
            self.a.ldr(R12, R0, layout::HELPERS);
            self.a.ldr(R12, R12, 4 * helper::TRAP);
            self.a.blx(R12);
            self.a.udf();
        }
        if let Some(l) = self.unwind {
            // While an exception unwinds: return, after letting this frame take the
            // continuation over if it is the one (its ebp before the call; its code or one of
            // its continuations).
            self.a.bind(l);
            self.spill();
            let f = self.f;
            let lo = f.insns.iter().map(|i| i.addr).min().unwrap_or(f.addr);
            let hi = f.insns.iter().map(|i| i.next()).max().unwrap_or(f.addr);
            let mut ranges = vec![(lo, hi)];
            ranges.extend(f.continuations.iter().map(|&c| (c, c + 1)));
            let done = self.a.label();
            for (lo, hi) in ranges {
                self.a.ldr(R0, SP, EBP_SLOT);
                self.call(
                    helper::UNWIND_CLAIM,
                    &[Word::Reg(R0), Word::K(lo), Word::K(hi)],
                    None,
                );
                self.a.cmp(R0, Op2::Imm(0));
                self.a.b(Cond::Ne, done);
            }
            self.a.bind(done);
            self.reload();
            self.ret();
        }
        self.free = ALL_FREE;
    }
}

fn rc_mm(n: u8) -> i32 {
    layout::MM + 8 * i32::from(n & 7)
}

fn mmx_index(op: MmxOp) -> u32 {
    op as u32
}

/// The frame's size, rounded up to an immediate `add sp` takes.
fn frame_size(n: u32) -> u32 {
    let mut n = n.div_ceil(8) * 8;
    while asm::imm(n).is_none() {
        n += 8;
    }
    n
}
