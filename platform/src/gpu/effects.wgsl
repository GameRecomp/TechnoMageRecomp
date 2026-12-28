// SPDX-License-Identifier: MIT
// The extended graphics (`effects.rs`), over the world before the interface is drawn on it. The only
// source of these shaders: wgpu takes it as it is, for WebGL2 `build.rs` has naga make GLSL of it.
// Written for what both can do: textures of 8 bits a channel, no depth texture read.

struct Fx {
    // The game's screen and the target, in pixels.
    view: vec4<f32>,
    // The projection: its scale, its centre on the game's screen; the time in seconds.
    lens: vec4<f32>,
    // Distance = (depth - y) * x.
    depth: vec4<f32>,
    // What is drawn into, in pixels, and what texture 1 has.
    size: vec4<f32>,
    // How much: glow, corners' shade, light on the surroundings, water.
    amount: vec4<f32>,
    // The world's tint, and its saturation.
    tint: vec4<f32>,
    // The contrast; how many lights; whether there is water.
    more: vec4<f32>,
    // Each light: where the camera sees it and how far it reaches; its colour.
    lights: array<vec4<f32>, 32>,
};
@group(0) @binding(0) var<uniform> fx: Fx;
@group(0) @binding(1) var t1: texture_2d<f32>;
@group(0) @binding(2) var t2: texture_2d<f32>;
@group(0) @binding(3) var t3: texture_2d<f32>;
@group(0) @binding(4) var t4: texture_2d<f32>;
@group(0) @binding(5) var t5: texture_2d<f32>;
@group(0) @binding(6) var smooth_: sampler;
@group(0) @binding(7) var games: sampler;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

struct Drawn {
    @builtin(position) at: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) z: f32,
};

// The world's triangles, where the game's are (pixel centres at whole coordinates).
@vertex
fn vs_draw(
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
) -> Drawn {
    var o: Drawn;
    let p = (pos.xy + 0.5) / fx.view.xy * 2.0 - 1.0;
    o.at = vec4<f32>(p * vec2<f32>(1.0, fx.size.w), clamp(pos.z, 0.0, 1.0) * fx.depth.z + fx.depth.w, 1.0);
    o.uv = uv;
    o.color = color;
    o.z = pos.z;
    return o;
}

// --- What is where: the depth in 16 bits, and the kind (0 nothing, a third a flat picture, 1 solid) ---

@fragment
fn fs_info(i: Drawn) -> @location(0) vec4<f32> {
    if textureSample(t1, games, i.uv).a < 0.1 {
        discard;
    }
    let v = floor(clamp(i.z, 0.0, 1.0) * 65535.0 + 0.5);
    let high = floor(v / 256.0);
    return vec4<f32>(high / 255.0, (v - high * 256.0) / 255.0, 0.0, i.color.r);
}

fn depth_of(i: vec4<f32>) -> f32 {
    return (floor(i.r * 255.0 + 0.5) * 256.0 + floor(i.g * 255.0 + 0.5)) / 65535.0;
}

// Texture `t`'s texel under the pixel at `at` (0..1).
fn texel(t: texture_2d<f32>, at: vec2<f32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(t));
    let p = clamp(vec2<i32>(at * vec2<f32>(size)), vec2<i32>(0), size - 1);
    return textureLoad(t, p, 0);
}

// Whether what is drawn at depth `z` lies behind the world's surface there (`t2`: what is where).
fn hidden(at: vec2<f32>, z: f32) -> bool {
    let i = texel(t2, at);
    return i.a > 0.1 && z > depth_of(i) + 0.002;
}

// The world's lights alone: what it draws adding light.
@fragment
fn fs_light(i: Drawn) -> @location(0) vec4<f32> {
    let c = textureSample(t1, games, i.uv) * i.color;
    if hidden(i.at.xy / fx.size.xy, i.z) {
        discard;
    }
    return vec4<f32>(c.rgb, 1.0);
}

// Water: the place on its tile (12 bits each).
@fragment
fn fs_water(i: Drawn) -> @location(0) vec4<f32> {
    if hidden(i.at.xy / fx.size.xy, i.z) {
        discard;
    }
    let v = floor(clamp(i.color.xy, vec2<f32>(0.0), vec2<f32>(1.0)) * 4095.0 + 0.5);
    let high = floor(v / 16.0);
    let low = v - high * 16.0;
    return vec4<f32>(high / 255.0, (low.x * 16.0 + low.y) / 255.0, 1.0);
}

// --- Places as the camera sees them ---------------------------------------------------------------

// Where the camera sees what lies at `at` (0..1 of the screen) with depth `z`.
fn seen(at: vec2<f32>, z: f32) -> vec3<f32> {
    let far = max((z - fx.depth.y) * fx.depth.x, 1.0);
    return vec3<f32>((at * fx.view.xy - 0.5 - fx.lens.yz) * far / fx.lens.x, far);
}

// The same for the texel of `t` (what is where) under `at`: at its middle, not at `at`, or places
// close together would seem nearer to or farther from each other than their depths are.
fn place(t: texture_2d<f32>, at: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(t));
    let p = clamp(floor(at * size), vec2<f32>(0.0), size - 1.0);
    let i = textureLoad(t, vec2<i32>(p), 0);
    return vec4<f32>(seen((p + 0.5) / size, depth_of(i)), i.a);
}

// From the place `p` one step along the surface: to the side on which it goes on evenly (the depths of
// one step and of two in a line with it), not over an edge or a seam between tiles.
fn along(t: texture_2d<f32>, at: vec2<f32>, p: vec3<f32>, step: vec2<f32>) -> vec3<f32> {
    let a = place(t, at - step).xyz;
    let b = place(t, at + step).xyz;
    let before = abs(2.0 * a.z - place(t, at - 2.0 * step).z - p.z);
    let after = abs(2.0 * b.z - place(t, at + 2.0 * step).z - p.z);
    return select(b - p, p - a, before < after);
}

// The surface's direction at `at`, from its neighbours `step` away.
fn facing(t: texture_2d<f32>, at: vec2<f32>, step: vec2<f32>) -> vec3<f32> {
    let p = place(t, at).xyz;
    let x = along(t, at, p, vec2<f32>(step.x, 0.0));
    let y = along(t, at, p, vec2<f32>(0.0, step.y));
    let n = normalize(cross(x, y) + vec3<f32>(0.0, 0.0, 1e-6));
    return select(n, -n, dot(n, p) > 0.0);
}

// A number of 0..1 for a pixel, spread evenly among its neighbours, the same in every frame.
fn noise(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(p), vec2<f32>(0.06711056, 0.00583715))));
}

// --- The shade in corners (t1: what is where) -------------------------------------------------------

// (A tile of a level is 256 wide.)
const REACH: f32 = 90.0;

@fragment
fn fs_shade(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let at = f.xy / fx.size.xy;
    let i = place(t1, at);
    if i.w < 0.9 {
        return vec4<f32>(1.0);
    }
    let p = i.xyz;
    let n = facing(t1, at, 2.0 / fx.view.xy);
    let turn = noise(f.xy) * 6.2831853;
    // The reach on the screen, not wider than a sixth of it.
    let wide = min(REACH * fx.lens.x / p.z, fx.view.y / 6.0) / fx.view.xy;
    var sum = 0.0;
    for (var k = 0; k < 12; k++) {
        let r = sqrt((f32(k) + 0.5) / 12.0);
        let a = turn + f32(k) * 2.3999632;
        let there = at + vec2<f32>(cos(a), sin(a)) * r * wide;
        let j = place(t1, there);
        if j.w < 0.9 || there.x < 0.0 || there.y < 0.0 || there.x > 1.0 || there.y > 1.0 {
            continue;
        }
        let v = j.xyz - p;
        let far = dot(v, v);
        // (Not in a flat crease: the ground's tiles do not meet quite even.)
        let up = dot(v, n) - 0.003 * p.z - 0.25 * sqrt(far);
        sum += max(up, 0.0) / sqrt(far + 4.0) * max(1.0 - far / (REACH * REACH * 1.4), 0.0);
    }
    return vec4<f32>(vec3<f32>(clamp(1.0 - (sum / 12.0 - 0.01) * 5.5, 0.0, 1.0)), 1.0);
}

// Its noise taken out: 4 × 4 of it (t1), those of the same surface (t2: what is where).
@fragment
fn fs_shade_smooth(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let one = 1.0 / fx.size.xy;
    let at = f.xy * one;
    let z = depth_of(texel(t2, at));
    var sum = vec2<f32>(0.0001, 0.0001);
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let there = at + (vec2<f32>(f32(x), f32(y)) + 0.5) * one;
            let w = max(0.0, 1.0 - abs(depth_of(texel(t2, there)) - z) * 60.0);
            sum += vec2<f32>(texel(t1, there).r, 1.0) * w;
        }
    }
    return vec4<f32>(vec3<f32>(sum.x / sum.y), 1.0);
}

// --- The glow: the lights (t1) halved again and again, and added up on the way back ------------------

@fragment
fn fs_halve(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let at = f.xy / fx.size.xy;
    let o = 1.0 / vec2<f32>(textureDimensions(t1));
    var c = textureSampleLevel(t1, smooth_, at, 0.0) * 4.0;
    c += textureSampleLevel(t1, smooth_, at + vec2<f32>(-o.x, -o.y), 0.0);
    c += textureSampleLevel(t1, smooth_, at + vec2<f32>(o.x, -o.y), 0.0);
    c += textureSampleLevel(t1, smooth_, at + vec2<f32>(-o.x, o.y), 0.0);
    c += textureSampleLevel(t1, smooth_, at + vec2<f32>(o.x, o.y), 0.0);
    return vec4<f32>(c.rgb / 8.0, 1.0);
}

// The smaller one (t1), wide, on this size's own (t2).
@fragment
fn fs_double(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let at = f.xy / fx.size.xy;
    let o = 1.0 / vec2<f32>(textureDimensions(t1));
    var c = vec3<f32>(0.0);
    for (var y = -1; y < 2; y++) {
        for (var x = -1; x < 2; x++) {
            let w = f32((2 - abs(x)) * (2 - abs(y))) / 16.0;
            c += textureSampleLevel(t1, smooth_, at + vec2<f32>(f32(x), f32(y)) * o, 0.0).rgb * w;
        }
    }
    let own = textureSampleLevel(t2, smooth_, at, 0.0).rgb;
    // Half a step of noise: wide glows of 8 bits would show their steps.
    return vec4<f32>(own * 0.5 + c * 0.85 + (noise(f.xy) - 0.5) / 255.0, 1.0);
}

// --- All of it over the world -----------------------------------------------------------------------

struct Wave {
    slope: vec2<f32>,
    top: f32,
};

// The water's surface at a place on its tile: waves that go on in the next tile.
fn wave(uv: vec2<f32>) -> Wave {
    let t = fx.lens.w;
    let a = 6.2831853 * (uv.x * 2.0 + uv.y) + t * 1.7;
    let b = 6.2831853 * (uv.x - uv.y * 2.0) - t * 1.3;
    let c = 6.2831853 * (uv.x * 3.0 + uv.y * 3.0) + t * 2.3;
    let d = 6.2831853 * (uv.x * 4.0 - uv.y * 3.0) - t * 2.9;
    var w: Wave;
    w.slope = vec2<f32>(
        cos(a) * 2.0 + cos(b) + cos(c) * 1.2 + cos(d) * 1.4,
        cos(a) - cos(b) * 2.0 + cos(c) * 1.2 - cos(d),
    ) / 5.0;
    w.top = (sin(a) + sin(b) + sin(c) * 0.7 + sin(d) * 0.7) / 3.4;
    return w;
}

fn tile(w: vec4<f32>) -> vec2<f32> {
    let v = floor(w.rgb * 255.0 + 0.5);
    let high = floor(v.b / 16.0);
    return vec2<f32>(v.r * 16.0 + high, v.g * 16.0 + v.b - high * 16.0) / 4095.0;
}

// A smooth area's steps (a sky's gradient, 8 bits a channel) evened out: the mean of four pixels
// around, if none of them is more than two steps off.
fn even(c: vec3<f32>, at: vec2<f32>, n: f32) -> vec3<f32> {
    let a = n * 6.2831853;
    let r = (4.0 + 12.0 * fract(n * 7.0)) / fx.view.xy;
    let x = vec2<f32>(cos(a), sin(a)) * r;
    let y = vec2<f32>(-sin(a), cos(a)) * r;
    let p = texel(t1, at + x).rgb;
    let q = texel(t1, at - x).rgb;
    let s = texel(t1, at + y).rgb;
    let t = texel(t1, at - y).rgb;
    let off = max(max(abs(p - c), abs(q - c)), max(abs(s - c), abs(t - c)));
    if max(off.r, max(off.g, off.b)) > 2.5 / 255.0 {
        return c;
    }
    return (p + q + s + t) / 4.0;
}

// t1 the world, t2 what is where, t3 the glow, t4 the shade, t5 the water.
@fragment
fn fs_whole(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let at = f.xy / fx.size.xy;
    let n = noise(f.xy);
    let own = textureLoad(t1, vec2<i32>(f.xy), 0);
    var c = own.rgb;
    let i = texel(t2, at);
    let p = seen(at, depth_of(i));
    let glow = textureSampleLevel(t3, smooth_, at, 0.0).rgb;
    let glows = min(max(glow.r, max(glow.g, glow.b)), 1.0);

    // Water: what is under it swims, and the waves catch the light.
    var sparkle = 0.0;
    var slope = vec2<f32>(0.0);
    if fx.more.z > 0.5 {
        let w = texel(t5, at);
        if w.a > 0.5 {
            let v = wave(tile(w));
            slope = v.slope;
            let there = at + v.slope * 3.0 * fx.amount.w / fx.view.xy;
            if texel(t5, there).a > 0.5 {
                c = texel(t1, there).rgb;
            }
            sparkle = pow(max(v.top, 0.0), 3.0);
        }
    }
    if i.a < 0.1 {
        c = mix(c, even(c, at, n), step(0.001, fx.amount.x));
    }

    // The shade, not where light lies over it.
    let shade = textureSampleLevel(t4, smooth_, at, 0.0).r;
    if i.a > 0.9 {
        c *= mix(1.0, shade, fx.amount.y * (1.0 - min(glows * 1.5, 1.0)));
    }

    // What the lights throw on it.
    if i.a > 0.1 && fx.more.y > 0.5 {
        var dir = vec3<f32>(0.0);
        if i.a > 0.9 {
            dir = facing(t2, at, 5.0 / fx.view.xy);
        }
        var sum = vec3<f32>(0.0);
        for (var k = 0; k < i32(fx.more.y); k++) {
            let l = fx.lights[2 * k];
            let to = l.xyz - p;
            let far = length(to);
            let near = max(1.0 - far * far / (l.w * l.w), 0.0);
            // (A flat picture has no direction: lit from all sides.)
            let faces = select(0.4, 0.55 + 0.45 * max(dot(dir, to) / (far + 1.0), 0.0), i.a > 0.9);
            sum += fx.lights[2 * k + 1].rgb * near * near * faces;
        }
        // (Many lights, or one's very middle, no brighter than this.)
        sum = sum * fx.amount.z;
        sum = sum / (1.0 + max(sum.r, max(sum.g, sum.b)) * 0.6);
        let bright = dot(c, vec3<f32>(0.3, 0.6, 0.1));
        c += sum * (c * 2.2 + bright * 0.4 + 0.045) * (1.0 - bright);
        c += sum * sparkle * 0.5 * fx.amount.w;
    }
    c += sparkle * (0.12 + 0.6 * dot(c, vec3<f32>(0.3, 0.6, 0.1))) * 0.45 * fx.amount.w;

    // The glow, over all.
    // (What is bright already takes less of it: a beam keeps its streaks.)
    let g = glow * fx.amount.x * (1.0 - 0.55 * glows);
    c = 1.0 - (1.0 - clamp(c, vec3<f32>(0.0), vec3<f32>(1.0))) * (1.0 - g);

    // The world's mood, and the last steps hidden.
    let grey = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    c = mix(vec3<f32>(grey), c, fx.tint.w) * fx.tint.rgb;
    // (The contrast not in the dark, of which the game has enough.)
    c = mix(c, c * c * (3.0 - 2.0 * c), fx.more.x * smoothstep(0.15, 0.5, grey));
    c += (n + noise(f.yx + 17.0) - 1.0) / 255.0 * step(0.001, fx.amount.x);
    return vec4<f32>(c, own.a);
}
