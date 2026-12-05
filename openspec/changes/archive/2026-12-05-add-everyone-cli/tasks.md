# Tasks

## 1. Project scaffolding

- [x] 1.1 Create the Cargo crate `everyone` (library and binary, edition 2024, `license = "GPL-3.0-or-later"`, `rust-version` set) and verify `cargo build` succeeds
- [x] 1.2 Add `LICENSE` with the full GPL-3.0 text, SPDX headers in every source file, `.gitignore`, `.editorconfig`, `rustfmt.toml`, and verify `cargo fmt --check` passes
- [x] 1.3 Add `README.md`, `CONTRIBUTING.md` (including the OpenSpec workflow), `CODE_OF_CONDUCT.md`, `SECURITY.md` and `CHANGELOG.md`, and verify every relative link in them resolves to a file in the repository
- [x] 1.4 Add issue templates, a pull request template and `dependabot.yml` under `.github/`, and verify the YAML files parse
- [x] 1.5 Add `deny.toml` allowing only GPL-3.0-compatible licences and verify `cargo deny check` passes
- [x] 1.6 Add the GitHub Actions workflow (fmt, clippy with `-D warnings`, tests on Linux, macOS and Windows, cargo-deny, `openspec validate --all --strict`, MSRV build) and verify it with `actionlint` when available, otherwise by a YAML parse

## 2. Image preparation

- [x] 2.1 Implement loading with format detection, EXIF orientation and first-frame GIF handling, and verify with unit tests on generated PNG, JPEG and GIF files and a missing-file test that checks the path in the error
- [x] 2.2 Implement alpha flattening over a background colour and verify the transparent-PNG scenario in a unit test
- [x] 2.3 Implement the `cover`, `contain` and `stretch` fit modes and output-size validation, and verify the three fit-mode scenarios and the size limits in unit tests

## 3. Pixel assignment

- [x] 3.1 Implement sRGB to OKLab conversion and verify against reference values for black, white and the sRGB primaries
- [x] 3.2 Implement the SplitMix64 generator and random unit directions, and verify a fixed seed yields a fixed sequence
- [x] 3.3 Implement sliced optimal transport with a total-order parallel sort and progress callback, and verify tests for permutation, identical images, gradient flip, proximity effect, seed determinism and thread-count independence
- [x] 3.4 Implement the rearranged still image and PNG output, and verify the colour-multiset test

## 4. Mapping file

- [x] 4.1 Implement save and load of the documented binary format with all validation errors, and verify round-trip, wrong-magic, truncated, duplicate-index and newer-version tests
- [x] 4.2 Document the format in `docs/mapping-format.md` and verify the offsets match the implementation with a test that reads a saved file by hand

## 5. Timeline and motion

- [x] 5.1 Implement the timeline (motion frames, holds, reverse, boomerang) and verify the frame-count scenarios and the first/last-frame order in unit tests
- [x] 5.2 Implement easing functions, delay patterns (`random`, `radial`, `sweep`), curl noise and the position function, and verify exact endpoints, linear midpoint, delay waiting, sweep order and swirl displacement in unit tests

## 6. CPU renderer

- [x] 6.1 Implement the CPU renderer (positions, splat, jump flooding with extra passes, shade) with `rayon`, and verify exact frames at times 0 and 1 and the 99.5 percent brute-force accuracy test

## 7. GPU renderer

- [x] 7.1 Implement adapter selection and the WGSL compute shaders for positions, clear, splat, jump flooding and shade, and verify the shaders compile with `naga` in a unit test that runs without a GPU
- [x] 7.2 Implement the GPU renderer with readback and verify the backend-agreement test (skipped without an adapter, enforced with `EVERYONE_REQUIRE_GPU=1`)
- [x] 7.3 Implement backend selection (`auto`, `gpu`, `cpu`) with CPU fallback notice, and verify the fallback logic with a unit test that simulates a missing adapter

## 8. Export

- [x] 8.1 Implement output format detection, overwrite protection and the null and PNG-sequence sinks, and verify the unknown-extension, directory, null and existing-output scenarios in unit tests
- [x] 8.2 Implement ffmpeg discovery, encoder detection and the ffmpeg sink for MP4, MOV, MKV, WebM and GIF with error reporting and cleanup, and verify with tests that run only when ffmpeg is installed (stream check with `ffprobe`, unknown-encoder failure leaves no file)
- [x] 8.3 Implement the threaded frame pipeline with a bounded channel and hold-frame reuse, and verify the output frame count for default and boomerang timelines with the null sink

## 9. Command-line interface

- [x] 9.1 Implement the `morph`, `assign` and `render` subcommands with all options, defaults and range checks, and verify `--help` output and exit codes with `assert_cmd` tests
- [x] 9.2 Implement progress output with `--quiet` and `--verbose`, and verify the quiet run writes nothing to standard error
- [x] 9.3 Document installation, usage, all options and examples in `README.md`, and verify every documented example command runs on generated images

## 10. Integration checks

- [x] 10.1 Run `morph` end to end on two generated 1920×1080 images to MP4 and verify the assignment takes less than 10 seconds and GPU rendering of 240 frames to the null sink takes less than 4 seconds on an Apple M3 Pro
- [x] 10.2 Run `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo deny check` and `openspec validate --all --strict`, and verify all pass

## Workflow follow-up

- Archive the change with `openspec archive add-everyone-cli` after review, and verify the specs appear under `openspec/specs/`.
