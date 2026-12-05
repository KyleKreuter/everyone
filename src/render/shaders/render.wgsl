// SPDX-License-Identifier: GPL-3.0-or-later
//
// Frame rendering on the GPU: place pixels, let the pixel nearest to each cell centre
// claim the cell, fill all cells with jump flooding, and shade. The motion functions
// mirror src/motion.rs line by line; a change there needs the same change here.

struct Params {
    width: u32,
    height: u32,
    count: u32,
    easing: u32,
    t: f32,
    stagger: f32,
    swirl: f32,
    inv_noise_scale: f32,
    noise_seed: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

struct Step {
    step: i32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

const NONE: u32 = 0xffffffffu;

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> starts: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read> ends: array<vec2<f32>>;
@group(0) @binding(3) var<storage, read> delays: array<f32>;
@group(0) @binding(4) var<storage, read> colors: array<u32>;
@group(0) @binding(5) var<storage, read_write> positions: array<vec2<f32>>;
@group(0) @binding(6) var<storage, read_write> cells_in: array<atomic<u32>>;
@group(0) @binding(7) var<storage, read_write> cells_out: array<atomic<u32>>;
@group(0) @binding(8) var<storage, read_write> frame: array<u32>;
@group(1) @binding(0) var<uniform> jfa: Step;

fn ease(code: u32, u: f32) -> f32 {
    if (code == 1u) {
        if (u < 0.5) {
            return 4.0 * u * u * u;
        }
        let v = 2.0 - 2.0 * u;
        return 1.0 - v * v * v * 0.5;
    }
    if (code == 2u) {
        let v = 1.0 - u;
        return 1.0 - v * v * v;
    }
    return u;
}

fn pcg(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn lattice(ix: i32, iy: i32, seed: u32) -> f32 {
    let h = pcg((bitcast<u32>(ix) * 0x8da6b343u) ^ pcg((bitcast<u32>(iy) * 0xd8163841u) ^ seed));
    return f32(h >> 8u) * (2.0 / 16777216.0) - 1.0;
}

fn curl(x: f32, y: f32, seed: u32) -> vec2<f32> {
    let fx0 = floor(x);
    let fy0 = floor(y);
    let ix = i32(fx0);
    let iy = i32(fy0);
    let fx = x - fx0;
    let fy = y - fy0;
    let a = lattice(ix, iy, seed);
    let b = lattice(ix + 1, iy, seed);
    let c = lattice(ix, iy + 1, seed);
    let d = lattice(ix + 1, iy + 1, seed);
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let dsx = 6.0 * fx * (1.0 - fx);
    let dsy = 6.0 * fy * (1.0 - fy);
    let k = a - b - c + d;
    let dvdx = dsx * ((b - a) + k * sy);
    let dvdy = dsy * ((c - a) + k * sx);
    return vec2<f32>(dvdy, -dvdx);
}

fn position(start: vec2<f32>, end: vec2<f32>, delay: f32, t: f32) -> vec2<f32> {
    let u = clamp((t - delay * params.stagger) / (1.0 - params.stagger), 0.0, 1.0);
    let e = ease(params.easing, u);
    let bx = start.x + (end.x - start.x) * e;
    let by = start.y + (end.y - start.y) * e;
    let w = 4.0 * e * (1.0 - e) * params.swirl;
    let c = curl(bx * params.inv_noise_scale, by * params.inv_noise_scale, params.noise_seed);
    return vec2<f32>(bx + c.x * w, by + c.y * w);
}

fn cell_count() -> u32 {
    return params.width * params.height;
}

// Thread index of a dispatch that may be split over the y dimension.
fn thread_index(gid: vec3<u32>, groups: vec3<u32>) -> u32 {
    return gid.x + gid.y * groups.x * 256u;
}

@compute @workgroup_size(256)
fn clear(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    let i = thread_index(gid, groups);
    if (i >= cell_count()) {
        return;
    }
    atomicStore(&cells_in[i], NONE);
    atomicStore(&cells_out[i], NONE);
}

// Cell index and squared distance to the cell centre (as bits) of a position.
// Squared distances are never negative, so their bit patterns order like the values.
fn cell_of(p: vec2<f32>) -> vec2<u32> {
    let cx = clamp(i32(floor(p.x)), 0, i32(params.width) - 1);
    let cy = clamp(i32(floor(p.y)), 0, i32(params.height) - 1);
    let dx = p.x - (f32(cx) + 0.5);
    let dy = p.y - (f32(cy) + 0.5);
    return vec2<u32>(u32(cy) * params.width + u32(cx), bitcast<u32>(dx * dx + dy * dy));
}

// Computes every position of the flow motion and records, per cell, the smallest
// distance to its centre.
@compute @workgroup_size(256)
fn place(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    let i = thread_index(gid, groups);
    if (i >= params.count) {
        return;
    }
    let p = position(starts[i], ends[i], delays[i], params.t);
    positions[i] = p;
    let c = cell_of(p);
    atomicMin(&cells_out[c.x], c.y);
}

// Like `place`, for positions uploaded by the host. A separate entry point keeps the
// code generated for `place` unchanged, so both backends keep agreeing on flow frames.
@compute @workgroup_size(256)
fn place_given(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    let i = thread_index(gid, groups);
    if (i >= params.count) {
        return;
    }
    let c = cell_of(positions[i]);
    atomicMin(&cells_out[c.x], c.y);
}

// Puts into every cell the pixel nearest to its centre, lowest index on ties.
@compute @workgroup_size(256)
fn claim(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    let i = thread_index(gid, groups);
    if (i >= params.count) {
        return;
    }
    let c = cell_of(positions[i]);
    if (atomicLoad(&cells_out[c.x]) == c.y) {
        atomicMin(&cells_in[c.x], i);
    }
}

fn dist2(cell: vec2<f32>, id: u32) -> f32 {
    let d = positions[id] - cell;
    return d.x * d.x + d.y * d.y;
}

@compute @workgroup_size(256)
fn flood(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    let i = thread_index(gid, groups);
    if (i >= cell_count()) {
        return;
    }
    let x = i32(i % params.width);
    let y = i32(i / params.width);
    let cell = vec2<f32>(f32(x) + 0.5, f32(y) + 0.5);
    var best = atomicLoad(&cells_in[i]);
    var best_d = 3.4e38;
    if (best != NONE) {
        best_d = dist2(cell, best);
    }
    let s = jfa.step;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            let nx = x + dx * s;
            let ny = y + dy * s;
            if (nx < 0 || ny < 0 || nx >= i32(params.width) || ny >= i32(params.height)) {
                continue;
            }
            let cand = atomicLoad(&cells_in[u32(ny) * params.width + u32(nx)]);
            if (cand == NONE) {
                continue;
            }
            let d = dist2(cell, cand);
            if (d < best_d || (d == best_d && cand < best)) {
                best = cand;
                best_d = d;
            }
        }
    }
    atomicStore(&cells_out[i], best);
}

@compute @workgroup_size(256)
fn shade(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    let i = thread_index(gid, groups);
    if (i >= cell_count()) {
        return;
    }
    let id = atomicLoad(&cells_in[i]);
    if (id == NONE) {
        frame[i] = 0xff000000u;
    } else {
        frame[i] = colors[id];
    }
}
