# everyone

[![CI](https://github.com/KyleKreuter/everyone/actions/workflows/ci.yml/badge.svg)](https://github.com/KyleKreuter/everyone/actions/workflows/ci.yml)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

`everyone` rearranges the pixels of any image until they form any other image, and
renders the transition as a video. Every pixel of the source image is used exactly once;
only their positions change.

It works at full HD resolution: on an Apple M3 Pro, a 1920×1080 transition with 300
frames, including the assignment and H.264 encoding, takes about 10 seconds.

## How it works

1. **Prepare.** Both images are loaded and fitted to the output size (default 1920×1080).
2. **Assign.** Each pixel becomes a point in five dimensions: its colour in the OKLab
   colour space and its position. *Sliced optimal transport* projects both point clouds
   onto random directions, sorts them, and pairs them by rank, over and over. The last
   pairing assigns every source pixel to one position of the reference image.
3. **Animate.** Every pixel travels from its source position to its assigned position
   on an eased path, with a staggered start and an optional swirl from a curl-noise field.
4. **Render.** Each frame shows, for every frame pixel, the colour of the nearest moving
   pixel (a Voronoi diagram computed with jump flooding), so the frame has no holes. This
   runs in wgpu compute shaders on Metal, Vulkan or DirectX 12, with a CPU fallback.
5. **Export.** Frames are piped into ffmpeg (MP4, MOV, MKV, WebM, GIF) or written as PNG files.

The specifications of every behaviour live in [`openspec/`](openspec/).

## Installation

Requirements:

- Rust 1.88 or later
- [ffmpeg](https://ffmpeg.org/) on `PATH` for video and GIF output (not needed for PNG sequences)
- Optional: a GPU with Metal, Vulkan or DirectX 12 for fast rendering

Install from the repository:

```bash
cargo install --git https://github.com/KyleKreuter/everyone
```

Or build from a clone:

```bash
git clone https://github.com/KyleKreuter/everyone
cd everyone
cargo build --release
```

The binary is `target/release/everyone`.

## Usage

Create a transition video from `source.jpg` to `reference.png`:

```bash
everyone morph source.jpg reference.png -o transition.mp4
```

Also save the final still image and the mapping:

```bash
everyone morph source.jpg reference.png -o transition.mp4 --still final.png --save-mapping transition.evm
```

Render the saved mapping again with other animation options, without computing the
assignment again:

```bash
everyone render transition.evm -o slow-loop.mp4 --duration 8 --boomerang --stagger-pattern radial
```

Compute only the still image:

```bash
everyone assign source.jpg reference.png --still final.png
```

Write a PNG sequence instead of a video (no ffmpeg needed):

```bash
everyone morph source.jpg reference.png -o frames/
```

Create a small looping GIF:

```bash
everyone morph source.jpg reference.png -o loop.gif --size 480x270 --fps 25 --boomerang
```

### Options

| Option | Default | Meaning |
|---|---|---|
| `--size WxH` | `1920x1080` | Output size, at most 3840×2160 pixels |
| `--fit` | `cover` | `cover` crops, `contain` pads with the background colour, `stretch` distorts |
| `--background` | `#000000` | Colour behind transparent pixels and around `contain` images |
| `--proximity` | `0.3` | Weight of positions against colours; higher values give shorter paths and a less exact image |
| `--iterations` | `64` | Sliced optimal transport iterations, 1 to 1024 |
| `--seed` | `0` | Seed of the assignment, the random stagger and the swirl |
| `--duration` | `4` | Seconds of motion |
| `--fps` | `60` | Frames per second, 1 to 240 |
| `--easing` | `ease-in-out` | `linear`, `ease-in-out` or `ease-out` |
| `--stagger` | `0.5` | Spread of start times, 0 to 0.9 |
| `--stagger-pattern` | `random` | `random`, `radial` (centre first) or `sweep` (left first) |
| `--swirl` | `32` | Largest sideways offset of a path in pixels; 0 gives straight paths |
| `--hold-start`, `--hold-end` | `0.5` | Seconds to show the first and the last frame |
| `--reverse` | off | Play from the rearranged image back to the source |
| `--boomerang` | off | Append the motion backwards so that the output loops |
| `--backend` | `auto` | `auto`, `gpu` or `cpu` |
| `-o`, `--output` | | `.mp4`, `.mov`, `.mkv`, `.webm`, `.gif`, or a directory ending in `/` |
| `--format` | from extension | Overrides the extension; `null` renders without writing |
| `--crf` | `18` | Quality of software encoders, 0 to 51, lower is better |
| `--encoder` | automatic | ffmpeg encoder, for example `hevc_videotoolbox` |
| `--ffmpeg` | `ffmpeg` on `PATH` | Path of the ffmpeg binary |
| `--overwrite` | off | Replace existing outputs |
| `-q`, `--quiet` | off | Print nothing except errors |
| `-v`, `--verbose` | off | Print the GPU adapter, timings and the ffmpeg command line |

Run `everyone <subcommand> --help` for the complete list.

Exit codes: `0` on success, `2` on invalid usage, `1` on any other error.

### Tips

- If both images are faces, crop them so that the eyes are in similar places.
- Lower `--proximity` (for example `0.1`) for a more exact final image; raise it (for
  example `1`) for calmer, shorter paths.
- Full HD GIFs need several GB of memory in ffmpeg's palette step; use a smaller `--size` for GIFs.

## Limitations

- The assignment is approximate. Large areas of one colour in the reference image can
  show faint diagonal streaks, because the last pairing orders equal colours along one
  direction.
- While pixels cluster in the middle of the motion, several of them can fall into one
  frame pixel; only the one nearest to its centre is visible in that frame.
- GPU and CPU frames are identical at the start and the end, and differ in at most
  0.5 percent of the pixels in between.

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) for the spec-driven
workflow with OpenSpec, the development setup and the checks that CI runs. Please follow
the [code of conduct](CODE_OF_CONDUCT.md), and report security problems as described in
[SECURITY.md](SECURITY.md).

## Acknowledgements

The idea comes from [obamify](https://github.com/Spu7Nix/obamify) by Spu7Nix (MIT
licence), which turns images into Barack Obama with an optimal or swap-based assignment
and a physics simulation. `everyone` is an independent implementation with a different
assignment algorithm and renderer, built for arbitrary image pairs at full HD.

OKLab is by [Björn Ottosson](https://bottosson.github.io/posts/oklab/).

## Licence

Copyright (C) 2026 Kyle Kreuter and contributors.

`everyone` is free software: you can redistribute it and/or modify it under the terms of
the GNU General Public License as published by the Free Software Foundation, either
version 3 of the License, or (at your option) any later version. See [LICENSE](LICENSE).
