# video-export Specification

## Purpose
Writes the rendered frames to a video file, an animated GIF or a numbered PNG sequence,
so that the transition can be watched, shared or edited further.

## Requirements

### Requirement: Output format selection
The system SHALL choose the output format from the file extension: `.mp4`, `.mov`, `.mkv`, `.webm` and `.gif`. An output path that ends with a path separator or names an existing directory SHALL produce a PNG sequence. An explicit format option SHALL override the extension and SHALL also offer `null`, which discards all frames.

#### Scenario: Unknown extension
- **WHEN** the user gives the output `transition.avi`
- **THEN** the system exits with a usage error that lists the supported formats

#### Scenario: Directory output
- **WHEN** the user gives the output `frames/`
- **THEN** the system writes the PNG sequence into the directory `frames`

#### Scenario: Discard frames
- **WHEN** the user selects the format `null`
- **THEN** the system renders all frames and writes no output file

### Requirement: PNG sequence
For a PNG sequence the system SHALL create the directory if needed and write one PNG file per output frame, named `frame_000000.png`, `frame_000001.png` and so on, without requiring ffmpeg.

#### Scenario: Frame files
- **WHEN** the user renders 300 frames to a PNG sequence
- **THEN** the directory contains the files `frame_000000.png` to `frame_000299.png`

### Requirement: Video encoding
For `.mp4`, `.mov` and `.mkv` the system SHALL encode H.264 with the `yuv420p` pixel format at the chosen frame rate. It SHALL use the encoder `libx264` when the ffmpeg build offers it and otherwise the platform hardware H.264 encoder. For `.webm` it SHALL encode VP9 with `libvpx-vp9`.

#### Scenario: MP4 output
- **WHEN** the user renders to `out.mp4` at 60 frames per second
- **THEN** `ffprobe` reports an H.264 stream with pixel format `yuv420p` and a frame rate of 60

#### Scenario: Even dimensions for video
- **WHEN** the output size has an odd width or height and the format is a video format
- **THEN** the system exits with a usage error that says video formats need an even width and height

### Requirement: Quality and encoder options
The system SHALL accept a quality value from 0 to 51 for the software encoders, where lower values give higher quality, with a default of 18. The system SHALL accept an explicit ffmpeg encoder name that replaces the automatic choice.

#### Scenario: Explicit encoder
- **WHEN** the user selects the encoder `hevc_videotoolbox` for `out.mp4`
- **THEN** the system passes `hevc_videotoolbox` to ffmpeg as the video encoder

### Requirement: Animated GIF
For `.gif` the system SHALL generate one colour palette from the frames and encode an animated GIF that loops forever.

#### Scenario: GIF output
- **WHEN** the user renders to `out.gif`
- **THEN** the result is a valid animated GIF with as many frames as the timeline and a loop count of infinite

### Requirement: Locating ffmpeg
The system SHALL use the ffmpeg binary given by option, otherwise the one on `PATH`. When no ffmpeg binary is found for a format that needs it, the system SHALL stop before rendering with an error that says ffmpeg is required and that a PNG sequence works without it.

#### Scenario: ffmpeg missing
- **WHEN** no ffmpeg binary is available and the user renders to `out.mp4`
- **THEN** the system exits with an error before rendering the first frame
- **AND** the error mentions the PNG sequence output as an alternative

### Requirement: Encoder failures are reported
When ffmpeg exits with an error, the system SHALL exit with a non-zero code, show the last 20 lines of ffmpeg's error output and remove the incomplete output file.

#### Scenario: Unknown encoder name
- **WHEN** the user selects an encoder name that the ffmpeg build does not offer
- **THEN** the system exits with a non-zero code, shows ffmpeg's error output and leaves no output file

### Requirement: Existing outputs are protected
The system SHALL refuse to replace an existing output file, or to write into a PNG sequence directory that already contains `frame_*.png` files, unless the user passes the overwrite option.

#### Scenario: Output exists
- **WHEN** `out.mp4` exists and the user renders to `out.mp4` without the overwrite option
- **THEN** the system exits with an error before rendering and leaves `out.mp4` unchanged

#### Scenario: Overwrite allowed
- **WHEN** `out.mp4` exists and the user renders to `out.mp4` with the overwrite option
- **THEN** the system replaces `out.mp4`
