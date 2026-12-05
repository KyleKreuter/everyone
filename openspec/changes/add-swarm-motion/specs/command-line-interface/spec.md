## MODIFIED Requirements

### Requirement: Render subcommand
`everyone render <MAPPING> -o <OUTPUT>` SHALL load a mapping file, render the transition and export it, and SHALL accept all animation, rendering and export options. It SHALL accept `--size <WxH>` for the output size, with the cell grid of the mapping as default, and SHALL reject a size that is narrower or lower than the cell grid with a usage error.

#### Scenario: Re-render with other options
- **WHEN** the user runs `everyone render out.evm -o slow.mp4 --duration 8`
- **THEN** the system writes an 8-second transition without computing the assignment again

#### Scenario: Draw a cell mapping larger
- **WHEN** the mapping has a 16×9 cell grid and the user runs `everyone render m.evm -o frames/ --size 128x72`
- **THEN** the frames are 128×72 pixels

#### Scenario: Size smaller than the cell grid
- **WHEN** the mapping has a 16×9 cell grid and the user gives `--size 8x8`
- **THEN** the system exits with a usage error that names the cell grid 16x9

### Requirement: Option names and defaults
The system SHALL offer these options with these defaults: `--size 1920x1080`, `--fit cover`, `--background #000000`, `--cells` (one cell per pixel), `--proximity 0.3`, `--iterations 64`, `--seed 0`, `--duration 4`, `--fps 60`, `--motion flow`, `--easing ease-in-out`, `--stagger 0.5`, `--stagger-pattern random`, `--swirl 32`, `--hold-start 0.5`, `--hold-end 0.5`, `--reverse`, `--boomerang`, `--backend auto`, `--format` (from extension), `--crf 18`, `--encoder` (automatic), `--ffmpeg` (from `PATH`), `--overwrite`.

#### Scenario: Help lists options and defaults
- **WHEN** the user runs `everyone morph --help`
- **THEN** the help text lists every option of the morph subcommand with its default value

#### Scenario: Reverse and boomerang together
- **WHEN** the user passes both `--reverse` and `--boomerang`
- **THEN** the system plays the boomerang starting from the rearranged image
