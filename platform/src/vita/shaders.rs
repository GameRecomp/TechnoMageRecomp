// SPDX-License-Identifier: MIT
//! The programs the Vita's GPU runs, written here as its instructions and put into the library's
//! file format (GXP) at the start. The Vita has no compiler for shaders but a file of Sony's that
//! may not be passed on (`libshacccg.suprx`), and there is no free one that knows all of what
//! these need (two values from a vertex, `discard`); they are a few instructions each.
//!
//! In Cg they are:
//!
//! ```text
//! vertex:   position, color and uv handed on as they are
//! colored:  return color;
//! textured: return tex2D(picture, uv) * color;
//! tested:   c = tex2D(picture, uv) * color; if (c.a < least) discard; return c;
//! ```
//!
//! An instruction is 64 bits. Registers: `pa` what the program is given (a vertex's attributes; a
//! fragment's texel in pa0..3, its colour in pa4..7), `sa` the uniforms, `o` what a vertex gives. A
//! fragment's colour is left in pa0..1 as four half floats. docs/RESEARCH.md, "The PlayStation
//! Vita", has where the encodings are from and how the programs were checked.

/// The start of a phase, the last one of a program.
const PHASE: u64 = 0xfa44_0700_0000_0000;
/// The start of a phase with another after it.
const PHASE_BEFORE: u64 = 0xfa44_0100_0000_0000;
/// o0..o7 = pa0..pa7 (two at a time, repeated).
const MOVE_POSITION_COLOR: u64 = 0x3880_3521_8300_0000;
/// o8..o9 = pa8..pa9.
const MOVE_UV: u64 = 0x3880_0521_8310_0100;
/// The vertex is done (ends the program).
const EMIT: u64 = 0xfb27_5000_a020_0000;
/// pa0..1 = pa0..1 * pa4..5, pa2..3 = pa2..3 * pa6..7.
const MULTIPLY_XY: u64 = 0x08a4_4182_a004_0002;
const MULTIPLY_ZW: u64 = 0x08a4_4182_a044_0043;
/// p1 = pa3 >= sa0.
const TEST_ALPHA: u64 = 0x4888_c915_b003_8080;
/// The fragment is left out unless p1. The console takes a control word of the depth test's from a
/// register here: the one named by the last bits (twice: its number, and half of it from bit 8 on),
/// [`CONTROL`], where the program's file has a constant for it.
const KILL_UNLESS: u64 = 0xf930_0406_f000_0000 | (CONTROL | CONTROL / 2 << 8) as u64;
/// The register behind the uniforms' ([`UNIFORMS`]) and what the console wants in it.
const CONTROL: u32 = UNIFORMS;
const CONTROL_WORD: u32 = 0xe000;
/// The registers of the uniforms' buffer.
const UNIFORMS: u32 = 2;
/// Ends a phase.
const END: u64 = 0xf804_0140_0000_0000;
/// pa0..1 = pa0..3 as half floats.
const PACK: u64 = 0x4080_0d7e_a019_8002;

/// `SceGxmParameterSemantic`, as the attributes' names below have it.
const POSITION: u32 = 11;
const COLOR: u32 = 6;
const TEXCOORD: u32 = 14;

/// A parameter: its name, its kind (category, type, components, container; from bit 16 on the
/// semantic) and its register or unit.
type Parameter = (&'static str, u32, u32);

fn attribute(name: &'static str, semantic: u32, register: u32) -> Parameter {
    (name, 0x400 | semantic << 16, register)
}

const PICTURE: Parameter = ("picture", 0x1_0402, 0);
const LEAST: Parameter = ("least", 0xe101, 0);

/// What a program is besides its instructions.
struct Shape {
    flags: u32,
    /// Its phases, and the registers it is given.
    phases: u32,
    given: u32,
    /// Whether it has a uniform buffer (and leaves out fragments), whether it reads a texture (unit 0, at the vertices'
    /// coordinates: read before the program begins).
    uniforms: bool,
    texture: bool,
    /// What it takes and gives: eight words, and a fragment's inputs (four words each).
    varyings: Vec<u32>,
    parameters: Vec<Parameter>,
}

/// The file of a program.
fn assemble(s: &Shape, code: &[u64]) -> Vec<u32> {
    // The header's 39 words, the varyings, a word for an empty second program, where the second
    // phase begins if there is one (a console runs from there: without the word from the start
    // again, without end), the code, the constants, the buffers of the uniforms and of the
    // constants, the parameters, their names. All of it as Sony's compiler lays it out.
    const HEADER: usize = 39;
    let mut w = vec![0u32; HEADER];
    w.extend(&s.varyings);
    let second = w.len();
    w.push(0);
    if s.phases > 1 {
        let next = code.iter().rposition(|c| *c == PHASE);
        w.push(next.expect("a last phase") as u32);
    }
    let first = w.len();
    w.extend(code.iter().flat_map(|c| [*c as u32, (*c >> 32) as u32]));
    let constants = w.len();
    if s.uniforms {
        w.extend([0, CONTROL_WORD]);
    }
    let containers = w.len();
    if s.uniforms {
        // Buffer 14, the default one, from sa0 on; 19, the constants, behind it.
        w.extend([14, UNIFORMS << 16, 19, CONTROL | 1 << 16]);
    }
    let parameters = w.len();
    let mut names = Vec::new();
    // A texture's reads (which unit at which coordinates) lie between the parameters and names.
    let reads: &[u32] = if s.texture {
        &[0x301, 0, 0, 0, 0, 0, 0, 0]
    } else {
        &[]
    };
    let texts = parameters + 4 * s.parameters.len() + reads.len();
    for (k, (name, kind, resource)) in s.parameters.iter().enumerate() {
        let at = 4 * (texts - parameters - 4 * k) + names.len();
        w.extend([at as u32, *kind, 1, *resource]);
        names.extend_from_slice(name.as_bytes());
        names.push(0);
    }
    w.extend(reads);
    let size = 4 * w.len() + names.len();
    names.resize(names.len().div_ceil(4) * 4, 0);
    w.extend(
        names
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c)),
    );
    let mut set = |at: usize, v: u32| w[at] = v;
    // Offsets count from the word that has them.
    let offset = |at: usize, to: usize| 4 * (to as u32).wrapping_sub(at as u32);
    set(0, u32::from_le_bytes(*b"GXP\0"));
    set(1, 0x0350_0501);
    set(2, size as u32);
    set(5, s.flags);
    set(6, if s.uniforms { 1 << 28 } else { 0 });
    set(7, u32::from(s.texture));
    set(9, s.parameters.len() as u32);
    set(10, offset(10, parameters));
    set(11, offset(11, HEADER));
    set(
        12,
        s.given | if s.uniforms { (UNIFORMS + 1) << 16 } else { 0 },
    );
    set(14, s.phases << 16);
    set(15, code.len() as u32);
    set(16, offset(16, first));
    set(18, offset(18, second));
    // The empty second program ends where it begins.
    set(19, offset(19, second));
    // The constants' buffer, the uniforms' size.
    set(23, u32::from(s.uniforms));
    set(25, if s.uniforms { UNIFORMS } else { 0 });
    set(27, 0x33dc0);
    set(28, u32::from(s.uniforms));
    set(29, offset(29, constants));
    for at in [26, 33, 35] {
        set(at, offset(at, containers));
    }
    set(31, offset(31, parameters));
    set(36, if s.uniforms { 2 } else { 0 });
    set(37, offset(37, containers));
    set(38, if s.texture { offset(38, texts - 8) } else { 0 });
    w
}

/// Position (four floats), colour and texture coordinates handed on.
pub fn vertex() -> Vec<u32> {
    assemble(
        &Shape {
            flags: 0x19_0000,
            phases: 1,
            given: 12,
            uniforms: false,
            texture: false,
            // The registers read (a bit each); ten values given, a position and a colour among
            // them; two texture coordinates.
            varyings: vec![0x3ff, 0, 0, 0, 0x0a00_1800, 1, 0, 0],
            parameters: vec![
                attribute("position", POSITION, 0),
                attribute("color", COLOR, 4),
                attribute("uv", TEXCOORD, 8),
            ],
        },
        &[PHASE, MOVE_POSITION_COLOR, MOVE_UV, EMIT],
    )
}

/// A fragment's inputs: the colour alone, or the texel of unit 0 at the first coordinates and the
/// colour.
const TINT: [u32; 4] = [0x0ed0_a00f, 0, 0x30, 0];
const TEXEL_AND_TINT: [u32; 4] = [0x0ed0_a900, 0, 0xf0, 0x30];

fn fragment(flags: u32, phases: u32, texture: bool, uniforms: bool, code: &[u64]) -> Vec<u32> {
    let (input, given) = if texture {
        (TEXEL_AND_TINT, 8)
    } else {
        (TINT, 4)
    };
    // Four half floats out of pa0; the inputs, their list right behind.
    let read = if texture { 1 << 16 } else { 0 };
    let mut varyings = vec![0, 0, 0x0401_0000, 1 | read, 4];
    varyings.extend(input);
    let mut parameters = Vec::new();
    if uniforms {
        parameters.push(LEAST);
    }
    if texture {
        parameters.push(PICTURE);
    }
    assemble(
        &Shape {
            flags,
            phases,
            given,
            uniforms,
            texture,
            varyings,
            parameters,
        },
        code,
    )
}

/// The vertices' colour alone.
pub fn colored() -> Vec<u32> {
    fragment(0x18_1001, 1, false, false, &[PHASE, PACK])
}

/// A texture times the vertices' colour.
pub fn textured() -> Vec<u32> {
    fragment(
        0x18_1801,
        1,
        true,
        false,
        &[PHASE, MULTIPLY_XY, MULTIPLY_ZW, PACK],
    )
}

/// The same, drawn where its alpha is at least the uniform `least`.
pub fn tested() -> Vec<u32> {
    fragment(
        0x18_1809,
        2,
        true,
        true,
        &[
            PHASE_BEFORE,
            MULTIPLY_XY,
            MULTIPLY_ZW,
            TEST_ALPHA,
            KILL_UNLESS,
            END,
            PHASE,
            PACK,
        ],
    )
}
