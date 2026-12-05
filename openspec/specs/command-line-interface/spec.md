# command-line-interface Specification

## Purpose
Defines how users run the tool: the subcommands, their arguments and options, progress
output, exit codes and error messages.

## Requirements

### Requirement: Morph subcommand
`everyone morph <SOURCE> <REFERENCE> -o <OUTPUT>` SHALL prepare both images, compute the assignment, render the transition and export it. It SHALL accept all image preparation, assignment, animation, rendering and export options, plus optional paths to also write the still image and the mapping file.

#### Scenario: Full pipeline
- **WHEN** the user runs `everyone morph a.png b.png -o out.mp4 --still out.png --save-mapping out.evm`
- **THEN** the system writes `out.mp4`, `out.png` and `out.evm` and exits with code 0

### Requirement: Assign subcommand
`everyone assign <SOURCE> <REFERENCE>` SHALL prepare both images and compute the assignment, and SHALL write the still image with `--still <PATH>` and the mapping with `--save-mapping <PATH>`. At least one of the two outputs SHALL be required.

#### Scenario: Still image only
- **WHEN** the user runs `everyone assign a.png b.png --still out.png`
- **THEN** the system writes `out.png` and renders no animation

#### Scenario: No output requested
- **WHEN** the user runs `everyone assign a.png b.png` without an output option
- **THEN** the system exits with a usage error that names `--still` and `--save-mapping`

### Requirement: Render subcommand
`everyone render <MAPPING> -o <OUTPUT>` SHALL load a mapping file, render the transition and export it, and SHALL accept all animation, rendering and export options.

#### Scenario: Re-render with other options
- **WHEN** the user runs `everyone render out.evm -o slow.mp4 --duration 8`
- **THEN** the system writes an 8-second transition without computing the assignment again

### Requirement: Option names and defaults
The system SHALL offer these options with these defaults: `--size 1920x1080`, `--fit cover`, `--background #000000`, `--proximity 0.3`, `--iterations 64`, `--seed 0`, `--duration 4`, `--fps 60`, `--easing ease-in-out`, `--stagger 0.5`, `--stagger-pattern random`, `--swirl 32`, `--hold-start 0.5`, `--hold-end 0.5`, `--reverse`, `--boomerang`, `--backend auto`, `--format` (from extension), `--crf 18`, `--encoder` (automatic), `--ffmpeg` (from `PATH`), `--overwrite`.

#### Scenario: Help lists options and defaults
- **WHEN** the user runs `everyone morph --help`
- **THEN** the help text lists every option of the morph subcommand with its default value

#### Scenario: Reverse and boomerang together
- **WHEN** the user passes both `--reverse` and `--boomerang`
- **THEN** the system plays the boomerang starting from the rearranged image

### Requirement: Progress output
The system SHALL report progress for loading, assignment, rendering and encoding on standard error. `--quiet` SHALL suppress progress and notices but not errors. `--verbose` SHALL add diagnostic details such as the selected GPU adapter and the ffmpeg command line.

#### Scenario: Quiet run
- **WHEN** the user runs a successful command with `--quiet`
- **THEN** the system writes nothing to standard error

#### Scenario: Verbose run
- **WHEN** the user runs `everyone morph` with `--verbose` and the GPU backend
- **THEN** the output names the GPU adapter that renders the frames

### Requirement: Exit codes
The system SHALL exit with code 0 on success, code 2 on invalid usage such as unknown options or out-of-range values, and code 1 on any other failure.

#### Scenario: Unknown option
- **WHEN** the user passes `--does-not-exist`
- **THEN** the system exits with code 2

#### Scenario: Runtime failure
- **WHEN** the source image cannot be read
- **THEN** the system exits with code 1

### Requirement: Version information
`everyone --version` SHALL print the program name and its version.

#### Scenario: Version flag
- **WHEN** the user runs `everyone --version`
- **THEN** the output is `everyone` followed by the crate version
