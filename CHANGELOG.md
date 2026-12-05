# Changelog

All notable changes to this project are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the
project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `everyone morph`, `everyone assign` and `everyone render` subcommands.
- Pixel assignment with sliced optimal transport in OKLab colour space.
- Mapping file format, documented in `docs/mapping-format.md`.
- Transition animation with easing, stagger patterns, swirl, holds, reverse and boomerang playback.
- Voronoi frame rendering on the GPU (wgpu) and on the CPU.
- Export to MP4, MOV, MKV, WebM and GIF through ffmpeg, and to PNG sequences.
- `--cells` to move a coarse grid of cells that are drawn as blocks.
- `--motion swarm`, a crowd simulation after the obamify force model.
- `--size` for `everyone render`, to draw a cell mapping at a larger size.

### Changed

- The assignment swaps neighbouring pairs after sliced optimal transport. The same
  inputs and options give a sharper image with shorter paths than before, and full HD
  assignments take about 4 seconds longer.
