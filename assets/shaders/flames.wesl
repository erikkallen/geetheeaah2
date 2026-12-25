// Fire seen from above, for src/flames.rs: flames licking up the screen from something burning, a
// line (a car) or a round patch (petrol on the ground), worked out per pixel, so it never repeats.
import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::globals};

struct Fire {
    // which way the burning line runs, on the ground
    axis: vec2<f32>,
    // in cells: half the quad, half the line, how far around it burns, how high flames lick
    half: f32,
    line: f32,
    radius: f32,
    lick: f32,
    // so no two burn alike
    seed: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> fire: Fire;

// a pixel of the fire: about as big as those of the cars
const PIXEL: f32 = 1.0 / 96.0;

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(vec3(p.xyx) * 0.1031);
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let top = mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x);
    let low = mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x);
    return mix(top, low, u.y);
}

// finer and finer, the finer the faster it rises (down the image is +y)
fn rising(p: vec2<f32>, t: f32) -> f32 {
    return 0.55 * noise(p + vec2(0.0, t)) + 0.3 * noise(p * 2.1 + vec2(7.3, t * 2.6)) + 0.15 * noise(p * 4.3 + vec2(3.1, t * 6.0));
}

// 1 in the middle of what burns, 0 at its edge
fn burning(p: vec2<f32>, radius: f32) -> f32 {
    let along = clamp(dot(p, fire.axis), -fire.line, fire.line);
    return clamp(1.0 - distance(p, fire.axis * along) / radius, 0.0, 1.0);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = (floor((in.uv - 0.5) * 2.0 * fire.half / PIXEL) + 0.5) * PIXEL;
    let t = globals.time + fire.seed * 17.0;
    // tongues about this wide
    let scale = 0.09;

    // the hottest of what burns below here on the screen: narrower and cooler the higher it got
    var heat = 0.0;
    var reach = 0.0;
    for (var i = 0; i < 8; i++) {
        let h = f32(i) / 7.0;
        let sway = (noise(vec2(p.x / scale * 0.5 + fire.seed, (p.y + h * fire.lick) / scale * 0.6 + t * 3.0)) - 0.5) * h * fire.lick * 0.8;
        let below = p + vec2(sway, h * fire.lick);
        heat = max(heat, sqrt(burning(below, fire.radius * (1.0 - 0.35 * h))) * (1.0 - 0.75 * h));
        reach = max(reach, burning(p + vec2(0.0, h * fire.lick * 2.0), fire.radius));
    }
    // eaten away by noise that rises with it, stretched upwards
    let eaten = rising(vec2(p.x / scale + fire.seed * 9.0, p.y / scale * 0.55), t * 3.2);
    // and not everywhere at once: patches that come and go, what burns shows in between
    let patches = noise(p / 0.17 + vec2(fire.seed * 31.0, t * 0.9));
    let v = heat * 1.4 - eaten * 1.1 - patches * 0.42;

    var colour = mix(vec3(0.30, 0.01, 0.01), vec3(0.86, 0.06, 0.01), smoothstep(0.0, 0.16, v));
    colour = mix(colour, vec3(1.0, 0.30, 0.02), smoothstep(0.12, 0.34, v));
    colour = mix(colour, vec3(1.0, 0.66, 0.10), smoothstep(0.32, 0.58, v));
    colour = mix(colour, vec3(1.0, 0.93, 0.55), smoothstep(0.58, 0.85, v));
    var alpha = smoothstep(0.0, 0.1, v) * mix(0.75, 0.97, smoothstep(0.1, 0.4, v));

    // sparks: one in some squares of a grid that rises
    let grid = 0.07;
    let g = p + vec2(0.0, t * 0.45);
    let id = floor(g / grid);
    let at = (id + 0.25 + 0.5 * vec2(hash(id + 5.0), hash(id + 9.0))) * grid + vec2(0.012 * sin(t * 6.0 + id.x), 0.0);
    if (hash(id + fire.seed) > 0.9 && reach > 0.45 && max(abs(g.x - at.x), abs(g.y - at.y)) < PIXEL * 1.1) {
        colour = vec3(1.0, 0.5, 0.08);
        alpha = 1.0;
    }
    if (alpha < 0.02) {
        discard;
    }
    return vec4(colour, alpha);
}
