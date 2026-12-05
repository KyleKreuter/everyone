# frame-rendering Specification

## Purpose
Turns the positions of all pixels at one point in time into a complete frame of the
output size, on the GPU when available and on the CPU otherwise.

## Requirements

### Requirement: Frames have no holes
Each frame SHALL have the output size, and every frame pixel SHALL show the colour of a moving pixel. A frame SHALL contain no empty or background-coloured areas caused by pixels moving away.

#### Scenario: Pixels moving apart
- **WHEN** all pixels of a frame are clustered in the left half of the output
- **THEN** the pixels of the right half show the colours of the nearest moving pixels instead of a background colour

### Requirement: One visible pixel per frame pixel
When several moving pixels fall into the same frame pixel, the system SHALL show the one nearest to the centre of that frame pixel, and the lowest pixel index on equal distance. The other pixels in that frame pixel are hidden in that frame.

#### Scenario: Two pixels in one frame pixel
- **WHEN** two moving pixels fall into the same frame pixel and only one of them is within 0.1 pixels of its centre
- **THEN** that frame pixel shows the colour of the pixel near the centre

### Requirement: Nearest-pixel accuracy
Every frame pixel SHALL show a moving pixel that is at most 1.5 pixels farther from the frame pixel's centre than the nearest moving pixel. At least 98 percent of the frame pixels SHALL show a moving pixel at most 0.5 pixels farther away than the nearest one.

#### Scenario: Compare with a brute-force search
- **WHEN** 64×36 frames of a random assignment are rendered at times 0.25, 0.5 and 0.75
- **THEN** every frame pixel is within 1.5 pixels of the brute-force nearest distance
- **AND** at least 98 percent are within 0.5 pixels of it

### Requirement: Rendering backends
The system SHALL offer the backends `gpu`, `cpu` and `auto`. The default SHALL be `auto`, which uses the GPU when a compatible adapter is available and the CPU otherwise.

#### Scenario: Automatic fallback
- **WHEN** the backend is `auto` and no compatible GPU adapter is available
- **THEN** the system renders on the CPU
- **AND** prints a notice that it uses the CPU renderer, unless output is quiet

#### Scenario: GPU required but missing
- **WHEN** the backend is `gpu` and no compatible GPU adapter is available
- **THEN** the system exits with an error that says no compatible GPU adapter was found

### Requirement: Backends agree
The GPU and CPU backends SHALL produce identical frames at time 0 and time 1, and frames in between that differ in at most 0.5 percent of their pixels.

#### Scenario: Compare backends
- **WHEN** the same mapping and animation options are rendered at times 0, 0.5 and 1 with both backends
- **THEN** the frames at times 0 and 1 are identical
- **AND** the frames at time 0.5 differ in at most 0.5 percent of their pixels

### Requirement: GPU rendering speed
The GPU backend SHALL render 1920×1080 frames at an average of at least 60 frames per second on an Apple M3 Pro, measured without video encoding.

#### Scenario: Full HD throughput
- **WHEN** the user renders 240 frames of a 1920×1080 mapping on an Apple M3 Pro to a discarding frame sink
- **THEN** rendering takes less than 4 seconds
