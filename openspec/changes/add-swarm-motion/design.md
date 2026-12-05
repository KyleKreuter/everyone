# Design

## Context

`proposal.md` explains why. Measurements in this document come from a portrait pair
(810×1080 output) on an Apple M3 Pro, and from the obamify source code
(`src/app/morph_sim.rs`, `src/app/calculate/util.rs`) and its example GIF.

## Goals / Non-Goals

**Goals:**

- Frames that look like the obamify video: visible cells that move as a crowd.
- Keep the existing flow motion and its options unchanged as the default.
- Keep determinism and the CPU path for every step.

**Non-Goals:**

- Simulating the swarm on the GPU.
- Bit-identical simulation results between CPU architectures.
- Interactive drawing of targets as in obamify.

## Decisions

### 1. Cells as particles

`--cells N` prepares both images at a grid of N cells along the longer side
(`Size::cell_grid`) and computes the assignment on that grid. Particles start and end
at cell centres scaled to output pixels. The renderer is unchanged: it already draws the
Voronoi diagram of the particles, which is a block per cell when no cell moves. The still
image uses the same nearest-centre rule (`upscale_cells`).

Alternatives considered: rendering the grid size and scaling the video up with nearest
neighbour (cells could not deform while moving, and moving cells would snap to the
grid); a separate cell texture per particle (needs a new render path).

### 2. Swarm simulation on the CPU

The simulation follows obamify step by step, in cell units:

- pull towards the target `d · |d| · (0.13 · seconds)³ / cells`,
- push from neighbours closer than 0.95 cells, net strength 0.2 (obamify pushes with 1
  and pulls cells of the same stroke back with 0.8; all cells of an image share one
  stroke),
- alignment with the weighted neighbour velocity, factor 0.8,
- push from the frame border, damping 0.97, speed limit 6/16 cells per step.

obamify runs 128 cells per side at 60 steps per second. Grids with more cells run
`ceil(cells / 128)` substeps per step, with the pull divided by the square of the
substeps and the damping taken to the matching root, so that the motion has the same
timing relative to the image. Neighbours are found with a counting sort into one bin
per cell, and every step reads only the previous state, so the result does not depend
on the number of threads.

Measured on the portrait pair with 96×128 cells: 99.5 percent of the cells are within
one cell of their target after 9 simulated seconds. The motion therefore covers 9
obamify seconds (`SIM_SECONDS`); over the last 15 percent (`SETTLE`) the positions are
blended onto the exact targets with a smoothstep weight, so that the last frame is
exact. Simulating 12,288 cells over 360 frames takes 0.25 seconds.

The simulation stores the positions of all motion frames, so that reverse and boomerang
playback work without simulating backwards. The memory is limited to 2 GiB; larger runs
fail with a message that names `--cells` and `--duration`.

Alternatives considered: a GPU simulation (needs a GPU neighbour grid and a second
implementation for the CPU path; the CPU is fast enough for grids up to a few hundred
cells); simulating on demand per frame (does not support reverse playback); stronger
neighbour push to avoid sparse areas (tested with 5 and 15 times the push; the sparse
areas stayed, because the push reaches only one cell).

### 3. Positions given by the host

`Renderer::render_positions` draws a frame from positions computed by the host. The GPU
renderer uploads them and runs a separate entry point `place_given`. A branch inside
`place` changed the code that Metal generates for the flow motion: 5.6 percent of the
pixels of a flow frame then differed between the backends, against less than 0.5
percent with separate entry points.

Alternatives considered: a flag in the uniform buffer (see above); a separate shader
module (duplicates the shared passes).

### 4. Local refinement of the assignment

After sliced optimal transport, the refinement visits every reference position in row
order and tries to swap its source pixel with that of each position up to 2 pixels to
the right or below. A swap is kept when it lowers the summed squared 5D distance of the
two pairs. Sweeps repeat until no swap is kept, at most 16 times. The sweeps run on one
thread, so the result is deterministic.

Measured on the portrait pair with 96×128 cells and proximity 0.3, the bricks and the
face become sharp and the mean travel drops from 44.7 to 40.6 cells; with proximity 1 it
drops from 39.5 to 29.3 cells. At full HD it takes about 4 seconds and removes the grain
visibly, with short streaks in some areas.

Alternatives considered: the global swap heuristic of obamify (minutes at full HD);
more SOT iterations (does not change the single-projection pairing); a parallel
refinement with a checkerboard schedule (faster, deferred until the time matters).

## Risks / Trade-offs

- [The swarm leaves sparse areas when cells travel far] → Recommend a higher
  `--proximity` for swarm runs in the README; the refinement already shortens the paths.
- [Full HD assignments are slower] → Still within the 10-second requirement; a parallel
  refinement is possible later.
- [The refinement changes results of existing commands] → Noted in the changelog; the
  version is below 1.0.
