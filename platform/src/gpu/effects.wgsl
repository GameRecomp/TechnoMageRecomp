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
    // How the camera is turned (rows), beside them where it is in the world; how far it stands off, and
    // how much larger the world is than it sees it.
    turn: array<vec4<f32>, 3>,
    away: vec4<f32>,
    // From what the camera sees (less `away`) to the world, exactly.
    back: array<vec4<f32>, 3>,
    // How much of the grass's blades and of the stones' relief.
    grass: vec4<f32>,
    // Each light: where the camera sees it and how far it reaches; its colour.
    lights: array<vec4<f32>, 32>,
    // Where water was touched (x and z in the world), how long ago and how much; `more.w` of them.
    drops: array<vec4<f32>, 12>,
};
@group(0) @binding(0) var<uniform> fx: Fx;
@group(0) @binding(1) var t1: texture_2d<f32>;
@group(0) @binding(2) var t2: texture_2d<f32>;
@group(0) @binding(3) var t3: texture_2d<f32>;
@group(0) @binding(4) var t4: texture_2d<f32>;
@group(0) @binding(5) var t5: texture_2d<f32>;
@group(0) @binding(6) var smooth_: sampler;
@group(0) @binding(7) var games: sampler;
@group(0) @binding(8) var t6: texture_2d<f32>;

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

// --- What is where: the depth in 16 bits, what it is made of (a quarter grass, a half stone, 1
// a shining floor), and the kind (0 nothing, a third a flat picture, from a half on solid: a half, and a
// half of how bright the game lights it) ---

@fragment
fn fs_info(i: Drawn) -> @location(0) vec4<f32> {
    if textureSample(t1, games, i.uv).a < 0.1 {
        discard;
    }
    let v = floor(clamp(i.z, 0.0, 1.0) * 65535.0 + 0.5);
    let high = floor(v / 256.0);
    return vec4<f32>(high / 255.0, (v - high * 256.0) / 255.0, i.color.g, i.color.r);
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

// The water's surface: its depth, as above; how much of it (it fades away at the level's end); and
// whether ground is known under it (1), or it is only the sea's lower tile (0.8).
@fragment
fn fs_water(i: Drawn) -> @location(0) vec4<f32> {
    if hidden(i.at.xy / fx.size.xy, i.z) {
        discard;
    }
    let v = floor(clamp(i.z, 0.0, 1.0) * 65535.0 + 0.5);
    let high = floor(v / 256.0);
    return vec4<f32>(high / 255.0, (v - high * 256.0) / 255.0, i.color.r, i.color.g);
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
    if i.w < 0.45 {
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
        if j.w < 0.45 || there.x < 0.0 || there.y < 0.0 || there.x > 1.0 || there.y > 1.0 {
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
    // (With none of the same surface around, its own.)
    var sum = vec4<f32>(texel(t1, at).rgb, 1.0) * 0.0001;
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let there = at + (vec2<f32>(f32(x), f32(y)) + 0.5) * one;
            let w = max(0.0, 1.0 - abs(depth_of(texel(t2, there)) - z) * 60.0);
            sum += vec4<f32>(texel(t1, there).rgb, 1.0) * w;
        }
    }
    return vec4<f32>(sum.rgb / sum.w, 1.0);
}

// --- What the lamps throw on the world (t1: what is where), an eighth of it ------------------------

// Whether something stands between `p` and the light `to` away (1: nothing).
fn lit_from(p: vec3<f32>, to: vec3<f32>, n: f32) -> f32 {
    var open = 1.0;
    for (var k = 0; k < 12; k++) {
        // (Not at its very start, nor at the lamp itself.)
        let by = 0.05 + 0.62 * (f32(k) + n) / 12.0;
        let q = p + to * by;
        let there = (q.xy * fx.lens.x / max(q.z, 1.0) + fx.lens.yz + 0.5) / fx.view.xy;
        if there.x < 0.0 || there.y < 0.0 || there.x > 1.0 || there.y > 1.0 {
            break;
        }
        let i = place(t1, there);
        let behind = q.z - i.z;
        if i.w > 0.1 && behind > 7.0 && behind < 110.0 {
            open = 0.22;
            break;
        }
    }
    return open;
}

@fragment
fn fs_lit(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let at = f.xy / fx.size.xy;
    let i = place(t1, at);
    if i.w < 0.1 {
        return vec4<f32>(0.0);
    }
    let p = i.xyz;
    let solid = i.w > 0.45;
    var dir = vec3<f32>(0.0);
    if solid {
        dir = facing(t1, at, 5.0 / fx.view.xy);
    }
    let n = noise(f.xy);
    var sum = vec3<f32>(0.0);
    for (var k = 0; k < i32(fx.more.y); k++) {
        let l = fx.lights[2 * k];
        let to = l.xyz - p;
        let far = length(to);
        if far > l.w {
            continue;
        }
        // As light falls off, and gently to nothing at its reach.
        let e = far / l.w;
        let ends = (1.0 - e * e) * (1.0 - e * e);
        let near = ends / (1.0 + 4.5 * e * e);
        // (A flat picture has no direction: lit from all sides. And light comes round a little.)
        let faces = select(0.6, 0.35 + 0.65 * max(dot(dir, to) / (far + 1.0), 0.0), solid);
        var open = 1.0;
        if k < 10 && near > 0.03 {
            open = lit_from(p, to, n);
        }
        sum += fx.lights[2 * k + 1].rgb * near * faces * open;
    }
    // (Many lamps beside each other are not as bright as all of them together.)
    let most = max(sum.r, max(sum.g, sum.b));
    sum /= 1.0 + 0.35 * max(most - 0.6, 0.0);
    return vec4<f32>(sum / 8.0, 1.0);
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

// --- Water --------------------------------------------------------------------------------------------

// A place the camera sees at `p`, in the world (y up; a tile is 2048 wide), and a direction the other way.
fn in_world(p: vec3<f32>) -> vec3<f32> {
    let q = p - fx.away.xyz;
    let turned = vec3<f32>(dot(fx.back[0].xyz, q), dot(fx.back[1].xyz, q), dot(fx.back[2].xyz, q));
    return turned + vec3<f32>(fx.turn[0].w, fx.turn[1].w, fx.turn[2].w);
}

fn as_seen(d: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(fx.turn[0].xyz, d), dot(fx.turn[1].xyz, d), dot(fx.turn[2].xyz, d));
}

// The slope of the water at a place: waves of many lengths and directions, bent by the long ones, so
// that nothing repeats.
fn slope(at: vec2<f32>, t: f32) -> vec2<f32> {
    var p = at * 0.0031;
    var sum = vec2<f32>(0.0);
    var high = 0.085;
    var a = 0.6;
    for (var k = 0; k < 6; k++) {
        let d = vec2<f32>(cos(a), sin(a));
        let c = cos(dot(p, d) + t * (0.9 + 0.23 * f32(k)));
        sum += d * c * high;
        p = p * 1.62 + d.yx * c * 0.55;
        high *= 0.86;
        a += 2.17;
    }
    return sum;
}

// The slope of the rings that spread from where the water was touched.
fn rings(at: vec2<f32>) -> vec2<f32> {
    var sum = vec2<f32>(0.0);
    for (var k = 0; k < i32(fx.more.w); k++) {
        let d = fx.drops[k];
        let to = at - d.xy;
        let far = length(to);
        let age = d.z;
        // Three waves behind each other that run outward, wider and flatter with time.
        let wide = 210.0 + 110.0 * age;
        let off = (far - 1700.0 * age) / wide;
        let there = exp(-off * off * 0.5) * exp(-1.1 * age) * smoothstep(0.0, 160.0, far);
        sum += to / max(far, 1.0) * cos(off * 3.6) * there * d.w * 0.42;
    }
    return sum;
}

// Two numbers of 0..1 for a cell.
fn cell(c: vec2<f32>) -> vec2<f32> {
    let p = fract(c * vec2<f32>(0.1031, 0.1030) + 0.37);
    let q = p + dot(p, p.yx + 33.33);
    return fract(vec2<f32>((q.x + q.y) * q.x * 7.31, (q.x + q.y) * q.y * 5.17));
}

// The net of light on the ground of shallow water: where cells that wander meet.
fn net(at: vec2<f32>, t: f32) -> f32 {
    let c = floor(at);
    let f = at - c;
    var near = 8.0;
    var next = 8.0;
    for (var y = -1; y < 2; y++) {
        for (var x = -1; x < 2; x++) {
            let o = vec2<f32>(f32(x), f32(y));
            let r = cell(c + o);
            let d = length(o + 0.5 + 0.42 * sin(t + 6.2831853 * r) - f);
            next = min(next, max(near, d));
            near = min(near, d);
        }
    }
    return 1.0 - smoothstep(0.0, 0.16, next - near);
}

// What the water mirrors: from `p` along `d` until something of the world is met (its colour, 1), else
// nothing.
fn mirrored(p: vec3<f32>, d: vec3<f32>) -> vec4<f32> {
    var far = 10.0;
    for (var k = 0; k < 18; k++) {
        let q = p + d * far;
        if q.z < 1.0 {
            break;
        }
        var there = (q.xy * fx.lens.x / q.z + fx.lens.yz + 0.5) / fx.view.xy;
        if there.x < 0.0 || there.y < 0.0 || there.x > 1.0 || there.y > 1.0 {
            break;
        }
        let i = place(t2, there);
        let behind = q.z - i.z;
        if i.w > 0.1 && behind > 0.0 && behind < 30.0 + far * 0.25 {
            // Closer to where it is met.
            var a = far / 1.24;
            var b = far;
            for (var j = 0; j < 4; j++) {
                let m = p + d * (a + b) * 0.5;
                let on = (m.xy * fx.lens.x / m.z + fx.lens.yz + 0.5) / fx.view.xy;
                let there_ = place(t2, on);
                if there_.w > 0.1 && m.z > there_.z {
                    b = (a + b) * 0.5;
                    there = on;
                } else {
                    a = (a + b) * 0.5;
                }
            }
            let edge = min(min(there.x, 1.0 - there.x), min(there.y, 1.0 - there.y));
            return vec4<f32>(texel(t1, there).rgb, smoothstep(0.0, 0.06, edge));
        }
        far *= 1.24;
    }
    return vec4<f32>(0.0);
}

struct Water {
    color: vec3<f32>,
    // Its surface's direction, as the camera sees it, and where it is.
    dir: vec3<f32>,
    p: vec3<f32>,
};

// The water at `at`, `surface` its depth, over the ground at `ground`: the game's tiles, whose pattern
// is smoothed away, with waves of its own that bend what is seen through them, mirror what stands
// around and glitter, a net of light in the shallows and foam along the shore. `known`: there is ground
// (at the end of what is drawn the game fades the sea's away: it is deep then); `alone`: only the lower tile.
fn water(at: vec2<f32>, surface: f32, ground: vec3<f32>, known: bool, alone: bool) -> Water {
    let much = fx.amount.w;
    let t = fx.lens.w;
    let p = seen(at, surface);
    let w = in_world(p).xz;
    let touch = rings(w);
    let s = slope(w, t) + touch;
    let up = normalize(vec3<f32>(-s.x, 1.0, -s.y));
    let dir = as_seen(up);
    let deep = select(450.0, max(ground.z - p.z, 0.0), known);

    // Through it: bent, and the tiles' own pattern smoothed.
    let bent = as_seen(vec3<f32>(up.x, 0.0, up.z)).xy * (10.0 + min(deep, 60.0) * 0.15);
    var through = vec3<f32>(0.0);
    var n = 0.0;
    for (var k = 0; k < 9; k++) {
        let a = f32(k) * 2.3999632;
        let r = sqrt(f32(k) / 9.0) * 9.0;
        let there = at + (bent + vec2<f32>(cos(a), sin(a)) * r) / fx.view.xy;
        if texel(t5, there).a > 0.5 {
            through += texel(t1, there).rgb;
            n += 1.0;
        }
    }
    let own = texel(t1, at).rgb;
    through = select(own, through / max(n, 1.0), n > 0.5);
    // (The lower tile alone is brighter than with the upper one over it.)
    through *= select(1.0, 0.86, alone);
    let light = dot(through, vec3<f32>(0.3, 0.6, 0.1));
    // Deeper is darker and bluer.
    let depth = 1.0 - exp(-deep / 110.0);
    var c = through * mix(vec3<f32>(1.05, 1.08, 1.06), vec3<f32>(0.76, 0.88, 0.95), depth);
    let web = net(w / 330.0 + s * 1.5, t * 0.9) * net(w.yx / 410.0 - s, t * 0.7 + 2.0);
    c += through * web * mix(0.9, 0.3, depth);

    // What it mirrors: the world, else the sky, as bright as the water is lit.
    let eye = normalize(p);
    let bounce = reflect(eye, dir);
    let flat_ = 1.0 - max(dot(-eye, dir), 0.0);
    let mirror = 0.06 + 0.70 * pow(flat_, 3.0);
    let sky = vec3<f32>(0.70, 0.86, 1.0) * min(light * 1.7, 0.95);
    // (Mirrored by calmer water than it is, or it would fall to pieces.)
    let calm = normalize(as_seen(normalize(vec3<f32>(-s.x * 0.35, 1.0, -s.y * 0.35))));
    let met = mirrored(p, reflect(eye, calm));
    c = mix(c, sky, mirror * 0.8);
    c = mix(c, met.rgb, met.a * min(mirror + 0.28, 0.75));

    // The sun, or the moon, on the waves.
    let half_ = normalize(as_seen(normalize(vec3<f32>(0.35, 0.80, 0.48))) - eye);
    // (Sparks: only where finer waves, too, turn to it.)
    let fine = slope(w.yx * 3.7 + 900.0, t * 1.6);
    let spark = normalize(dir + as_seen(vec3<f32>(fine.x, 0.0, fine.y)) * 0.5);
    let glint = pow(max(dot(spark, half_), 0.0), 700.0);
    c += vec3<f32>(1.0, 0.97, 0.88) * glint * min(light * light * 2.5, 0.8);

    // The rings' crests.
    c += (vec3<f32>(0.75, 0.90, 1.0) * light + 0.03) * min(length(touch) * 1.3, 0.8);

    // Foam where it meets the shore (what borders it lies as near), lapping.
    var shore = 0.0;
    for (var k = 0; k < 8; k++) {
        let a = f32(k) * 0.7853982 + 0.3;
        let r = 3.5 + 3.5 * f32(k % 2);
        let there = at + vec2<f32>(cos(a), sin(a)) * r / fx.view.xy;
        if texel(t5, there).a < 0.5 {
            let b = place(t2, there);
            shore += select(0.0, 1.0, b.w > 0.45 && abs(b.z - p.z) < 45.0);
        }
    }
    let lap = 0.5 + 0.5 * sin(t * 1.1 + w.x * 0.004 + w.y * 0.003);
    let bubbles = net(w / 120.0 + s * 2.0, t * 0.6);
    let foam = smoothstep(0.15, 0.9, shore / 8.0 + 0.25 * lap) * step(0.5, shore);
    c = mix(c, vec3<f32>(0.92, 0.97, 1.0) * min(light * 1.9 + 0.04, 1.0), foam * (0.35 + 0.45 * bubbles));

    var out: Water;
    out.color = mix(own, c, much);
    out.dir = dir;
    out.p = p;
    return out;
}

// --- Grass and stone --------------------------------------------------------------------------------

// How much of a colour is grass's.
fn green(c: vec3<f32>) -> f32 {
    return smoothstep(0.02, 0.12, (c.g - max(c.r * 0.98, c.b * 1.25)) / (c.g + 0.02));
}

// Two numbers of 0..1 for a blade.
fn blade(c: vec2<f32>) -> vec2<f32> {
    var p = fract(c.xyx * vec3<f32>(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yzx + 33.33);
    return fract((p.xx + p.yz) * p.zy);
}

// Grass on the ground at `at` (`p`): blades that stand on it. The look goes down through heights above the
// ground; where it meets a blade, that has the colour of the ground it grows from, darker at its foot,
// lighter at its tip, and the wind bends it. They stand in no rows, their edges are as soft as a pixel is
// wide, and where a pixel holds a whole blade only the ground's colour is left: else they make a moire.
fn blades(at: vec2<f32>, p: vec3<f32>, c: vec3<f32>) -> vec3<f32> {
    let w = in_world(p);
    let look = normalize(w - in_world(vec3<f32>(0.0)));
    let down = max(-look.y, 0.25);
    let t = fx.lens.w;
    let wind = sin(t * 1.3 + w.x * 0.0016 + w.z * 0.0011) + 0.4 * sin(t * 3.1 + w.x * 0.006);
    let coarse = max(fx.view.x / fx.size.x, 1.0);
    let wide = 118.0;
    let tall = 270.0;
    // How much of a blade's room a pixel covers (more along the look, which meets the ground aslant).
    let pixel = p.z / fx.lens.x * fx.away.w * coarse / wide / sqrt(down);
    let fine = 1.0 - smoothstep(0.38, 0.85, pixel);
    // Tufts: broad and soft, so that the ground is not even where the blades are not seen.
    let tuft = sin(w.x * 0.0083 + 1.7 * sin(w.z * 0.0061)) * sin(w.z * 0.0097 + 1.3 * sin(w.x * 0.0047));
    let g0 = green(c);
    let plain = c * (1.0 + 0.07 * tuft * g0);
    if fine <= 0.0 {
        return plain;
    }
    var sum = vec3<f32>(0.0);
    var open = 1.0;
    for (var k = 0; k < 7; k++) {
        let h = 1.0 - (f32(k) + 0.5) / 7.0;
        let g = w.xz - look.xz / down * h * tall + vec2<f32>(34.0, 16.0) * wind * h * h;
        // Turned and bent: no row lies along the tiles or the screen.
        let b = g + 31.0 * sin(g.yx * vec2<f32>(0.0131, 0.0113) + vec2<f32>(0.0, 2.1));
        let q = vec2<f32>(b.x * 0.829 - b.y * 0.559, b.x * 0.559 + b.y * 0.829) / wide;
        let corner = floor(q - 0.5);
        var most = 0.0;
        var own = vec2<f32>(0.0);
        var foot = vec2<f32>(0.0);
        for (var j = 0; j < 4; j++) {
            let n = corner + vec2<f32>(f32(j & 1), f32(j >> 1u));
            let r = blade(n);
            let to = n + 0.5 + (r - 0.5) * 0.8 - q;
            // As high as its number says, thinner to the tip.
            let there = smoothstep(-0.10, 0.10, fract(r.x * 7.0 + r.y) * 0.7 + 0.3 - h);
            let soft = 0.10 + pixel * 0.7;
            let cover = there * (1.0 - smoothstep(-soft, soft, length(to) - 0.46 * (1.15 - h)));
            if cover > most {
                most = cover;
                own = r;
                foot = to * wide;
            }
        }
        if most > 0.02 {
            // The ground it grows from (`foot` turned back).
            let root = g + vec2<f32>(foot.x * 0.829 + foot.y * 0.559, foot.y * 0.829 - foot.x * 0.559);
            let r = as_seen(vec3<f32>(root.x, w.y, root.y) - vec3<f32>(fx.turn[0].w, fx.turn[1].w, fx.turn[2].w));
            let v = r / fx.away.w + fx.away.xyz;
            let there = (v.xy * fx.lens.x / max(v.z, 1.0) + fx.lens.yz + 0.5) / fx.view.xy;
            let ground = texel(t1, there).rgb;
            let stuff = texel(t2, there).b;
            let grows = most * smoothstep(0.15, 0.45, green(ground)) * select(0.0, 1.0, stuff > 0.15 && stuff < 0.4);
            // Velvet: the tips catch the light, more where one looks along them.
            let sheen = h * h * (0.30 + 0.20 * own.y + 0.15 * wind) * (1.6 - down);
            let color = ground * (0.72 + 0.56 * h) + vec3<f32>(0.75, 1.0, 0.45) * ground.g * sheen * 0.5;
            sum += color * grows * open;
            open *= 1.0 - grows;
            if open < 0.04 {
                break;
            }
        }
    }
    let grass = sum * (1.0 + 0.07 * tuft) + c * mix(1.0, 0.82, g0) * open;
    // (The ground shows through: the grass is not to stand out from what is around it.)
    return mix(plain, grass, 0.72 * fine);
}

// The relief of a stone's own pattern: what is light stands out, lit from above.
fn relief(at: vec2<f32>) -> f32 {
    let sun = as_seen(normalize(vec3<f32>(0.35, 0.80, 0.48))).xy;
    let l = sun / max(length(sun), 0.01) / fx.view.xy;
    let grey = vec3<f32>(0.3, 0.6, 0.1);
    let fine = dot(texel(t1, at - l * 0.9).rgb - texel(t1, at + l * 0.9).rgb, grey);
    let wide = dot(texel(t1, at - l * 2.6).rgb - texel(t1, at + l * 2.6).rgb, grey);
    return clamp((fine + wide * 0.7) * -0.9, -0.22, 0.22);
}

// A shining floor at `at`: it mirrors what stands on it and the walls around, sharp near them and less so
// farther off, less in its joints (its dark lines).
fn floor_(at: vec2<f32>, p: vec3<f32>, c: vec3<f32>, n: f32) -> vec3<f32> {
    let eye = normalize(p);
    let bright = dot(c, vec3<f32>(0.3, 0.6, 0.1));
    // Its pattern's relief bends the picture a little.
    let e = 1.2 / fx.view.xy;
    let grey = vec3<f32>(0.3, 0.6, 0.1);
    let dx = dot(texel(t1, at + vec2<f32>(e.x, 0.0)).rgb - texel(t1, at - vec2<f32>(e.x, 0.0)).rgb, grey);
    let dy = dot(texel(t1, at + vec2<f32>(0.0, e.y)).rgb - texel(t1, at - vec2<f32>(0.0, e.y)).rgb, grey);
    var sum = vec4<f32>(0.0);
    for (var k = 0; k < 4; k++) {
        let a = (f32(k) + n) * 1.5707963;
        let up = vec3<f32>(dx * 0.10 + cos(a) * 0.012, 1.0, dy * 0.10 + sin(a) * 0.012);
        let met = mirrored(p, reflect(eye, normalize(as_seen(normalize(up)))));
        sum += vec4<f32>(met.rgb * met.a, met.a);
    }
    sum /= 4.0;
    let flat_ = 1.0 - max(dot(-eye, as_seen(vec3<f32>(0.0, 1.0, 0.0))), 0.0);
    let much = (0.34 + 0.5 * flat_ * flat_) * smoothstep(0.01, 0.10, bright) * fx.grass.y;
    return c * (1.0 - 0.35 * much * sum.a) + sum.rgb * much;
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
    let glow = textureSampleLevel(t3, smooth_, at, 0.0).rgb;
    let glows = min(max(glow.r, max(glow.g, glow.b)), 1.0);

    // Water in its place.
    var p = seen(at, depth_of(i));
    var dir = vec3<f32>(0.0);
    var wet = false;
    if fx.more.z > 0.5 && fx.amount.w > 0.0 {
        let w = texel(t5, at);
        if w.a > 0.5 {
            let there = water(at, depth_of(w), p, w.a > 0.9 && i.a > 0.1, w.a < 0.9);
            c = mix(c, there.color, w.b);
            dir = there.dir;
            p = there.p;
            wet = true;
        }
    }
    // Grass and stone: `i.b` is what the surface is made of.
    if i.a > 0.45 && !wet {
        if i.b > 0.75 && fx.grass.y > 0.0 {
            c = floor_(at, p, c, n);
        } else if i.b > 0.4 {
            c *= 1.0 + relief(at) * fx.grass.y;
        } else if i.b > 0.15 && fx.grass.x > 0.0 {
            // Stones between it as stones, and its blades lean over a path's border.
            let g = green(c);
            var near = g;
            for (var k = 0; k < 4 && near <= 0.0; k++) {
                let o = vec2<f32>(f32(k - 1) * 5.0 * f32(k & 1), 7.0 + 7.0 * f32(k >> 1u));
                near = green(texel(t1, at + o / fx.view.xy * fx.view.y / 1080.0).rgb);
            }
            c *= 1.0 + relief(at) * fx.grass.y * (1.0 - g);
            if near > 0.0 {
                c = mix(c, blades(at, p, c), fx.grass.x);
            }
        }
    }
    if i.a < 0.1 {
        c = mix(c, even(c, at, n), step(0.001, fx.amount.x));
    }

    // The shade, not where light lies over it.
    let shade = textureSampleLevel(t4, smooth_, at, 0.0).r;
    if i.a > 0.45 && !wet {
        c *= mix(1.0, shade, fx.amount.y * (1.0 - min(glows * 1.5, 1.0)));
    }

    // What the lamps throw on it: its own colour, in theirs.
    if i.a > 0.1 && fx.more.y > 0.5 {
        // (Water takes little of it: it mirrors the lamp.)
        let lit = textureSampleLevel(t6, smooth_, at, 0.0).rgb * 8.0 * fx.amount.z * select(1.0, 0.18, wet);
        let bright = dot(c, vec3<f32>(0.3, 0.6, 0.1));
        // What it would be in full light: the game's own light taken out.
        let game = select(0.7, max(i.a * 2.0 - 1.0, 0.10), i.a > 0.45);
        let full = min(c / game + 0.01, vec3<f32>(1.0));
        let much = lit * full;
        // (What is bright already takes less.)
        c += much / (1.0 + max(much.r, max(much.g, much.b)) * 0.55) * (1.0 - 0.7 * bright);
        if wet || i.b > 0.75 {
            // Their path on waves and shining floors.
            if !wet {
                dir = as_seen(vec3<f32>(0.0, 1.0, 0.0));
            }
            var gleam = vec3<f32>(0.0);
            for (var k = 0; k < i32(fx.more.y); k++) {
                let l = fx.lights[2 * k];
                let to = l.xyz - p;
                let far = length(to);
                let near = max(1.0 - far * far / (l.w * l.w), 0.0);
                let h = normalize(to / (far + 1.0) - normalize(p));
                let l_ = fx.lights[2 * k + 1].rgb;
                let strong = max(l_.r, max(l_.g, l_.b));
                let hue = mix(vec3<f32>(1.0), l_ / max(strong, 0.01), 0.35);
                gleam += hue * min(strong, 1.5) * near * pow(max(dot(dir, h), 0.0), 160.0);
            }
            c += gleam * select(0.10, 0.22, wet) * fx.amount.w;
        }
    }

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
