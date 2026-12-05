# Tasks

## 1. Cell grid

- [x] 1.1 Add `Size::cell_grid` and `upscale_cells`, and verify `cell_grids_keep_the_aspect_ratio` and `upscaled_cells_are_blocks_for_whole_factors`
- [x] 1.2 Build particles at cell centres scaled to the output size, and verify `cells_are_drawn_as_blocks_at_the_start_and_end`

## 2. Assignment refinement

- [x] 2.1 Add the local swap refinement after sliced optimal transport, and verify `refinement_lowers_the_cost_and_keeps_a_permutation` and the existing assignment tests

## 3. Swarm motion

- [x] 3.1 Implement the swarm simulation with substeps, settle blend and memory limit, and verify the tests in `swarm::tests`
- [x] 3.2 Add `Renderer::render_positions` with the `place_given` entry point, and verify `given_positions_render_like_the_flow_motion`, `backends_agree` and `backends_agree_on_swarm_frames_with_cells` (with `EVERYONE_REQUIRE_GPU=1` on a machine with a GPU)
- [x] 3.3 Let the frame pipeline take a render function per motion frame, and verify the tests in `pipeline::tests`

## 4. Command line

- [x] 4.1 Add `--cells`, `--motion` and `render --size`, and verify `cells_and_swarm_motion` and `version_and_help`
- [x] 4.2 Document the options and a swarm example in `README.md` and `CHANGELOG.md`, and verify the example command runs

## 5. Checks

- [x] 5.1 Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo deny check` and `openspec validate --all --strict`, and verify all pass
- [x] 5.2 Render the portrait pair with `--cells 128 --motion swarm` and verify by eye that cells move as a crowd and the last frame equals the still image
