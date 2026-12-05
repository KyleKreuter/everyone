# Design

## Context

The repository is empty apart from OpenSpec. The motivation and scope are in
`proposal.md`; the behaviour is defined by the specs of this change. Two prototypes
written before this change shaped the decisions below:

- The swap heuristic of the original obamify needs 9 ns per swap evaluation on one
  Apple M3 Pro core: 2.2 s at 128×128 and 13.3 s at 256×256. Extrapolated to 1920×1080
  it needs about 53 billion evaluations, about 8 minutes.
- Sliced optimal transport (SOT) with 64 iterations assigned 2,073,600 pixels in 1.98 s
  on the same machine with `rayon`. A luminance-only sort took 19 ms but produced
  visible horizontal streaks. A local swap refinement after SOT lowered the colour error
  slightly but made the result visibly noisier.

## Goals / Non-Goals

**Goals:**

- Full HD end to end (assignment, 300 frames, H.264) in well under a minute on a
  2023 laptop with a GPU.
- Identical results across runs for identical inputs and options.
- A CPU path for every GPU step, so CI and machines without a GPU are supported.
- A small, documented library API behind the CLI, so the pipeline can be tested in parts.

**Non-Goals:**

- Optimal assignment (Hungarian or auction algorithm).
- Physics simulation with collisions between pixels.
- Real-time preview window or GUI.
- Bit-identical output between GPU vendors; only CPU output is bit-stable across
  machines.
- Linking ffmpeg as a library.

## Decisions

### 1. Assignment with sliced optimal transport

Each pixel becomes a point in five dimensions: OKLab colour `(L, a, b)` and position
`(λ·x/W, λ·y/W)`, where `W` is the output width and `λ` the proximity weight. Positions
are divided by the width for both axes so that the aspect ratio is kept.

For each iteration the algorithm draws a random unit direction, projects the moving
source cloud and the fixed reference cloud onto it, sorts both projections, pairs them
by rank and moves each source point along the direction by the difference of the paired
projections. After the last iteration, the pairing of that iteration's sort is the
assignment. Because both clouds have the same number of points, every sort pairing is
a permutation, so the result is always one-to-one.

Alternatives considered:

- Swap heuristic from obamify: correct but about 200 times slower at full HD (see Context).
- Hungarian algorithm: O(n³), not feasible for n = 2,073,600.
- Auction algorithm on the GPU: scales better than Hungarian but needs a dense or
  pruned cost structure and is a project of its own.
- Luminance sort: 100 times faster than SOT but ignores hue and position and shows streaks.
- SOT followed by local swaps: lower colour error, noisier image; left out.

### 2. OKLab as colour space

OKLab is perceptually more uniform than sRGB and needs only a few matrix multiplications
and cube roots per pixel. CIELAB was rejected because it needs a white point and is less
uniform in blue hues; plain sRGB was rejected because equal distances do not look equal.

### 3. Determinism without depending on thread count

- Sorting uses `rayon`'s parallel unstable sort with a total order on
  `(projection, index)`. With a total order the sorted result is unique, so the
  number of threads cannot change it.
- Random numbers come from an in-crate SplitMix64 generator seeded with the user seed.
  An in-crate generator keeps the stream stable across dependency updates; the `rand`
  crate does not guarantee stable streams across major versions.

### 4. Analytic trajectories instead of a physics simulation

The position of pixel `i` at normalised time `t` is computed directly:

```
u = clamp((t − d_i·s) / (1 − s), 0, 1)       // s = stagger, d_i = delay value
e = ease(u)
p = a_i + (b_i − a_i)·e + A·4e(1 − e)·curl(a_i + (b_i − a_i)·e)
```

`a_i` and `b_i` are the pixel centres of source and assigned position, `A` is the swirl
amplitude and `curl` is the curl of a 2D value-noise potential, normalised to unit
length on average. The factor `4e(1 − e)` is exactly 0 at `e = 0` and `e = 1`, and
pixel centres `k + 0.5` with `k < 2^24` are exact in `f32`, so the start and end frames
are exact on both backends.

Alternatives considered: the spring and repulsion simulation of obamify. It needs a
neighbour search per frame, depends on the previous frame (no random access to frames,
no parallelism across frames) and does not guarantee exact end frames.

### 5. Voronoi frames with splatting and jump flooding

Each frame is built in five passes:

1. Compute all pixel positions for time `t`, and record per frame cell the smallest
   squared distance of a pixel to the cell centre (an atomic minimum on the bit pattern,
   which orders like the value for non-negative floats).
2. Claim: the pixel whose distance equals the recorded minimum writes its index into the
   cell with an atomic minimum, so ties resolve to the lowest index.
3. Jump flooding (JFA): `ceil(log2(max(W, H)))` passes with step sizes from half the
   largest power of two down to 1, followed by two extra passes with steps 2 and 1. Each
   cell keeps the candidate with the smallest `(squared distance, index)`.
4. Shade: each cell takes the colour of its winning pixel.

At `t = 0` and `t = 1` every cell holds exactly one pixel at its centre, so the result
is exact. In between, pixels cluster: in a 64×36 test only 50 to 75 percent of the cells
are hit, and the pixels that lose a cell are hidden for that frame. A first version let
the lowest index win a cell; it showed the exactly nearest pixel in only 72 to 84 percent
of the cells, with errors up to 3.4 pixels. Letting the pixel nearest to the centre win
raised this to 85 to 93 percent, with at least 98.9 percent within 0.5 pixels and no
error above 0.91 pixels. The frame-rendering spec states these bounds with a margin.

Alternatives considered: brute-force nearest search (O(n²) per frame), a uniform grid
with a neighbourhood search (fast on CPU, irregular memory access and variable loop
length on GPU), and drawing each pixel as a square (leaves holes when pixels spread).

### 6. GPU backend with wgpu compute shaders

The GPU backend uses `wgpu` compute pipelines on storage buffers only, no textures:
positions (`vec2<f32>` per pixel), colours (packed RGBA8 `u32`), two cell buffers for
ping-pong jump flooding, and an RGBA8 output buffer. All passes of one frame go into one
command encoder. Uniforms for the jump-flooding step sizes are created once per run.
The frame is copied into one readback buffer and mapped after each submission. This
synchronous readback measured 65 frames per second at 1920×1080 on an Apple M3 Pro
(240 frames in 3.7 s), which meets the speed requirement; two alternating readback
buffers remain an option if the requirement grows. Eight storage buffers are bound, the
default limit of `max_storage_buffers_per_shader_stage`. The device requests the
adapter's own `max_storage_buffer_binding_size`, so 4K frames fit as well.

The CPU backend runs the same passes with `rayon` and shares the trajectory and noise
functions through one Rust implementation that the WGSL code mirrors line by line.

Alternatives considered: fragment shaders with textures as in obamify (needs
render-target formats per platform and texture size limits for the seed table), CUDA or
Metal directly (not portable), and a CPU-only renderer (measured estimate of 50 to
100 ms per full HD frame, too slow for the goal).

### 7. Frame pipeline and export

Rendering runs on one thread and sends finished frames through a bounded channel with a
capacity of 4 frames to a writer thread. The writer owns a frame sink:

- `ffmpeg` sink: spawns ffmpeg with raw RGBA input on standard input and lets it write
  a temporary file next to the output, which replaces the output only on success. H.264 uses
  `libx264 -crf <q> -preset medium -pix_fmt yuv420p -movflags +faststart` when
  `ffmpeg -encoders` lists `libx264`, otherwise `h264_videotoolbox` on macOS and
  `h264_mf` on Windows. On Linux without `libx264` the run stops with an error that
  points to `--encoder` and the PNG sequence output.
  WebM uses `libvpx-vp9 -crf <q> -b:v 0`. GIF uses
  `split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse` and `-loop 0`.
- PNG sink: writes numbered PNG files with the `image` crate.
- Null sink: drops frames.

Holds repeat the already rendered first or last frame instead of rendering it again.

Alternatives considered: `ffmpeg-next` bindings (licence and build complexity, links a
system library), the `gif` crate for GIFs (needs own quantisation; ffmpeg's palette
filters give better results).

### 8. Mapping file format

A fixed little-endian layout, documented in `docs/mapping-format.md`:

| Offset | Size | Content |
|---|---|---|
| 0 | 8 | ASCII `EVRYMAP\0` |
| 8 | 4 | format version, `1` |
| 12 | 4 | width |
| 16 | 4 | height |
| 20 | 3·W·H | source colours, RGB8 in row-major order |
| 20 + 3·W·H | 4·W·H | assignment: source index for each output position, `u32` |

A full HD mapping is about 14.5 MB. Alternatives: `serde` with `bincode` (layout tied to
a crate version) or PNG plus JSON (two files, large JSON).

### 9. Crate layout and error handling

One crate with a library (`src/lib.rs`) and a binary (`src/main.rs`). Modules: `image`
preparation, `color`, `assign`, `mapping`, `timeline`, `motion`, `render` (with `cpu`,
`gpu` and WGSL shaders), `export`, `cli`. The library returns typed errors with
`thiserror`; the binary uses `anyhow` for context. Usage errors detected after argument
parsing go through `clap`'s error type, so they exit with code 2.

### 10. Testing and CI

- Unit tests per module, including a brute-force comparison for jump flooding and exact
  start and end frames.
- GPU tests run when an adapter is available and are skipped otherwise; setting
  `EVERYONE_REQUIRE_GPU=1` turns a missing adapter into a test failure.
- CLI tests with `assert_cmd` on generated 64×36 images; ffmpeg tests run only when
  ffmpeg is installed.
- GitHub Actions on Linux, macOS and Windows: `cargo fmt --check`, `cargo clippy
  -D warnings`, `cargo test`, `cargo deny check`, and `openspec validate --all --strict`.

## Risks / Trade-offs

- [GIF palette generation buffers all frames in ffmpeg] → Document that full HD GIFs need
  several GB of memory and recommend a smaller `--size` for GIFs.
- [GPU and CPU floating-point results differ slightly in the middle of the motion] →
  The specs allow 0.5 percent differing pixels; start and end frames are exact by
  construction.
- [`wgpu` API changes between major versions] → Pin the major version and keep all GPU
  code in one module.
- [ffmpeg builds differ in available encoders] → Detect encoders at run time, allow an
  explicit `--encoder`, and fall back to PNG sequences.
- [Large inputs need a lot of memory: a 4K run holds about 8.3 million pixels in
  several buffers] → Limit the output size to 3840×2160 and stream frames instead of
  keeping them.
- [Sliced OT gives an approximate assignment] → Accepted; the speed gain is the reason
  for the tool to exist, and the iteration count lets users trade time for quality.
- [Flat areas of the reference show faint diagonal streaks: equal colours are ordered
  along the direction of the last iteration] → Documented as a limitation in the README;
  a later change can add a final local refinement restricted to equal-colour regions.
- [Synchronous GPU readback leaves the GPU idle while the CPU copies a frame] → Meets the
  speed requirement today; double buffering is a contained change in the GPU renderer.

## Migration Plan

Not applicable: first release, no existing users or data.
