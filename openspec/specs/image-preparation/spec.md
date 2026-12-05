# image-preparation Specification

## Purpose
Loads the source image and the reference image and brings both to the same output size,
so that every later step works on two images with exactly the same number of pixels.

## Requirements

### Requirement: Supported input formats
The system SHALL read source and reference images in PNG, JPEG, WebP, BMP, TIFF and GIF format. For an animated GIF the system SHALL use the first frame.

#### Scenario: Load a JPEG and a PNG
- **WHEN** the user passes a JPEG source and a PNG reference
- **THEN** the system loads both images and continues without an error

#### Scenario: Animated GIF input
- **WHEN** the user passes an animated GIF as source
- **THEN** the system uses the first frame of the GIF as the source image

### Requirement: Unreadable input is reported
The system SHALL stop with an error that names the file path when an input file does not exist, cannot be read, or is not a supported image.

#### Scenario: Missing source file
- **WHEN** the user passes a source path that does not exist
- **THEN** the system exits with a non-zero code
- **AND** the error message contains the path

#### Scenario: Unsupported file content
- **WHEN** the user passes a text file as reference
- **THEN** the system exits with a non-zero code and an error that names the file and says the format is not supported

### Requirement: EXIF orientation is applied
The system SHALL rotate and mirror a JPEG, TIFF or WebP image according to its EXIF orientation tag before fitting it.

#### Scenario: Rotated photo
- **WHEN** a JPEG is stored in landscape pixels with an EXIF orientation of 90 degrees clockwise
- **THEN** the system treats it as a portrait image

### Requirement: Output size
The system SHALL bring both images to one output size. The default output size SHALL be 1920×1080. Width and height SHALL each be at least 2 pixels, and their product SHALL be at most 3840×2160 pixels.

#### Scenario: Default size
- **WHEN** the user does not give an output size
- **THEN** both prepared images are 1920 pixels wide and 1080 pixels high

#### Scenario: Custom size
- **WHEN** the user gives the size `1280x720`
- **THEN** both prepared images are 1280 pixels wide and 720 pixels high

#### Scenario: Size too large
- **WHEN** the user gives the size `7680x4320`
- **THEN** the system exits with a usage error that names the maximum of 3840×2160 pixels

### Requirement: Fit modes
The system SHALL support three fit modes, applied to each image independently: `cover` scales the image to fill the output and crops the overflow around the centre; `contain` scales the image to fit inside the output and fills the remaining area with the background colour; `stretch` scales width and height independently. The default fit mode SHALL be `cover`.

#### Scenario: Cover crops around the centre
- **WHEN** a 2000×1000 image is fitted to 1000×1000 with `cover`
- **THEN** the result contains the centre 1000×1000 region of the image

#### Scenario: Contain pads with the background colour
- **WHEN** a 1000×1000 image is fitted to 2000×1000 with `contain` and the background colour is `#ff0000`
- **THEN** the left 500 and right 500 pixel columns of the result are `#ff0000`

#### Scenario: Stretch keeps all content
- **WHEN** a 1000×1000 image is fitted to 2000×1000 with `stretch`
- **THEN** the result is 2000×1000 and no part of the image is cropped

### Requirement: Transparency is flattened
The system SHALL composite images with an alpha channel over the background colour. The default background colour SHALL be black (`#000000`).

#### Scenario: Transparent PNG
- **WHEN** a fully transparent PNG is loaded with the background colour `#ffffff`
- **THEN** every pixel of the prepared image is white
