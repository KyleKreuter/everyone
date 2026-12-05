# transition-animation Specification

## Purpose
Defines where every pixel is at every frame of the transition, from its place in the
source image to its assigned place in the reference arrangement, and the timeline of
frames that results.

## Requirements

### Requirement: Motion frames
The motion SHALL last for the given duration at the given frame rate. The number of motion frames SHALL be `max(2, round(duration × fps))`. Motion frame `i` of `N` SHALL show the normalised time `i / (N − 1)`. The default duration SHALL be 4 seconds and the default frame rate 60.

#### Scenario: Default timeline
- **WHEN** the user renders with default duration and frame rate
- **THEN** the motion has 240 frames, the first at time 0 and the last at time 1

#### Scenario: Duration out of range
- **WHEN** the user gives a duration of 0 seconds or more than 600 seconds
- **THEN** the system exits with a usage error that names the duration option

#### Scenario: Frame rate out of range
- **WHEN** the user gives a frame rate of 0 or more than 240
- **THEN** the system exits with a usage error that names the fps option

### Requirement: Exact start and end
At time 0 every pixel SHALL be at the centre of its source position. At time 1 every pixel SHALL be at the centre of its assigned position. This SHALL hold for every easing, stagger and swirl setting.

#### Scenario: First frame equals the source
- **WHEN** the system renders time 0 with any animation options
- **THEN** the frame is identical to the prepared source image

#### Scenario: Last frame equals the still image
- **WHEN** the system renders time 1 with any animation options
- **THEN** the frame is identical to the rearranged still image

### Requirement: Easing
Each pixel SHALL move along its path with an easing curve that maps progress 0 to 0 and 1 to 1 and never decreases. The system SHALL offer `linear`, `ease-in-out` and `ease-out`. The default SHALL be `ease-in-out`.

#### Scenario: Linear easing
- **WHEN** the easing is `linear`, stagger is 0 and swirl is 0
- **THEN** at time 0.5 every pixel is at the midpoint between its source and assigned position

### Requirement: Stagger
The system SHALL accept a stagger from 0 to 0.9 that delays the start of each pixel. A pixel with delay value `d` in [0, 1] SHALL move between time `d × stagger` and time `d × stagger + (1 − stagger)`. The default stagger SHALL be 0.5.

#### Scenario: No stagger
- **WHEN** the stagger is 0
- **THEN** all pixels start moving at time 0 and arrive at time 1

#### Scenario: Pixel waits for its delay
- **WHEN** the stagger is 0.5 and a pixel has the delay value 1
- **THEN** that pixel is still at its source position at time 0.49

### Requirement: Stagger patterns
The system SHALL derive each delay value from one of these patterns: `random` (a deterministic pseudo-random value from the seed and the pixel index), `radial` (the distance of the source position from the image centre, smallest first) and `sweep` (the horizontal source position, left first). The default SHALL be `random`.

#### Scenario: Sweep starts on the left
- **WHEN** the pattern is `sweep` and the stagger is 0.5
- **THEN** at time 0.1 every pixel from the leftmost source column whose assigned position differs from its source position has left its source position
- **AND** every pixel from the rightmost source column is still at its source position

#### Scenario: Random pattern is reproducible
- **WHEN** the user renders twice with the pattern `random` and the same seed
- **THEN** both renders produce identical frames

### Requirement: Swirl
The system SHALL accept a swirl amplitude in output pixels, 0 or greater, that bends each path sideways along a smooth noise field. The sideways offset SHALL be 0 at the start and end of each path and largest in the middle. The default SHALL be 32.

#### Scenario: No swirl gives straight paths
- **WHEN** the swirl is 0
- **THEN** every pixel moves on the straight line between its source and assigned position

#### Scenario: Swirl bends paths
- **WHEN** the swirl is 32 and the stagger is 0
- **THEN** at time 0.5 at least half of the moving pixels are more than 1 pixel away from the straight line

### Requirement: Holds
The system SHALL show the first motion frame for a hold time before the motion and the last motion frame for a hold time after the motion. Each hold SHALL add `round(hold × fps)` frames. The default for both holds SHALL be 0.5 seconds.

#### Scenario: Default holds
- **WHEN** the user renders with default timeline options
- **THEN** the output has 30 + 240 + 30 = 300 frames

### Requirement: Reverse playback
When reverse playback is selected, the system SHALL play the timeline from the rearranged image to the source image.

#### Scenario: Reverse starts at the still image
- **WHEN** the user renders with reverse playback
- **THEN** the first output frame is identical to the rearranged still image
- **AND** the last output frame is identical to the prepared source image

### Requirement: Boomerang playback
When boomerang playback is selected, the system SHALL append the motion played backwards after the end hold, without repeating the frame shared by both parts, so that the output ends at the starting image and can loop.

#### Scenario: Boomerang frame count
- **WHEN** the user renders with default timeline options and boomerang playback
- **THEN** the output has 30 + 240 + 30 + 239 = 539 frames
- **AND** the first and last output frames are identical
