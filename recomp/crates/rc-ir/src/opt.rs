// SPDX-License-Identifier: MIT
//! Local clean-ups of lifted code, for back ends that do not optimize themselves (the ARMv7
//! code generator of rc-emit-native). C compilers and Cranelift do all of this on their own;
//! a code generator that translates the IR statement by statement would otherwise copy every
//! register into a temporary and compute every flag.
//!
//! - **Compare and branch**: a conditional jump that follows the instruction setting the flags
//!   it reads (and that nothing else jumps to) becomes that instruction's terminator, with the
//!   flags' expressions in its condition: `cmp eax, 5; jl x` is one instruction branching on
//!   `eax <s 5`.
//! - **Dead flags**: settings nothing reads are dropped ([`crate::flags`]).
//! - **Temporaries**: within an instruction, a temporary that is a copy of a register or a
//!   constant, or that is used once, is replaced by its expression where the expression still
//!   has the same value; a temporary just written to a register is read from the register;
//!   conditions built from the flags of a subtraction become comparisons of its operands; then
//!   temporaries nobody reads are dropped.
//!
//! Every rewrite keeps the instruction's effect exactly; only temporaries that are set once, at
//! the top level of their instruction, are touched.

use std::collections::{BTreeSet, HashMap};

use crate::{BinOp as B, Expr as E, Flag, Function, Reg, Stmt as S, Term, W};

/// All of the clean-ups. `is_function` tells function entries (for the flags' liveness);
/// `flags_at_return` as in [`crate::flags::dead_settings`].
pub fn optimize(f: &mut Function, is_function: impl Fn(u32) -> bool, flags_at_return: bool) {
    fuse_branches(f);
    let dead = crate::flags::dead_settings(f, is_function, flags_at_return);
    for (ins, dead) in f.insns.iter_mut().zip(dead) {
        let mut k = 0;
        ins.stmts.retain(|_| {
            k += 1;
            !dead[k - 1]
        });
    }
    for ins in &mut f.insns {
        for _ in 0..4 {
            let a = local(&mut ins.stmts, &mut ins.term);
            let b = early_writes(&mut ins.stmts, &ins.term);
            if !a && !b {
                break;
            }
        }
    }
}

/// `t = e; …; reg = t` with `t` read nowhere else and `reg` neither read nor written in between
/// becomes `reg = e; …`: the value goes to the register where it is computed (`pop edx` loads
/// into edx, then moves esp).
fn early_writes(stmts: &mut Vec<S>, term: &Term) -> bool {
    let mut defs = HashMap::new();
    temp_defs(stmts, &mut defs);
    let n = uses(stmts, term);
    let mut changed = false;
    let mut j = 0;
    while j < stmts.len() {
        let S::SetReg(r, E::Tmp(w, t)) = &stmts[j] else {
            j += 1;
            continue;
        };
        let (r, key) = (*r, (*t, *w));
        let def = stmts[..j]
            .iter()
            .rposition(|s| matches!(s, S::Let(u, e) if (*u, e.width()) == key));
        let ok = defs.get(&key) == Some(&1)
            && n.get(&key) == Some(&1)
            && r.part.width() == key.1
            && def.is_some_and(|i| {
                stmts[i + 1..j].iter().all(|s| {
                    let mut es = Vec::new();
                    stmt_exprs(s, &mut es);
                    let read = es
                        .iter()
                        .any(|e| reads(e, &mut Vec::new()).regs & (1 << (r.n & 7)) != 0);
                    let w = writes(s);
                    !read && !w.all && w.regs & (1 << (r.n & 7)) == 0
                })
            });
        if let (true, Some(i)) = (ok, def) {
            let S::Let(_, e) = std::mem::replace(&mut stmts[i], S::Trap(String::new())) else {
                unreachable!()
            };
            stmts[i] = S::SetReg(r, e);
            stmts.remove(j);
            changed = true;
        } else {
            j += 1;
        }
    }
    changed
}

// ---- what expressions read and statements write ----

/// Guest state, as read by an expression or written by a statement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Fx {
    regs: u8,
    /// The six arithmetic flags (`flag_index` bits) and the direction flag (bit 6).
    flags: u8,
    mem: bool,
    /// The x87 state.
    fpu: bool,
    mm: u8,
    /// Everything (a patch point, a trap).
    all: bool,
}

impl Fx {
    fn union(self, o: Fx) -> Fx {
        Fx {
            regs: self.regs | o.regs,
            flags: self.flags | o.flags,
            mem: self.mem || o.mem,
            fpu: self.fpu || o.fpu,
            mm: self.mm | o.mm,
            all: self.all || o.all,
        }
    }

    /// Whether writes `w` can change what `self` reads.
    fn hit_by(self, w: Fx) -> bool {
        w.all
            || self.regs & w.regs != 0
            || self.flags & w.flags != 0
            || (self.mem && w.mem)
            || (self.fpu && w.fpu)
            || self.mm & w.mm != 0
    }
}

fn flag_bit(f: Flag) -> u8 {
    crate::flags::flag_index(f).map_or(1 << 6, |k| 1 << k)
}

/// What `e` reads, and the temporaries it reads.
fn reads(e: &E, temps: &mut Vec<(u32, W)>) -> Fx {
    let mut fx = Fx::default();
    fn go(e: &E, fx: &mut Fx, temps: &mut Vec<(u32, W)>) {
        match e {
            E::Const(..) | E::FsBase => {}
            E::Tmp(w, t) => temps.push((*t, *w)),
            E::Reg(r) => fx.regs |= 1 << (r.n & 7),
            E::Flag(f) => fx.flags |= flag_bit(*f),
            E::FpuStatus | E::FpuControl => fx.fpu = true,
            E::Mm(n) => fx.mm |= 1 << (n & 7),
            E::Load(_, a) => {
                fx.mem = true;
                go(a, fx, temps);
            }
            E::Un(_, _, a) | E::Zext(_, a) | E::Sext(_, _, a) | E::Trunc(_, a) => go(a, fx, temps),
            E::Bin(_, _, a, b) | E::Mmx(_, a, b) => {
                go(a, fx, temps);
                go(b, fx, temps);
            }
            E::Select(_, c, a, b) => {
                go(c, fx, temps);
                go(a, fx, temps);
                go(b, fx, temps);
            }
        }
    }
    go(e, &mut fx, temps);
    fx
}

/// What a statement (with its nested ones) writes; temporaries are not counted.
fn writes(s: &S) -> Fx {
    match s {
        S::Let(..) | S::BreakIf(_) => Fx::default(),
        S::SetReg(r, _) => Fx {
            regs: 1 << (r.n & 7),
            ..Fx::default()
        },
        S::SetFlag(f, _) => Fx {
            flags: flag_bit(*f),
            ..Fx::default()
        },
        S::Store(..) => Fx {
            mem: true,
            ..Fx::default()
        },
        S::If(_, b) | S::Loop(b) => b.iter().fold(Fx::default(), |a, s| a.union(writes(s))),
        S::Helper(crate::Helper::Cpuid) => Fx {
            regs: 0x0f,
            ..Fx::default()
        },
        S::Helper(crate::Helper::Rdtsc) => Fx {
            regs: 0x05,
            ..Fx::default()
        },
        S::Fpu(_) => Fx {
            fpu: true,
            mem: true,
            ..Fx::default()
        },
        S::SetMm(n, _) => Fx {
            mm: 1 << (n & 7),
            ..Fx::default()
        },
        S::Trap(_) | S::Point(_) => Fx {
            all: true,
            ..Fx::default()
        },
    }
}

// ---- compare and branch ----

fn cond_flags(e: &E, out: &mut BTreeSet<Flag>) -> bool {
    match e {
        E::Flag(Flag::Df) => false,
        E::Flag(f) => {
            out.insert(*f);
            true
        }
        E::Const(..) => true,
        E::Bin(_, _, a, b) => cond_flags(a, out) && cond_flags(b, out),
        E::Un(_, _, a) | E::Zext(_, a) | E::Trunc(_, a) | E::Sext(_, _, a) => cond_flags(a, out),
        _ => false,
    }
}

fn subst_flags(e: &E, defs: &HashMap<Flag, E>) -> E {
    match e {
        E::Flag(f) => defs.get(f).cloned().unwrap_or_else(|| e.clone()),
        E::Bin(op, w, a, b) => E::Bin(
            *op,
            *w,
            Box::new(subst_flags(a, defs)),
            Box::new(subst_flags(b, defs)),
        ),
        E::Un(op, w, a) => E::Un(*op, *w, Box::new(subst_flags(a, defs))),
        E::Zext(w, a) => E::Zext(*w, Box::new(subst_flags(a, defs))),
        E::Trunc(w, a) => E::Trunc(*w, Box::new(subst_flags(a, defs))),
        E::Sext(f, t, a) => E::Sext(*f, *t, Box::new(subst_flags(a, defs))),
        _ => e.clone(),
    }
}

/// How many times each temporary is set (nested settings included).
fn temp_defs(stmts: &[S], out: &mut HashMap<(u32, W), u32>) {
    for s in stmts {
        match s {
            S::Let(t, e) => *out.entry((*t, e.width())).or_insert(0) += 1,
            S::If(_, b) | S::Loop(b) => temp_defs(b, out),
            _ => {}
        }
    }
}

/// The flags' expressions at the end of `stmts`, for the flags in `want`, if each is set at
/// the top level and its expression still has its value there.
fn flags_at_end(stmts: &[S], want: &BTreeSet<Flag>) -> Option<HashMap<Flag, E>> {
    let mut defs = HashMap::new();
    temp_defs(stmts, &mut defs);
    let mut out = HashMap::new();
    for &f in want {
        let i = stmts
            .iter()
            .rposition(|s| matches!(s, S::SetFlag(g, _) if *g == f))?;
        let S::SetFlag(_, e) = &stmts[i] else {
            return None;
        };
        let mut temps = Vec::new();
        let rd = reads(e, &mut temps);
        if temps.iter().any(|t| defs.get(t) != Some(&1)) {
            return None;
        }
        let later = stmts[i + 1..]
            .iter()
            .fold(Fx::default(), |a, s| a.union(writes(s)));
        // (Nor may it read the flag it sets: after it, that is the new one.)
        if rd.hit_by(later) || (later.flags | rd.flags) & flag_bit(f) != 0 {
            return None;
        }
        out.insert(f, e.clone());
    }
    Some(out)
}

/// How many instructions may lie between a comparison and its conditional jump.
const BETWEEN: usize = 24;

/// The straight run of instructions at the end of `out` made one with the conditional jump `ins`,
/// from the one that sets the flags it reads: compilers put moves between the two.
fn fuse_further(out: &mut Vec<crate::Insn>, ins: &crate::Insn, labels: &BTreeSet<u32>) -> bool {
    let Term::Branch(c, t) = &ins.term else {
        return false;
    };
    let mut want = BTreeSet::new();
    if !cond_flags(c, &mut want) || want.is_empty() || labels.contains(&ins.addr) {
        return false;
    }
    let mut next = ins.addr;
    for back in 1..=BETWEEN.min(out.len()) {
        let from = out.len() - back;
        let i = &out[from];
        if i.term != Term::Next || i.next() != next {
            return false;
        }
        let mut sets = false;
        for s in &i.stmts {
            let w = writes(s);
            if w.all || matches!(s, S::If(..) | S::Loop(_) | S::Fpu(_) | S::Helper(_)) {
                return false;
            }
            sets |= want.iter().any(|f| w.flags & flag_bit(*f) != 0);
        }
        next = i.addr;
        if !sets {
            if labels.contains(&i.addr) {
                return false;
            }
            continue;
        }
        // All of them as one, each one's temporaries after the ones before.
        let mut stmts = Vec::new();
        let mut above = 0;
        for i in &out[from..] {
            let mut most = 0;
            for s in &i.stmts {
                let mut s = s.clone();
                renumber(&mut s, above, &mut most);
                stmts.push(s);
            }
            above += most;
        }
        let Some(defs) = flags_at_end(&stmts, &want) else {
            return false;
        };
        let len = out[from..]
            .iter()
            .fold(ins.len as usize, |n, i| n + i.len as usize);
        let Ok(len) = len.try_into() else {
            return false;
        };
        out.truncate(from + 1);
        let one = &mut out[from];
        one.stmts = stmts;
        one.len = len;
        one.term = Term::Branch(subst_flags(c, &defs), *t);
        return true;
    }
    false
}

/// A statement's temporaries (none nested) moved up by `by`; `most` hears how many there are.
fn renumber(s: &mut S, by: u32, most: &mut u32) {
    fn ex(e: &mut E, by: u32, most: &mut u32) {
        match e {
            E::Tmp(_, t) => {
                *most = (*most).max(*t + 1);
                *t += by;
            }
            E::Load(_, a) | E::Un(_, _, a) | E::Zext(_, a) | E::Sext(_, _, a) | E::Trunc(_, a) => {
                ex(a, by, most)
            }
            E::Bin(_, _, a, b) | E::Mmx(_, a, b) => {
                ex(a, by, most);
                ex(b, by, most);
            }
            E::Select(_, c, a, b) => {
                ex(c, by, most);
                ex(a, by, most);
                ex(b, by, most);
            }
            _ => {}
        }
    }
    match s {
        S::Let(t, e) => {
            *most = (*most).max(*t + 1);
            *t += by;
            ex(e, by, most);
        }
        S::SetReg(_, e) | S::SetFlag(_, e) | S::SetMm(_, e) => ex(e, by, most),
        S::Store(a, v) => {
            ex(a, by, most);
            ex(v, by, most);
        }
        _ => {}
    }
}

/// Merge each conditional jump into the instruction before it that sets the flags it reads.
fn fuse_branches(f: &mut Function) {
    let mut labels: BTreeSet<u32> = f.labels.iter().copied().collect();
    labels.extend(f.continuations.iter().copied());
    labels.insert(f.addr);
    let old = std::mem::take(&mut f.insns);
    // Where jumps go to must stay an instruction's beginning.
    let mut jumped = labels.clone();
    for i in &old {
        match &i.term {
            Term::Jump(t) | Term::Branch(_, t) => {
                jumped.insert(*t);
            }
            Term::JumpTable { cases, .. } => jumped.extend(cases.iter().copied()),
            _ => {}
        }
    }
    let mut out: Vec<crate::Insn> = Vec::with_capacity(old.len());
    for ins in old {
        if let Some(prev) = out.last_mut()
            && prev.term == Term::Next
            && prev.next() == ins.addr
            && !labels.contains(&ins.addr)
            && ins.stmts.is_empty()
            && let Term::Branch(c, t) = &ins.term
            && let Some(len) = prev.len.checked_add(ins.len)
        {
            let mut want = BTreeSet::new();
            if cond_flags(c, &mut want)
                && let Some(defs) = flags_at_end(&prev.stmts, &want)
            {
                prev.term = Term::Branch(subst_flags(c, &defs), *t);
                prev.len = len;
                prev.text = format!("{}; {}", prev.text, ins.text);
                continue;
            }
        }
        if ins.stmts.is_empty() && fuse_further(&mut out, &ins, &jumped) {
            continue;
        }
        out.push(ins);
    }
    f.insns = out;
}

// ---- temporaries ----

/// A temporary's expression where it may stand in for the temporary.
#[derive(Clone)]
struct Avail {
    e: E,
    reads: Fx,
    /// Cheap to evaluate more than once (a constant, a register, the `fs` base).
    trivial: bool,
}

fn trivial(e: &E) -> bool {
    matches!(e, E::Const(..) | E::Reg(_) | E::FsBase)
}

fn count_uses(e: &E, n: &mut HashMap<(u32, W), u32>) {
    let mut temps = Vec::new();
    reads(e, &mut temps);
    for t in temps {
        *n.entry(t).or_insert(0) += 1;
    }
}

fn stmt_exprs<'a>(s: &'a S, out: &mut Vec<&'a E>) {
    match s {
        S::Let(_, e) | S::SetReg(_, e) | S::SetFlag(_, e) | S::BreakIf(e) | S::SetMm(_, e) => {
            out.push(e)
        }
        S::Store(a, v) => {
            out.push(a);
            out.push(v);
        }
        S::If(c, b) => {
            out.push(c);
            for s in b {
                stmt_exprs(s, out);
            }
        }
        S::Loop(b) => {
            for s in b {
                stmt_exprs(s, out);
            }
        }
        S::Fpu(op) => out.extend(op.operand()),
        S::Helper(_) | S::Trap(_) | S::Point(_) => {}
    }
}

fn term_exprs(t: &Term) -> Vec<&E> {
    match t {
        Term::Branch(c, _) => vec![c],
        Term::CallIndirect { target, .. }
        | Term::JumpIndirect(target)
        | Term::JumpTable { target, .. } => vec![target],
        _ => vec![],
    }
}

fn uses(stmts: &[S], term: &Term) -> HashMap<(u32, W), u32> {
    let mut n = HashMap::new();
    let mut es = Vec::new();
    for s in stmts {
        stmt_exprs(s, &mut es);
    }
    es.extend(term_exprs(term));
    for e in es {
        count_uses(e, &mut n);
    }
    n
}

/// Uses of temporaries inside loops (nested anywhere).
fn loop_uses(stmts: &[S], inside: bool, out: &mut BTreeSet<(u32, W)>) {
    for s in stmts {
        match s {
            S::Loop(b) => loop_uses(b, true, out),
            S::If(c, b) => {
                if inside {
                    let mut t = Vec::new();
                    reads(c, &mut t);
                    out.extend(t);
                }
                loop_uses(b, inside, out);
            }
            s if inside => {
                let mut es = Vec::new();
                stmt_exprs(s, &mut es);
                for e in es {
                    let mut t = Vec::new();
                    reads(e, &mut t);
                    out.extend(t);
                }
            }
            _ => {}
        }
    }
}

struct Local {
    /// Temporaries set exactly once, at the top level.
    single: BTreeSet<(u32, W)>,
    uses: HashMap<(u32, W), u32>,
    in_loops: BTreeSet<(u32, W)>,
    /// Definitions still valid here (for the conditions' rewrites).
    avail: HashMap<(u32, W), Avail>,
    /// What a temporary is replaced with here.
    subst: HashMap<(u32, W), Avail>,
    changed: bool,
}

impl Local {
    fn kill(&mut self, w: Fx) {
        self.avail.retain(|_, a| !a.reads.hit_by(w));
        self.subst.retain(|_, a| !a.reads.hit_by(w));
    }

    fn rewrite(&mut self, e: &E, only_trivial: bool) -> E {
        match e {
            E::Tmp(w, t) => match self.subst.get(&(*t, *w)) {
                Some(a) if !only_trivial || a.trivial => {
                    self.changed = true;
                    a.e.clone()
                }
                _ => e.clone(),
            },
            E::Load(w, a) => E::Load(*w, Box::new(self.rewrite(a, only_trivial))),
            E::Bin(op, w, a, b) => E::Bin(
                *op,
                *w,
                Box::new(self.rewrite(a, only_trivial)),
                Box::new(self.rewrite(b, only_trivial)),
            ),
            E::Un(op, w, a) => E::Un(*op, *w, Box::new(self.rewrite(a, only_trivial))),
            E::Zext(w, a) => fold(E::Zext(*w, Box::new(self.rewrite(a, only_trivial)))),
            E::Trunc(w, a) => fold(E::Trunc(*w, Box::new(self.rewrite(a, only_trivial)))),
            E::Sext(f, t, a) => fold(E::Sext(*f, *t, Box::new(self.rewrite(a, only_trivial)))),
            E::Select(w, c, a, b) => {
                let c = self.cond(c, only_trivial);
                E::Select(
                    *w,
                    Box::new(c),
                    Box::new(self.rewrite(a, only_trivial)),
                    Box::new(self.rewrite(b, only_trivial)),
                )
            }
            E::Mmx(op, a, b) => E::Mmx(
                *op,
                Box::new(self.rewrite(a, only_trivial)),
                Box::new(self.rewrite(b, only_trivial)),
            ),
            _ => e.clone(),
        }
    }

    /// A condition, rewritten and simplified.
    fn cond(&mut self, e: &E, only_trivial: bool) -> E {
        let e = self.rewrite(e, only_trivial);
        let s = simplify(&e, &|t, w| self.avail.get(&(t, w)).map(|a| a.e.clone()));
        if s != e {
            self.changed = true;
        }
        s
    }

    fn stmts(&mut self, body: &mut [S], top: bool, in_loop: bool) {
        for s in body.iter_mut() {
            let w = writes(s);
            match s {
                S::Let(t, e) => {
                    let ne = self.rewrite(e, in_loop);
                    *e = ne;
                    let key = (*t, e.width());
                    if top && self.single.contains(&key) {
                        let mut temps = Vec::new();
                        let rd = reads(e, &mut temps);
                        if temps.iter().all(|t| self.single.contains(t)) {
                            let a = Avail {
                                e: e.clone(),
                                reads: rd,
                                trivial: trivial(e),
                            };
                            let once =
                                self.uses.get(&key) == Some(&1) && !self.in_loops.contains(&key);
                            if a.trivial || once {
                                self.subst.insert(key, a.clone());
                            }
                            self.avail.insert(key, a);
                        }
                    }
                }
                S::SetReg(r, e) => {
                    *e = self.rewrite(e, in_loop);
                    let copy = match e {
                        E::Tmp(w, t) if top && *w == r.part.width() => Some((*t, *w)),
                        _ => None,
                    };
                    self.kill(w);
                    // Later reads of the temporary read the register instead.
                    if let Some(key) = copy
                        && self.single.contains(&key)
                    {
                        let regs = Fx {
                            regs: 1 << (r.n & 7),
                            ..Fx::default()
                        };
                        let a = Avail {
                            e: E::Reg(Reg {
                                n: r.n,
                                part: r.part,
                            }),
                            reads: regs,
                            trivial: true,
                        };
                        self.subst.insert(key, a);
                    }
                    continue;
                }
                S::SetFlag(_, e) | S::SetMm(_, e) => *e = self.rewrite(e, in_loop),
                S::BreakIf(e) => *e = self.cond(e, in_loop),
                S::Store(a, v) => {
                    *a = self.rewrite(a, in_loop);
                    *v = self.rewrite(v, in_loop);
                }
                S::Fpu(op) => rewrite_fpu(op, &mut |e| self.rewrite(e, in_loop)),
                S::If(c, b) => {
                    // What the body writes may run before any use inside it.
                    self.kill(w);
                    *c = self.cond(c, in_loop);
                    self.stmts(b, false, in_loop);
                }
                S::Loop(b) => {
                    self.kill(w);
                    self.stmts(b, false, true);
                }
                S::Helper(_) | S::Trap(_) | S::Point(_) => {}
            }
            self.kill(w);
        }
    }
}

/// A conversion of a constant, as the constant it gives.
fn fold(e: E) -> E {
    match &e {
        E::Zext(to, a) | E::Trunc(to, a) => match a.as_ref() {
            E::Const(_, v) => E::c(*to, *v),
            _ => e,
        },
        E::Sext(from, to, a) => match a.as_ref() {
            E::Const(_, v) => {
                let s = 64 - from.bits();
                E::c(*to, (((v << s) as i64) >> s) as u64)
            }
            _ => e,
        },
        _ => e,
    }
}

fn rewrite_fpu(op: &mut crate::Fpu, f: &mut dyn FnMut(&E) -> E) {
    use crate::{FLoc, Fpu};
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

/// One round over an instruction; whether anything changed.
fn local(stmts: &mut Vec<S>, term: &mut Term) -> bool {
    let mut defs = HashMap::new();
    temp_defs(stmts, &mut defs);
    let single: BTreeSet<(u32, W)> = stmts
        .iter()
        .filter_map(|s| match s {
            S::Let(t, e) if defs.get(&(*t, e.width())) == Some(&1) => Some((*t, e.width())),
            _ => None,
        })
        .collect();
    let mut in_loops = BTreeSet::new();
    loop_uses(stmts, false, &mut in_loops);
    let mut l = Local {
        single,
        uses: uses(stmts, term),
        in_loops,
        avail: HashMap::new(),
        subst: HashMap::new(),
        changed: false,
    };
    l.stmts(stmts, true, false);
    match term {
        Term::Branch(c, _) => *c = l.cond(c, false),
        Term::CallIndirect { target, .. }
        | Term::JumpIndirect(target)
        | Term::JumpTable { target, .. } => *target = l.rewrite(target, false),
        _ => {}
    }
    // Drop the temporaries nobody reads any more (top level, set once).
    let n = uses(stmts, term);
    let before = stmts.len();
    stmts.retain(|s| match s {
        S::Let(t, e) => {
            let key = (*t, e.width());
            !(l.single.contains(&key) && n.get(&key).copied().unwrap_or(0) == 0)
        }
        _ => true,
    });
    l.changed || stmts.len() != before
}

// ---- conditions ----

/// `x` if `e` is the sign bit of `x` (as `Expr::sign` builds it), with its width.
fn sign_of(e: &E) -> Option<(W, &E)> {
    let inner = match e {
        E::Trunc(W::B8, a) => a.as_ref(),
        e => e,
    };
    let E::Bin(B::And, w, s, one) = inner else {
        return None;
    };
    if **one != E::Const(*w, 1) {
        return None;
    }
    let E::Bin(B::Shr, w2, x, n) = s.as_ref() else {
        return None;
    };
    (w2 == w && **n == E::Const(*w, u64::from(w.bits() - 1))).then_some((*w, x.as_ref()))
}

/// A 0/1 value's negation as a comparison, if it is one.
fn negate(e: &E) -> Option<E> {
    let (op, w, a, b) = match e {
        E::Bin(op, w, a, b) => (*op, *w, a.as_ref().clone(), b.as_ref().clone()),
        E::Const(W::B8, v) if *v <= 1 => return Some(E::Const(W::B8, v ^ 1)),
        _ => return None,
    };
    Some(match op {
        B::Eq => E::bin(B::Ne, w, a, b),
        B::Ne => E::bin(B::Eq, w, a, b),
        B::Ult => E::bin(B::Ule, w, b, a),
        B::Ule => E::bin(B::Ult, w, b, a),
        B::Slt => E::bin(B::Sle, w, b, a),
        B::Sle => E::bin(B::Slt, w, b, a),
        B::Xor if w == W::B8 && b == E::Const(W::B8, 1) && is_bool(&a) => a,
        _ => return None,
    })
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

/// `(w, a, b)` if `r` is `a - b` (`look` resolves temporaries).
fn sub_of(r: &E, look: &dyn Fn(u32, W) -> Option<E>) -> Option<(W, E, E)> {
    let d = match r {
        E::Tmp(w, t) => look(*t, *w)?,
        e => e.clone(),
    };
    match d {
        E::Bin(B::Sub, w, a, b) => Some((w, *a, *b)),
        _ => None,
    }
}

/// Whether `o` is the overflow of `a - b = r` as the lifter computes it.
fn is_sub_overflow(o: &E, w: W, a: &E, b: &E, r: &E) -> bool {
    let Some((ow, x)) = sign_of(o) else {
        return false;
    };
    let E::Bin(B::And, aw, p, q) = x else {
        return false;
    };
    ow == w
        && *aw == w
        && **p == E::bin(B::Xor, w, a.clone(), b.clone())
        && **q == E::bin(B::Xor, w, a.clone(), r.clone())
}

/// Simplify a condition bottom-up.
pub(crate) fn simplify(e: &E, look: &dyn Fn(u32, W) -> Option<E>) -> E {
    let e = match e {
        E::Bin(op, w, a, b) => E::Bin(
            *op,
            *w,
            Box::new(simplify(a, look)),
            Box::new(simplify(b, look)),
        ),
        e => return e.clone(),
    };
    let E::Bin(op, w, a, b) = &e else {
        return e;
    };
    let (a, b) = (a.as_ref(), b.as_ref());
    match op {
        // not1(x)
        B::Xor if *w == W::B8 && *b == E::Const(W::B8, 1) && is_bool(a) => {
            if let Some(n) = negate(a) {
                return n;
            }
        }
        B::Xor if *w == W::B8 && *b == E::Const(W::B8, 0) => return a.clone(),
        // SF != OF after a subtraction: less, signed.
        B::Xor if *w == W::B8 => {
            if let Some((sw, r)) = sign_of(a)
                && let Some((rw, x, y)) = sub_of(r, look)
                && rw == sw
                && is_sub_overflow(b, sw, &x, &y, r)
            {
                return E::bin(B::Slt, sw, x, y);
            }
        }
        // ZF after a subtraction: equal.
        B::Eq | B::Ne if matches!(b, E::Const(_, 0)) => {
            if let Some((rw, x, y)) = sub_of(a, look)
                && rw == *w
            {
                return E::bin(*op, rw, x, y);
            }
        }
        // ZF or CF, ZF or SF != OF: below or equal, less or equal.
        B::Or if *w == W::B8 => {
            for (p, q) in [(a, b), (b, a)] {
                if let (E::Bin(B::Eq, ew, x, y), E::Bin(lop @ (B::Ult | B::Slt), lw, u, v)) = (p, q)
                    && ew == lw
                    && ((x == u && y == v) || (x == v && y == u))
                {
                    let op = if *lop == B::Ult { B::Ule } else { B::Sle };
                    return E::bin(op, *lw, u.as_ref().clone(), v.as_ref().clone());
                }
            }
        }
        _ => {}
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EAX, ECX, Insn, Part};

    fn tmp(t: u32) -> E {
        E::Tmp(W::B32, t)
    }

    /// `cmp eax, 5` as the lifter writes it (flags of a subtraction).
    fn cmp_eax_5() -> Vec<S> {
        let a = tmp(0);
        let b = E::c32(5);
        let r = tmp(1);
        let w = W::B32;
        vec![
            S::Let(0, E::Reg(Reg::d(EAX))),
            S::Let(1, E::bin(B::Sub, w, a.clone(), b.clone())),
            S::SetFlag(Flag::Cf, E::bin(B::Ult, w, a.clone(), b.clone())),
            S::SetFlag(
                Flag::Of,
                E::bin(
                    B::And,
                    w,
                    E::bin(B::Xor, w, a.clone(), b.clone()),
                    E::bin(B::Xor, w, a.clone(), r.clone()),
                )
                .sign(),
            ),
            S::SetFlag(Flag::Zf, r.clone().is_zero()),
            S::SetFlag(Flag::Sf, r.clone().sign()),
        ]
    }

    fn insn(addr: u32, len: u8, stmts: Vec<S>, term: Term) -> Insn {
        Insn {
            addr,
            len,
            text: String::new(),
            stmts,
            term,
        }
    }

    fn func(insns: Vec<Insn>, labels: Vec<u32>) -> Function {
        Function {
            addr: insns[0].addr,
            insns,
            labels,
            ..Default::default()
        }
    }

    #[test]
    fn compare_and_branch_become_one_comparison() {
        let w = W::B32;
        let l = E::bin(B::Xor, W::B8, E::Flag(Flag::Sf), E::Flag(Flag::Of));
        let le = E::bin(B::Or, W::B8, E::Flag(Flag::Zf), l.clone());
        let be = E::bin(B::Or, W::B8, E::Flag(Flag::Cf), E::Flag(Flag::Zf));
        let not1 = |e: E| E::bin(B::Xor, W::B8, e, E::c(W::B8, 1));
        let eax = || E::Reg(Reg::d(EAX));
        for (cond, want) in [
            (l.clone(), E::bin(B::Slt, w, eax(), E::c32(5))),
            (not1(l), E::bin(B::Sle, w, E::c32(5), eax())),
            (le.clone(), E::bin(B::Sle, w, eax(), E::c32(5))),
            (not1(le), E::bin(B::Slt, w, E::c32(5), eax())),
            (be.clone(), E::bin(B::Ule, w, eax(), E::c32(5))),
            (not1(be), E::bin(B::Ult, w, E::c32(5), eax())),
            (E::Flag(Flag::Zf), E::bin(B::Eq, w, eax(), E::c32(5))),
            (not1(E::Flag(Flag::Zf)), E::bin(B::Ne, w, eax(), E::c32(5))),
            (E::Flag(Flag::Cf), E::bin(B::Ult, w, eax(), E::c32(5))),
        ] {
            let mut f = func(
                vec![
                    insn(0x10, 3, cmp_eax_5(), Term::Next),
                    insn(0x13, 2, vec![], Term::Branch(cond, 0x20)),
                    insn(0x15, 1, vec![], Term::Ret(0)),
                    insn(0x20, 1, vec![], Term::Ret(0)),
                ],
                vec![0x10, 0x15, 0x20],
            );
            optimize(&mut f, |_| false, false);
            assert_eq!(f.insns.len(), 3);
            assert_eq!(f.insns[0].len, 5);
            assert!(f.insns[0].stmts.is_empty(), "{:?}", f.insns[0].stmts);
            assert_eq!(f.insns[0].term, Term::Branch(want, 0x20));
        }
    }

    #[test]
    fn a_comparison_that_reads_its_flag_is_not_repeated() {
        // `Cf = eax < Cf`, then a jump if it is set: after it, `Cf` is the new one.
        let old = E::Flag(Flag::Cf).zext(W::B32);
        let less = E::bin(B::Ult, W::B32, E::Reg(Reg::d(EAX)), old);
        let mut f = func(
            vec![
                insn(
                    0x10,
                    3,
                    vec![S::SetFlag(Flag::Cf, less.clone())],
                    Term::Next,
                ),
                insn(0x13, 2, vec![], Term::Branch(E::Flag(Flag::Cf), 0x20)),
                insn(0x15, 1, vec![], Term::Ret(0)),
                insn(0x20, 1, vec![], Term::Ret(0)),
            ],
            vec![0x10, 0x15, 0x20],
        );
        optimize(&mut f, |_| false, true);
        assert_eq!(f.insns[0].stmts, vec![S::SetFlag(Flag::Cf, less)]);
        assert_eq!(f.insns[1].term, Term::Branch(E::Flag(Flag::Cf), 0x20));
    }

    #[test]
    fn a_jump_target_is_not_merged() {
        let mut f = func(
            vec![
                insn(0x10, 3, cmp_eax_5(), Term::Next),
                insn(0x13, 2, vec![], Term::Branch(E::Flag(Flag::Zf), 0x10)),
                insn(0x15, 1, vec![], Term::Ret(0)),
            ],
            vec![0x10, 0x13, 0x15],
        );
        optimize(&mut f, |_| false, false);
        assert_eq!(f.insns.len(), 3);
        // ZF is still set (the branch reads it), its temporaries kept.
        assert!(
            f.insns[0]
                .stmts
                .iter()
                .any(|s| matches!(s, S::SetFlag(Flag::Zf, _)))
        );
    }

    #[test]
    fn copies_and_single_uses_are_folded() {
        // add ecx, [eax+8] (flags dead): the address, the load and the copy of ecx inline.
        let w = W::B32;
        let stmts = vec![
            S::Let(0, E::bin(B::Add, w, E::Reg(Reg::d(EAX)), E::c32(8))),
            S::Let(1, E::Reg(Reg::d(ECX))),
            S::Let(2, E::load(w, tmp(0))),
            S::Let(3, E::bin(B::Add, w, tmp(1), tmp(2))),
            S::SetReg(Reg::d(ECX), tmp(3)),
            S::SetFlag(Flag::Zf, tmp(3).is_zero()),
        ];
        let mut f = func(
            vec![
                insn(0x10, 3, stmts, Term::Next),
                insn(0x13, 1, vec![], Term::Ret(0)),
            ],
            vec![0x10],
        );
        optimize(&mut f, |_| false, false);
        assert_eq!(
            f.insns[0].stmts,
            vec![S::SetReg(
                Reg::d(ECX),
                E::bin(
                    B::Add,
                    w,
                    E::Reg(Reg::d(ECX)),
                    E::load(w, E::bin(B::Add, w, E::Reg(Reg::d(EAX)), E::c32(8)))
                )
            )]
        );
    }

    #[test]
    fn a_temporary_written_to_a_register_is_read_from_it() {
        // dec ecx; jnz: the branch reads ecx.
        let w = W::B32;
        let r = tmp(1);
        let stmts = vec![
            S::Let(0, E::Reg(Reg::d(ECX))),
            S::Let(1, E::bin(B::Sub, w, tmp(0), E::c32(1))),
            S::SetFlag(Flag::Zf, r.clone().is_zero()),
            S::SetReg(Reg::d(ECX), r),
        ];
        let not_zf = E::bin(B::Xor, W::B8, E::Flag(Flag::Zf), E::c(W::B8, 1));
        let mut f = func(
            vec![
                insn(0x10, 1, stmts, Term::Next),
                insn(0x11, 2, vec![], Term::Branch(not_zf, 0x10)),
                insn(0x13, 1, vec![], Term::Ret(0)),
            ],
            vec![0x10, 0x13],
        );
        optimize(&mut f, |_| false, false);
        assert_eq!(
            f.insns[0].stmts,
            vec![S::SetReg(
                Reg::d(ECX),
                E::bin(B::Sub, w, E::Reg(Reg::d(ECX)), E::c32(1))
            )]
        );
        assert_eq!(
            f.insns[0].term,
            Term::Branch(E::bin(B::Ne, w, E::Reg(Reg::d(ECX)), E::c32(0)), 0x10)
        );
    }

    #[test]
    fn a_load_does_not_move_past_a_store() {
        let w = W::B32;
        // (The store reads eax, so the load's value cannot go to eax before it either.)
        let stmts = vec![
            S::Let(0, E::load(w, E::c32(0x100))),
            S::Store(E::c32(0x100), E::Reg(Reg::d(EAX))),
            S::SetReg(Reg::d(EAX), tmp(0)),
        ];
        let mut f = func(vec![insn(0x10, 1, stmts.clone(), Term::Ret(0))], vec![0x10]);
        optimize(&mut f, |_| false, false);
        assert_eq!(f.insns[0].stmts, stmts);
        // Without that, the value goes to eax where it is loaded.
        let stmts = vec![
            S::Let(0, E::load(w, E::c32(0x100))),
            S::Store(E::c32(0x100), E::c32(7)),
            S::SetReg(Reg::d(EAX), tmp(0)),
        ];
        let mut f = func(vec![insn(0x10, 1, stmts, Term::Ret(0))], vec![0x10]);
        optimize(&mut f, |_| false, false);
        assert_eq!(
            f.insns[0].stmts,
            [
                S::SetReg(Reg::d(EAX), E::load(w, E::c32(0x100))),
                S::Store(E::c32(0x100), E::c32(7))
            ]
        );
        // A register part is copied as a part.
        let stmts = vec![
            S::Let(
                0,
                E::Reg(Reg {
                    n: EAX,
                    part: Part::H,
                }),
            ),
            S::SetReg(
                Reg {
                    n: ECX,
                    part: Part::L,
                },
                E::Tmp(W::B8, 0),
            ),
        ];
        let mut f = func(vec![insn(0x10, 1, stmts, Term::Ret(0))], vec![0x10]);
        optimize(&mut f, |_| false, false);
        assert_eq!(
            f.insns[0].stmts,
            vec![S::SetReg(
                Reg {
                    n: ECX,
                    part: Part::L
                },
                E::Reg(Reg {
                    n: EAX,
                    part: Part::H
                })
            )]
        );
    }
}
