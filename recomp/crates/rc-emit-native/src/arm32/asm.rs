// SPDX-License-Identifier: MIT
//! An assembler for the 32-bit ARM instruction set (A32, ARMv7-A): the instructions the code
//! generator uses, encoded as the ARM Architecture Reference Manual gives them, with labels for
//! branches inside a function.

/// A core register, 0 to 15.
pub type R = u8;

pub const R0: R = 0;
pub const R1: R = 1;
pub const R2: R = 2;
pub const R3: R = 3;
pub const R12: R = 12;
pub const SP: R = 13;
pub const LR: R = 14;
pub const PC: R = 15;

/// Floating-point arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fop {
    Add,
    Sub,
    Mul,
    Div,
}

/// What is made of one floating-point value: its negative and so on, or a conversion (from or to
/// a low single: a single-precision value or an integer; to integers by cutting off, or by the
/// processor's rounding, to nearest).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fun {
    Neg,
    Abs,
    Sqrt,
    ToSingle,
    ToDouble,
    FromI32,
    FromU32,
    ToI32,
    ToU32,
    ToNearestI32,
}

/// A condition (the top four bits of an instruction).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cond {
    Eq = 0,
    Ne = 1,
    Hs = 2,
    Lo = 3,
    Mi = 4,
    Pl = 5,
    Vs = 6,
    Vc = 7,
    Hi = 8,
    Ls = 9,
    Ge = 10,
    Lt = 11,
    Gt = 12,
    Le = 13,
    Al = 14,
}

impl Cond {
    pub fn invert(self) -> Cond {
        use Cond::*;
        match self {
            Eq => Ne,
            Ne => Eq,
            Hs => Lo,
            Lo => Hs,
            Mi => Pl,
            Pl => Mi,
            Vs => Vc,
            Vc => Vs,
            Hi => Ls,
            Ls => Hi,
            Ge => Lt,
            Lt => Ge,
            Gt => Le,
            Le => Gt,
            Al => Al,
        }
    }

    fn bits(self) -> u32 {
        (self as u32) << 28
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shift {
    Lsl = 0,
    Lsr = 1,
    Asr = 2,
}

/// The flexible second operand of a data-processing instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op2 {
    /// An immediate that [`imm`] encodes.
    Imm(u32),
    Reg(R),
    /// A register shifted by a constant (1 to 31; `Lsr`/`Asr` also 32).
    Sh(R, Shift, u32),
    /// A register shifted by the bottom byte of another.
    ShR(R, Shift, R),
}

/// The 12-bit encoding of `v` as an 8-bit value rotated right by an even amount, if it is one.
pub fn imm(v: u32) -> Option<u32> {
    (0..16).find_map(|rot| {
        let x = v.rotate_left(2 * rot);
        (x <= 0xff).then_some((rot << 8) | x)
    })
}

fn op2_bits(o: Op2) -> u32 {
    match o {
        Op2::Imm(v) => (1 << 25) | imm(v).expect("encodable immediate"),
        Op2::Reg(r) => u32::from(r),
        Op2::Sh(r, s, n) => {
            let n = match (s, n) {
                (Shift::Lsr | Shift::Asr, 32) => 0,
                (_, n) => {
                    assert!((1..32).contains(&n), "shift by {n}");
                    n
                }
            };
            (n << 7) | ((s as u32) << 5) | u32::from(r)
        }
        Op2::ShR(r, s, rs) => (u32::from(rs) << 8) | ((s as u32) << 5) | (1 << 4) | u32::from(r),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dp {
    And = 0,
    Eor = 1,
    Sub = 2,
    Rsb = 3,
    Add = 4,
    Adc = 5,
    Sbc = 6,
    Rsc = 7,
    Tst = 8,
    Cmp = 10,
    Cmn = 11,
    Orr = 12,
    Mov = 13,
    Bic = 14,
    Mvn = 15,
}

/// A place in the code a branch goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Label(u32);

/// Code being assembled: words, labels and the branches waiting for them.
#[derive(Debug, Default)]
pub struct Asm {
    pub words: Vec<u32>,
    labels: Vec<Option<u32>>,
    fixups: Vec<(u32, Label)>,
}

/// Where an assembler is, to go back to (an attempt that is thrown away).
#[derive(Debug, Clone, Copy)]
pub struct Mark {
    words: usize,
    fixups: usize,
}

impl Asm {
    pub fn new() -> Asm {
        Asm::default()
    }

    /// The offset of the next word, in words.
    pub fn here(&self) -> u32 {
        self.words.len() as u32
    }

    pub fn mark(&self) -> Mark {
        Mark {
            words: self.words.len(),
            fixups: self.fixups.len(),
        }
    }

    /// Forget everything emitted since `m` (labels bound since stay bound; nothing that is kept
    /// branches to them).
    pub fn reset(&mut self, m: Mark) {
        self.words.truncate(m.words);
        self.fixups.truncate(m.fixups);
    }

    pub fn emit(&mut self, w: u32) {
        self.words.push(w);
    }

    pub fn label(&mut self) -> Label {
        self.labels.push(None);
        Label(self.labels.len() as u32 - 1)
    }

    pub fn bind(&mut self, l: Label) {
        self.labels[l.0 as usize] = Some(self.here());
    }

    /// Resolve the branches to labels; the code as little-endian bytes.
    pub fn finish(mut self) -> Result<Vec<u8>, String> {
        for &(at, l) in &self.fixups {
            let to = self.labels[l.0 as usize].ok_or("a branch to a label never placed")?;
            let d = i64::from(to) - i64::from(at) - 2;
            let w = &mut self.words[at as usize];
            *w = (*w & 0xff00_0000) | ((d as u32) & 0x00ff_ffff);
        }
        self.fixups.clear();
        Ok(self.words.iter().flat_map(|w| w.to_le_bytes()).collect())
    }

    // ---- data processing ----

    pub fn dp(&mut self, c: Cond, op: Dp, s: bool, rd: R, rn: R, o: Op2) {
        let s = match op {
            Dp::Tst | Dp::Cmp | Dp::Cmn => true,
            _ => s,
        };
        self.emit(
            c.bits()
                | ((op as u32) << 21)
                | (u32::from(s) << 20)
                | (u32::from(rn) << 16)
                | (u32::from(rd) << 12)
                | op2_bits(o),
        );
    }

    pub fn op(&mut self, op: Dp, rd: R, rn: R, o: Op2) {
        self.dp(Cond::Al, op, false, rd, rn, o);
    }

    pub fn ops(&mut self, op: Dp, rd: R, rn: R, o: Op2) {
        self.dp(Cond::Al, op, true, rd, rn, o);
    }

    pub fn mov(&mut self, rd: R, o: Op2) {
        self.dp(Cond::Al, Dp::Mov, false, rd, 0, o);
    }

    pub fn mov_if(&mut self, c: Cond, rd: R, o: Op2) {
        self.dp(c, Dp::Mov, false, rd, 0, o);
    }

    pub fn cmp(&mut self, rn: R, o: Op2) {
        self.dp(Cond::Al, Dp::Cmp, true, 0, rn, o);
    }

    pub fn tst(&mut self, rn: R, o: Op2) {
        self.dp(Cond::Al, Dp::Tst, true, 0, rn, o);
    }

    pub fn movw(&mut self, c: Cond, rd: R, v: u32) {
        self.emit(
            c.bits() | 0x0300_0000 | ((v & 0xf000) << 4) | (u32::from(rd) << 12) | (v & 0xfff),
        );
    }

    pub fn movt(&mut self, c: Cond, rd: R, v: u32) {
        self.emit(
            c.bits() | 0x0340_0000 | ((v & 0xf000) << 4) | (u32::from(rd) << 12) | (v & 0xfff),
        );
    }

    /// `rd = v`, in as few instructions as it takes (flags untouched).
    pub fn mov_imm(&mut self, c: Cond, rd: R, v: u32) {
        if imm(v).is_some() {
            self.dp(c, Dp::Mov, false, rd, 0, Op2::Imm(v));
        } else if imm(!v).is_some() {
            self.dp(c, Dp::Mvn, false, rd, 0, Op2::Imm(!v));
        } else {
            self.movw(c, rd, v & 0xffff);
            if v >> 16 != 0 {
                self.movt(c, rd, v >> 16);
            }
        }
    }

    // ---- multiplies and other arithmetic ----

    pub fn mul(&mut self, rd: R, rn: R, rm: R) {
        self.emit(0xe000_0090 | (u32::from(rd) << 16) | (u32::from(rm) << 8) | u32::from(rn));
    }

    /// `rd = rn * rm + ra`.
    pub fn mla(&mut self, rd: R, rn: R, rm: R, ra: R) {
        self.emit(
            0xe020_0090
                | (u32::from(rd) << 16)
                | (u32::from(ra) << 12)
                | (u32::from(rm) << 8)
                | u32::from(rn),
        );
    }

    /// `hi:lo = rn * rm`, unsigned or signed.
    pub fn mull(&mut self, signed: bool, lo: R, hi: R, rn: R, rm: R) {
        let base = if signed { 0xe0c0_0090 } else { 0xe080_0090 };
        self.emit(
            base | (u32::from(hi) << 16)
                | (u32::from(lo) << 12)
                | (u32::from(rm) << 8)
                | u32::from(rn),
        );
    }

    pub fn uxtb(&mut self, rd: R, rm: R) {
        self.emit(0xe6ef_0070 | (u32::from(rd) << 12) | u32::from(rm));
    }

    pub fn uxth(&mut self, rd: R, rm: R) {
        self.emit(0xe6ff_0070 | (u32::from(rd) << 12) | u32::from(rm));
    }

    pub fn sxtb(&mut self, rd: R, rm: R) {
        self.emit(0xe6af_0070 | (u32::from(rd) << 12) | u32::from(rm));
    }

    pub fn sxth(&mut self, rd: R, rm: R) {
        self.emit(0xe6bf_0070 | (u32::from(rd) << 12) | u32::from(rm));
    }

    pub fn clz(&mut self, c: Cond, rd: R, rm: R) {
        self.emit(c.bits() | 0x016f_0f10 | (u32::from(rd) << 12) | u32::from(rm));
    }

    pub fn rbit(&mut self, c: Cond, rd: R, rm: R) {
        self.emit(c.bits() | 0x06ff_0f30 | (u32::from(rd) << 12) | u32::from(rm));
    }

    pub fn rev(&mut self, rd: R, rm: R) {
        self.emit(0xe6bf_0f30 | (u32::from(rd) << 12) | u32::from(rm));
    }

    pub fn rev16(&mut self, rd: R, rm: R) {
        self.emit(0xe6bf_0fb0 | (u32::from(rd) << 12) | u32::from(rm));
    }

    /// `rd = (rn >> lsb) & ((1 << width) - 1)`.
    pub fn ubfx(&mut self, rd: R, rn: R, lsb: u32, width: u32) {
        self.emit(
            0xe7e0_0050 | ((width - 1) << 16) | (u32::from(rd) << 12) | (lsb << 7) | u32::from(rn),
        );
    }

    /// Insert the low `width` bits of `rn` into `rd` at `lsb`.
    pub fn bfi(&mut self, rd: R, rn: R, lsb: u32, width: u32) {
        self.emit(
            0xe7c0_0010
                | ((lsb + width - 1) << 16)
                | (u32::from(rd) << 12)
                | (lsb << 7)
                | u32::from(rn),
        );
    }

    // ---- memory ----

    /// A word or byte load or store with an immediate offset (-4095 to 4095).
    fn mem_imm(&mut self, load: bool, byte: bool, rt: R, rn: R, off: i32) {
        assert!(off.unsigned_abs() < 4096, "offset {off}");
        let up = u32::from(off >= 0);
        self.emit(
            0xe500_0000
                | (up << 23)
                | (u32::from(byte) << 22)
                | (u32::from(load) << 20)
                | (u32::from(rn) << 16)
                | (u32::from(rt) << 12)
                | off.unsigned_abs(),
        );
    }

    /// A word or byte load or store at `rn + rm`.
    fn mem_reg(&mut self, load: bool, byte: bool, rt: R, rn: R, rm: R) {
        self.emit(
            0xe780_0000
                | (u32::from(byte) << 22)
                | (u32::from(load) << 20)
                | (u32::from(rn) << 16)
                | (u32::from(rt) << 12)
                | u32::from(rm),
        );
    }

    /// A halfword load or store with an immediate offset (-255 to 255).
    fn memh_imm(&mut self, load: bool, rt: R, rn: R, off: i32) {
        assert!(off.unsigned_abs() < 256, "offset {off}");
        let up = u32::from(off >= 0);
        let a = off.unsigned_abs();
        self.emit(
            0xe140_00b0
                | (up << 23)
                | (u32::from(load) << 20)
                | (u32::from(rn) << 16)
                | (u32::from(rt) << 12)
                | ((a >> 4) << 8)
                | (a & 15),
        );
    }

    fn memh_reg(&mut self, load: bool, rt: R, rn: R, rm: R) {
        self.emit(
            0xe180_00b0
                | (u32::from(load) << 20)
                | (u32::from(rn) << 16)
                | (u32::from(rt) << 12)
                | u32::from(rm),
        );
    }

    pub fn strh(&mut self, rt: R, rn: R, off: i32) {
        self.memh_imm(false, rt, rn, off);
    }

    /// Signed bytes (`byte`) or halfwords loaded at `rn + off` (-255 to 255), or at `rn + rm`.
    pub fn ldrs(&mut self, byte: bool, rt: R, rn: R, off: i32) {
        self.memh_imm(true, rt, rn, off);
        self.signed(byte);
    }

    pub fn ldrs_r(&mut self, byte: bool, rt: R, rn: R, rm: R) {
        self.memh_reg(true, rt, rn, rm);
        self.signed(byte);
    }

    /// The halfword load just emitted as a signed one.
    fn signed(&mut self, byte: bool) {
        let w = self.words.last_mut().expect("a load");
        *w = *w & !0xf0 | if byte { 0xd0 } else { 0xf0 };
    }

    pub fn ldr(&mut self, rt: R, rn: R, off: i32) {
        self.mem_imm(true, false, rt, rn, off);
    }

    pub fn str(&mut self, rt: R, rn: R, off: i32) {
        self.mem_imm(false, false, rt, rn, off);
    }

    pub fn ldrb(&mut self, rt: R, rn: R, off: i32) {
        self.mem_imm(true, true, rt, rn, off);
    }

    pub fn strb(&mut self, rt: R, rn: R, off: i32) {
        self.mem_imm(false, true, rt, rn, off);
    }

    pub fn ldrh(&mut self, rt: R, rn: R, off: i32) {
        self.memh_imm(true, rt, rn, off);
    }

    pub fn ldr_r(&mut self, rt: R, rn: R, rm: R) {
        self.mem_reg(true, false, rt, rn, rm);
    }

    pub fn str_r(&mut self, rt: R, rn: R, rm: R) {
        self.mem_reg(false, false, rt, rn, rm);
    }

    pub fn ldrb_r(&mut self, rt: R, rn: R, rm: R) {
        self.mem_reg(true, true, rt, rn, rm);
    }

    pub fn strb_r(&mut self, rt: R, rn: R, rm: R) {
        self.mem_reg(false, true, rt, rn, rm);
    }

    pub fn ldrh_r(&mut self, rt: R, rn: R, rm: R) {
        self.memh_reg(true, rt, rn, rm);
    }

    pub fn strh_r(&mut self, rt: R, rn: R, rm: R) {
        self.memh_reg(false, rt, rn, rm);
    }

    /// `str rt, [rn, #-n]!`.
    pub fn str_pre_dec(&mut self, rt: R, rn: R, n: u32) {
        assert!(n < 4096);
        self.emit(0xe520_0000 | (u32::from(rn) << 16) | (u32::from(rt) << 12) | n);
    }

    /// `ldr rt, [rn], #n`.
    pub fn ldr_post_inc(&mut self, rt: R, rn: R, n: u32) {
        assert!(n < 4096);
        self.emit(0xe490_0000 | (u32::from(rn) << 16) | (u32::from(rt) << 12) | n);
    }

    pub fn push(&mut self, regs: u16) {
        self.emit(0xe92d_0000 | u32::from(regs));
    }

    pub fn pop(&mut self, regs: u16) {
        self.emit(0xe8bd_0000 | u32::from(regs));
    }

    /// `stmia rn, {regs}` (no write-back).
    pub fn stm(&mut self, rn: R, regs: u16) {
        self.emit(0xe880_0000 | (u32::from(rn) << 16) | u32::from(regs));
    }

    /// `ldmia rn, {regs}` (no write-back).
    pub fn ldm(&mut self, rn: R, regs: u16) {
        self.emit(0xe890_0000 | (u32::from(rn) << 16) | u32::from(regs));
    }

    // ---- branches ----

    pub fn b(&mut self, c: Cond, l: Label) {
        self.fixups.push((self.here(), l));
        self.emit(c.bits() | 0x0a00_0000);
    }

    /// A branch (with link if `link`) to a place outside this function; the linker fills in
    /// the offset. Returns its offset in bytes.
    pub fn b_far(&mut self, c: Cond, link: bool) -> u32 {
        let at = self.here() * 4;
        self.emit(c.bits() | 0x0a00_0000 | (u32::from(link) << 24));
        at
    }

    pub fn bl(&mut self, l: Label) {
        self.fixups.push((self.here(), l));
        self.emit(0xeb00_0000);
    }

    pub fn blx(&mut self, rm: R) {
        self.emit(0xe12f_ff30 | u32::from(rm));
    }

    // ---- floating point (VFPv3): d0 to d7, the singles by the double they are the low half of ----

    /// `fd = fn op fm` in doubles.
    pub fn fop(&mut self, op: Fop, fd: u8, fa: u8, fb: u8) {
        let k = match op {
            Fop::Add => 0xee30_0b00,
            Fop::Sub => 0xee30_0b40,
            Fop::Mul => 0xee20_0b00,
            Fop::Div => 0xee80_0b00,
        };
        self.emit(k | u32::from(fa) << 16 | u32::from(fd) << 12 | u32::from(fb));
    }

    /// `fd` from `fm` (one's low single, where the conversion has one).
    pub fn fun(&mut self, c: Cond, op: Fun, fd: u8, fm: u8) {
        let k = match op {
            Fun::Neg => 0x0eb1_0b40,
            Fun::Abs => 0x0eb0_0bc0,
            Fun::Sqrt => 0x0eb1_0bc0,
            Fun::ToSingle => 0x0eb7_0bc0,
            Fun::ToDouble => 0x0eb7_0ac0,
            Fun::FromI32 => 0x0eb8_0bc0,
            Fun::FromU32 => 0x0eb8_0b40,
            Fun::ToI32 => 0x0ebd_0bc0,
            Fun::ToU32 => 0x0ebc_0bc0,
            Fun::ToNearestI32 => 0x0ebd_0b40,
        };
        self.emit((c as u32) << 28 | k | u32::from(fd) << 12 | u32::from(fm));
    }

    /// `fd = 1.0`.
    pub fn fone(&mut self, fd: u8) {
        self.emit(0xeeb7_0b00 | u32::from(fd) << 12);
    }

    /// Compare: the flags as `fa` against `fb`, V for unordered.
    pub fn fcmp(&mut self, fa: u8, fb: u8) {
        self.emit(0xeeb4_0b40 | u32::from(fa) << 12 | u32::from(fb));
        self.emit(0xeef1_fa10);
    }

    /// A double loaded or stored at `rn + off` (a multiple of 4, aligned so).
    pub fn fldr(&mut self, fd: u8, rn: R, off: u32) {
        self.emit(0xed90_0b00 | u32::from(rn) << 16 | u32::from(fd) << 12 | (off / 4));
    }

    pub fn fstr(&mut self, fd: u8, rn: R, off: u32) {
        self.emit(0xed80_0b00 | u32::from(rn) << 16 | u32::from(fd) << 12 | (off / 4));
    }

    /// The low single of `fd` from `rt`, and back.
    pub fn fput(&mut self, fd: u8, rt: R) {
        self.emit(0xee00_0a10 | u32::from(fd) << 16 | u32::from(rt) << 12);
    }

    pub fn fget(&mut self, rt: R, fd: u8) {
        self.emit(0xee10_0a10 | u32::from(fd) << 16 | u32::from(rt) << 12);
    }

    /// A double from two registers, and back.
    pub fn fput2(&mut self, fd: u8, lo: R, hi: R) {
        self.emit(0xec40_0b10 | u32::from(hi) << 16 | u32::from(lo) << 12 | u32::from(fd));
    }

    pub fn fget2(&mut self, lo: R, hi: R, fd: u8) {
        self.emit(0xec50_0b10 | u32::from(hi) << 16 | u32::from(lo) << 12 | u32::from(fd));
    }

    /// `rd = ra - rn * rm`.
    pub fn mls(&mut self, rd: R, rn: R, rm: R, ra: R) {
        self.emit(
            0xe060_0090
                | u32::from(rd) << 16
                | u32::from(ra) << 12
                | u32::from(rm) << 8
                | u32::from(rn),
        );
    }

    /// A permanently undefined instruction (stops if reached).
    pub fn udf(&mut self) {
        self.emit(0xe7f0_00f0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(f: impl FnOnce(&mut Asm)) -> u32 {
        let mut a = Asm::new();
        f(&mut a);
        assert_eq!(a.words.len(), 1);
        a.words[0]
    }

    /// Encodings checked against the GNU assembler's.
    #[test]
    fn encodings() {
        assert_eq!(imm(0xff), Some(0xff));
        assert_eq!(imm(0x0600_0000), Some(0x406));
        assert_eq!(imm(0x3000_0000), Some(0x203));
        assert_eq!(imm(0x101), None);
        assert_eq!(one(|a| a.op(Dp::Add, 0, 4, Op2::Reg(5))), 0xe084_0005); // add r0, r4, r5
        assert_eq!(one(|a| a.op(Dp::Sub, 4, 4, Op2::Imm(1))), 0xe244_4001); // sub r4, r4, #1
        assert_eq!(one(|a| a.cmp(0, Op2::Imm(0x0600_0000))), 0xe350_0406); // cmp r0, #0x6000000
        assert_eq!(
            one(|a| a.op(Dp::Orr, 1, 1, Op2::Sh(2, Shift::Lsl, 4))),
            0xe181_1202
        ); // orr r1, r1, r2, lsl #4
        assert_eq!(
            one(|a| a.op(Dp::Orr, 1, 1, Op2::ShR(2, Shift::Lsr, 3))),
            0xe181_1332
        ); // orr r1, r1, r2, lsr r3
        assert_eq!(one(|a| a.mov(0, Op2::Sh(1, Shift::Asr, 32))), 0xe1a0_0041); // asr r0, r1, #32
        assert_eq!(one(|a| a.mov_if(Cond::Eq, 0, Op2::Imm(1))), 0x03a0_0001); // moveq r0, #1
        assert_eq!(one(|a| a.movw(Cond::Al, 1, 0x1234)), 0xe301_1234); // movw r1, #0x1234
        assert_eq!(one(|a| a.movt(Cond::Al, 1, 0xabcd)), 0xe34a_1bcd); // movt r1, #0xabcd
        assert_eq!(one(|a| a.mul(0, 1, 2)), 0xe000_0291); // mul r0, r1, r2
        assert_eq!(one(|a| a.mla(0, 1, 2, 3)), 0xe020_3291); // mla r0, r1, r2, r3
        assert_eq!(one(|a| a.mull(false, 0, 1, 2, 3)), 0xe081_0392); // umull r0, r1, r2, r3
        assert_eq!(one(|a| a.mull(true, 0, 1, 2, 3)), 0xe0c1_0392); // smull r0, r1, r2, r3
        assert_eq!(one(|a| a.uxtb(0, 1)), 0xe6ef_0071);
        assert_eq!(one(|a| a.uxth(0, 1)), 0xe6ff_0071);
        assert_eq!(one(|a| a.sxtb(0, 1)), 0xe6af_0071);
        assert_eq!(one(|a| a.sxth(0, 1)), 0xe6bf_0071);
        assert_eq!(one(|a| a.clz(Cond::Al, 0, 1)), 0xe16f_0f11);
        assert_eq!(one(|a| a.rbit(Cond::Al, 0, 1)), 0xe6ff_0f31);
        assert_eq!(one(|a| a.rev(0, 1)), 0xe6bf_0f31);
        assert_eq!(one(|a| a.rev16(0, 1)), 0xe6bf_0fb1);
        assert_eq!(one(|a| a.ubfx(0, 4, 8, 8)), 0xe7e7_0454); // ubfx r0, r4, #8, #8
        assert_eq!(one(|a| a.bfi(4, 0, 8, 8)), 0xe7cf_4410); // bfi r4, r0, #8, #8
        assert_eq!(one(|a| a.ldr(0, 12, 124)), 0xe59c_007c); // ldr r0, [r12, #124]
        assert_eq!(one(|a| a.str(0, 13, -8)), 0xe50d_0008); // str r0, [sp, #-8]
        assert_eq!(one(|a| a.ldrb(0, 12, 35)), 0xe5dc_0023); // ldrb r0, [r12, #35]
        assert_eq!(one(|a| a.ldrh(0, 12, 106)), 0xe1dc_06ba); // ldrh r0, [r12, #106]
        assert_eq!(one(|a| a.ldr_r(4, 3, 0)), 0xe793_4000); // ldr r4, [r3, r0]
        assert_eq!(one(|a| a.strb_r(4, 3, 0)), 0xe7c3_4000); // strb r4, [r3, r0]
        assert_eq!(one(|a| a.ldrh_r(4, 3, 0)), 0xe193_40b0); // ldrh r4, [r3, r0]
        assert_eq!(one(|a| a.strh_r(4, 3, 0)), 0xe183_40b0); // strh r4, [r3, r0]
        assert_eq!(one(|a| a.str_pre_dec(LR, SP, 8)), 0xe52d_e008); // str lr, [sp, #-8]!
        assert_eq!(one(|a| a.ldr_post_inc(PC, SP, 8)), 0xe49d_f008); // ldr pc, [sp], #8
        assert_eq!(one(|a| a.push(0x4ff8)), 0xe92d_4ff8); // push {r3-r11, lr}
        assert_eq!(one(|a| a.pop(0x8ff8)), 0xe8bd_8ff8); // pop {r3-r11, pc}
        assert_eq!(one(|a| a.stm(12, 0x0ff0)), 0xe88c_0ff0); // stm r12, {r4-r11}
        assert_eq!(one(|a| a.ldm(12, 0x0ff0)), 0xe89c_0ff0); // ldm r12, {r4-r11}
        assert_eq!(one(|a| a.blx(12)), 0xe12f_ff3c);
        assert_eq!(
            one(|a| a.dp(Cond::Al, Dp::Rsc, false, 1, 1, Op2::Imm(0))),
            0xe2e1_1000
        ); // rsc r1, r1, #0
    }

    #[test]
    fn branches_to_labels() {
        let mut a = Asm::new();
        let l = a.label();
        let m = a.label();
        a.bind(l);
        a.b(Cond::Al, m); // 0
        a.mov(0, Op2::Reg(0)); // 1
        a.b(Cond::Ne, l); // 2
        a.bind(m); // 3
        let code = a.finish().unwrap();
        let w = |i: usize| u32::from_le_bytes(code[i * 4..i * 4 + 4].try_into().unwrap());
        assert_eq!(w(0), 0xea00_0001); // b +3 words: (3 - 0 - 2)
        assert_eq!(w(2), 0x1aff_fffc); // bne -2 words: (0 - 2 - 2)
    }
}
