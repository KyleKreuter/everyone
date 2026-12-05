# mapping-file Specification

## Purpose
Stores a computed assignment on disk so that the animation can be rendered again with
other animation or export options without computing the assignment again.

## Requirements

### Requirement: Mapping file content
A mapping file SHALL contain the output width and height, the colour of every prepared source pixel, and the assignment from each output position to a source pixel. It SHALL NOT require the original image files to render an animation.

#### Scenario: Render without the input images
- **WHEN** the user saves a mapping, deletes the source and reference files and renders the mapping
- **THEN** the system renders the animation without an error

### Requirement: Documented binary format
The mapping file SHALL use a versioned little-endian binary format that starts with a fixed magic value and a format version number. The format SHALL be documented in the repository.

#### Scenario: Header identifies the file
- **WHEN** the user opens a mapping file in a hex viewer
- **THEN** the first 8 bytes are the ASCII text `EVRYMAP\0`
- **AND** the next 4 bytes are the format version as a little-endian unsigned integer

### Requirement: Round trip
Loading a saved mapping file SHALL give the same width, height, source colours and assignment that were saved.

#### Scenario: Save and load
- **WHEN** the system saves a mapping and loads the file again
- **THEN** the loaded mapping is equal to the saved mapping

### Requirement: Invalid mapping files are rejected
The system SHALL reject a mapping file with an error that names the file when the magic value is wrong, the version is not supported, the file is truncated or too long, the size is outside the allowed output size, or the assignment is not a one-to-one assignment.

#### Scenario: Wrong magic value
- **WHEN** the user passes a PNG file as mapping
- **THEN** the system exits with an error that says the file is not an everyone mapping file

#### Scenario: Truncated file
- **WHEN** the user passes a mapping file whose last 100 bytes were removed
- **THEN** the system exits with an error that says the file is truncated

#### Scenario: Duplicate source index
- **WHEN** a mapping file assigns the same source pixel to two positions
- **THEN** the system exits with an error that says the assignment is not one-to-one

#### Scenario: Newer format version
- **WHEN** a mapping file has a format version higher than the system supports
- **THEN** the system exits with an error that names both version numbers
