# Proposal

## Why

The transitions of `everyone` look different from the obamify video that inspired the
tool. Three differences stand out when frames of both are compared side by side:

- obamify moves 128×128 cells that are drawn as visible blocks of about 16 pixels.
  `everyone` moves every single pixel, so the motion reads as fine noise.
- obamify simulates the cells as a crowd: each cell is pulled to its target with a
  force that grows over time, pushes its neighbours away and aligns with their
  velocity. `everyone` moves every pixel on an independent precomputed path.
- The rearranged images of `everyone` are grainy, and cells travel far. The final
  pairing of sliced optimal transport comes from a single 1D projection, so
  neighbouring reference positions receive source pixels from unrelated places.

## What Changes

- New option `--cells <N>`: the assignment and the motion use a grid of N cells along
  the longer side; every cell is drawn as a block at the output size. Without the
  option, every pixel is a cell, as before.
- New option `--motion flow|swarm`. `flow` is the existing motion and stays the
  default. `swarm` simulates the cells with the force model of obamify.
- A local refinement after sliced optimal transport swaps the source pixels of
  neighbouring reference positions when the swap lowers the 5D distance. This applies
  to every assignment.
- `everyone render` accepts `--size` to draw a mapping at a larger output size; a
  mapping stores the cell grid.
- The still image is drawn at the output size, with every cell as a block.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `image-preparation`: cell grid.
- `pixel-assignment`: local refinement; still image at the output size.
- `transition-animation`: motion styles and the swarm motion; exact first and last
  frames with cells.
- `frame-rendering`: cells larger than one pixel; backends agree on given positions.
- `mapping-file`: the stored size is the cell grid.
- `command-line-interface`: `--cells`, `--motion`, and `--size` for `render`.

## Impact

- Code: `src/prepare.rs`, `src/assign.rs`, `src/motion.rs`, new `src/swarm.rs`,
  `src/render/*`, `src/pipeline.rs`, `src/cli.rs`, `src/main.rs`.
- The refinement changes the output of existing commands: the same inputs and options
  give a different, less noisy assignment than version 0.1.0.
- Full HD assignments take about 4 seconds longer, because the refinement runs on one
  thread.
- The mapping file format does not change.
