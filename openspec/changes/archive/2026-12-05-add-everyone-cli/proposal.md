# Proposal

## Why

The "obamify" idea rearranges the pixels of one image until they form another image, and
animates the pixels flying to their new places. The original tool works on 128×128 cells,
renders inside a desktop GUI and only supports one target image well. We want the same
effect as a scriptable command-line tool that works on any pair of images at full HD
resolution (about 2 million pixels), so that it can produce a smooth transition video
from any source image to any reference image.

The original algorithms do not scale to that size: the swap heuristic needs about
53 billion evaluations at 1920×1080 (about 8 minutes on one core, extrapolated from a
measured 128×128 run), and the optimal Hungarian assignment is O(n³). A prototype of
sliced optimal transport (SOT) produced a valid full HD assignment in 2 seconds on an
Apple M3 Pro, which makes the tool practical.

## What Changes

- New Rust binary and library crate `everyone`, licensed GPL-3.0-or-later.
- Load a source image and a reference image, and bring both to one output size with a
  selectable fit mode.
- Compute a one-to-one assignment of source pixels to reference pixel positions with
  sliced optimal transport over colour and position, with a tunable proximity weight
  and a deterministic seed.
- Write the rearranged still image, and save and load the assignment as a mapping file.
- Animate every pixel from its source position to its assigned position with eased,
  staggered trajectories and an optional swirl, at a chosen frame rate and duration.
- Render each frame as a Voronoi image of the moving pixels, so the frame has no holes,
  on the GPU (wgpu) with an equivalent CPU renderer as fallback.
- Export the animation as a video (MP4, MOV, MKV, WebM), an animated GIF through an
  external ffmpeg, or as a numbered PNG sequence without ffmpeg.
- Command-line interface with the subcommands `morph`, `assign` and `render`.
- Open source project scaffolding: licence, README, contribution guide, code of conduct,
  security policy, changelog, issue and pull request templates, and CI for
  formatting, lints, tests, licence checks and spec validation.

## Capabilities

### New Capabilities

- `image-preparation`: loading the source and reference images and fitting both to the
  output size.
- `pixel-assignment`: computing the one-to-one assignment of source pixels to reference
  positions and the rearranged still image.
- `mapping-file`: the on-disk format to save and load an assignment.
- `transition-animation`: the motion of every pixel over time, including easing,
  stagger, swirl, holds and boomerang playback.
- `frame-rendering`: turning pixel positions at one point in time into a full frame,
  on GPU or CPU.
- `video-export`: writing frames to a video, a GIF or a PNG sequence.
- `command-line-interface`: subcommands, options, defaults, progress output, exit
  codes and error messages.

### Modified Capabilities

None. This is the first change in the project.

## Impact

- New crate with dependencies on `image`, `rayon`, `wgpu`, `clap` and a small set of
  supporting crates; all use licences compatible with GPL-3.0.
- Video and GIF export require an `ffmpeg` binary on `PATH` or given by option at run time.
- GPU rendering requires a Metal, Vulkan or DirectX 12 adapter; without one the CPU
  renderer is used.
- Out of scope for this change: optimal (Hungarian) assignment, the interactive drawing
  mode and the GUI of the original, a physics simulation with collisions, audio, and
  inputs larger than 4K (3840×2160).
