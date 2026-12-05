# pixel-assignment Specification

## Purpose
Decides which source pixel moves to which position of the reference image, so that the
rearranged source pixels look as much as possible like the reference image.

## Requirements

### Requirement: One-to-one assignment
The system SHALL assign every position of the prepared reference image exactly one pixel of the prepared source image, and SHALL use every source pixel exactly once.

#### Scenario: Assignment is a permutation
- **WHEN** the system assigns a 64×36 source to a 64×36 reference
- **THEN** the assignment contains 2304 entries
- **AND** every source pixel index from 0 to 2303 appears exactly once

### Requirement: Colour similarity
The system SHALL choose the assignment so that each assigned source pixel has a colour close to the reference pixel at its position, measured in a perceptual colour space.

#### Scenario: Colours only, no proximity
- **WHEN** the source is a horizontal colour gradient, the reference is the same gradient flipped horizontally, and the proximity weight is 0
- **THEN** the mean colour difference between the rearranged image and the reference is less than half of the mean colour difference between the unchanged source and the reference

#### Scenario: Default proximity still improves the match
- **WHEN** the same images are assigned with the default proximity weight
- **THEN** the mean colour difference between the rearranged image and the reference is lower than between the unchanged source and the reference

#### Scenario: Identical images stay in place
- **WHEN** the source and the reference are the same image and the proximity weight is greater than 0
- **THEN** the rearranged image is identical to the reference image

### Requirement: Proximity weight
The system SHALL accept a proximity weight of 0 or greater that trades colour accuracy for shorter travel distance. The default SHALL be 0.3. A weight of 0 SHALL ignore pixel positions.

#### Scenario: Higher weight reduces travel distance
- **WHEN** the same image pair is assigned once with proximity weight 0 and once with proximity weight 2
- **THEN** the mean travel distance with weight 2 is lower than with weight 0

#### Scenario: Negative weight
- **WHEN** the user gives a proximity weight of -1
- **THEN** the system exits with a usage error that names the proximity option

### Requirement: Iteration count
The system SHALL accept an iteration count from 1 to 1024 that controls how long the assignment is refined. The default SHALL be 64.

#### Scenario: Iteration count out of range
- **WHEN** the user gives 0 iterations
- **THEN** the system exits with a usage error that names the allowed range 1 to 1024

### Requirement: Deterministic result
The system SHALL produce the same assignment for the same prepared images, options and seed, independent of the number of CPU threads. The default seed SHALL be 0.

#### Scenario: Repeated run
- **WHEN** the user runs the assignment twice with the same inputs and seed
- **THEN** both assignments are identical

#### Scenario: Different thread counts
- **WHEN** the assignment runs once with 1 thread and once with 8 threads
- **THEN** both assignments are identical

#### Scenario: Different seed
- **WHEN** the user runs the assignment with seed 1 and with seed 2 on the same inputs
- **THEN** the two assignments differ

### Requirement: Rearranged still image
The system SHALL produce a still image of the output size in which each position shows the colour of the source pixel assigned to it, and SHALL write it as PNG when the user asks for it.

#### Scenario: Still image uses only source colours
- **WHEN** the user writes the still image
- **THEN** the multiset of pixel colours in the still image equals the multiset of pixel colours in the prepared source image

### Requirement: Assignment speed
The system SHALL compute the assignment for 1920×1080 pixels with default options in less than 10 seconds on a CPU with 8 or more cores from 2023 or later.

#### Scenario: Full HD timing
- **WHEN** the user assigns two 1920×1080 images on an Apple M3 Pro with default options
- **THEN** the assignment step finishes in less than 10 seconds
