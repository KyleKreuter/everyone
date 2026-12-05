# Contributing to everyone

Thank you for helping. This guide explains how changes are proposed, built and reviewed.

By taking part you agree to follow the [code of conduct](CODE_OF_CONDUCT.md).

## Ways to contribute

- Report a bug or request a feature with the [issue templates](https://github.com/KyleKreuter/everyone/issues/new/choose).
- Improve documentation.
- Implement a change that is described in an OpenSpec change proposal.

For security problems, follow the [security policy](SECURITY.md) instead of opening an issue.

## Spec-driven workflow with OpenSpec

This project uses [OpenSpec](https://github.com/Fission-AI/OpenSpec). The specs in
`openspec/specs/` describe what the tool does today. Every change to behaviour starts
as a change proposal in `openspec/changes/<change-name>/`.

1. Install the OpenSpec CLI: `npm install -g @fission-ai/openspec`.
2. Create a change: `openspec new change <change-name>`.
3. Write `proposal.md`, the spec deltas under `specs/`, `design.md` if the change needs
   technical decisions, and `tasks.md`.
4. Validate the change: `openspec validate <change-name> --strict`.
5. Open a pull request with the proposal first if the change is large, so that the
   direction can be agreed before you write code.
6. Implement the tasks and tick them off in `tasks.md`.
7. After the merge, a maintainer archives the change with `openspec archive <change-name>`,
   which moves the deltas into `openspec/specs/`.

Bug fixes that restore specified behaviour and pure refactorings do not need a proposal.

## Development setup

Requirements:

- Rust 1.88 or later (`rustup` recommended).
- Optional: `ffmpeg` and `ffprobe` on `PATH` for video export and its tests.
- Optional: a GPU with Metal, Vulkan or DirectX 12 for the GPU tests.

Build and test:

```bash
cargo build
cargo test
```

GPU tests are skipped when no adapter is available. To make a missing adapter fail the
tests, set `EVERYONE_REQUIRE_GPU=1`.

## Before you open a pull request

Run the same checks as CI:

```bash
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
openspec validate --all --strict
```

`cargo deny check` runs in CI; install it with `cargo install cargo-deny` to run it locally.

## Coding conventions

- Code, comments, commit messages and documentation are in English.
- Every source file starts with `// SPDX-License-Identifier: GPL-3.0-or-later`.
- Public items have documentation comments.
- New behaviour comes with tests; tests use generated images, never third-party images.
- Keep GPU and CPU rendering in step: a change to one renderer needs the same change in the other.

## Commit messages

Use the [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) format,
for example `feat(render): add radial stagger pattern` or `fix(export): remove partial file on failure`.

## Licence

everyone is licensed under the [GNU General Public License v3.0 or later](LICENSE).
By submitting a contribution you agree that it is licensed under the same terms.
