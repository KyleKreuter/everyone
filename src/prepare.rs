// SPDX-License-Identifier: GPL-3.0-or-later
//! Loading input images and fitting them to the output size.

use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage};

/// Largest number of pixels in an output frame (3840×2160).
pub const MAX_PIXELS: u64 = 3840 * 2160;

/// Smallest width or height of an output frame.
pub const MIN_SIDE: u32 = 2;

/// Errors while loading or preparing an image.
#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    /// The file could not be opened or read.
    #[error("cannot read image file '{path}': {source}")]
    Read {
        /// Path of the file.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// The file content is not an image format that the tool supports.
    #[error(
        "'{path}' is not a supported image format (supported: PNG, JPEG, WebP, BMP, TIFF, GIF)"
    )]
    Unsupported {
        /// Path of the file.
        path: PathBuf,
    },
    /// The file looked like an image but could not be decoded.
    #[error("cannot decode image file '{path}': {source}")]
    Decode {
        /// Path of the file.
        path: PathBuf,
        /// Underlying decoder error.
        source: image::ImageError,
    },
}

/// Width and height of the output in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl Size {
    /// Creates a size after checking the limits of [`Size::validate`].
    pub fn new(width: u32, height: u32) -> Result<Self, String> {
        let size = Self { width, height };
        size.validate()?;
        Ok(size)
    }

    /// Checks that both sides are at least [`MIN_SIDE`] and the area is at most [`MAX_PIXELS`].
    pub fn validate(&self) -> Result<(), String> {
        if self.width < MIN_SIDE || self.height < MIN_SIDE {
            return Err(format!(
                "width and height must each be at least {MIN_SIDE} pixels, got {self}"
            ));
        }
        if self.pixel_count() > MAX_PIXELS {
            return Err(format!(
                "{self} has {} pixels; the maximum is 3840x2160 ({MAX_PIXELS}) pixels",
                self.pixel_count()
            ));
        }
        Ok(())
    }

    /// Number of pixels.
    pub fn pixel_count(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// Number of pixels as `usize`.
    pub fn len(&self) -> usize {
        self.width as usize * self.height as usize
    }

    /// Returns `true` if the size has no pixels.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Cell grid with `cells` cells along the longer side and the same aspect ratio.
    ///
    /// The shorter side is rounded to the nearest whole number of cells and has at least
    /// [`MIN_SIDE`] cells. `None`, or a value of at least the longer side, gives one cell
    /// per pixel.
    pub fn cell_grid(&self, cells: Option<u32>) -> Size {
        let long = self.width.max(self.height);
        let Some(cells) = cells.filter(|&c| c < long) else {
            return *self;
        };
        let cells = cells.max(MIN_SIDE);
        let scale = |side: u32| {
            let scaled =
                (u64::from(side) * u64::from(cells) + u64::from(long) / 2) / u64::from(long);
            (scaled as u32).max(MIN_SIDE)
        };
        Size {
            width: scale(self.width),
            height: scale(self.height),
        }
    }
}

/// Smallest number of cells along the longer side.
pub const MIN_CELLS: u32 = MIN_SIDE;

/// Enlarges a cell image to `size` so that every pixel shows the cell whose centre is
/// nearest to the pixel centre, the lower cell index on equal distance.
///
/// This is the image that the renderer shows when no cell has moved.
pub fn upscale_cells(image: &RgbImage, size: Size) -> RgbImage {
    let (gw, gh) = image.dimensions();
    if (gw, gh) == (size.width, size.height) {
        return image.clone();
    }
    let index = |pixel: u32, cells: u32, side: u32| -> u32 {
        // Cell i has its centre at (i + 0.5) * side / cells. The nearest centre to the
        // pixel centre c is i = c * cells / side - 0.5, rounded half down.
        let scale = f64::from(side) / f64::from(cells);
        let c = f64::from(pixel) + 0.5;
        ((c / scale - 1.0).ceil().max(0.0) as u32).min(cells - 1)
    };
    let columns: Vec<u32> = (0..size.width).map(|x| index(x, gw, size.width)).collect();
    RgbImage::from_fn(size.width, size.height, |x, y| {
        *image.get_pixel(columns[x as usize], index(y, gh, size.height))
    })
}

impl Default for Size {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
        }
    }
}

impl fmt::Display for Size {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width, self.height)
    }
}

impl FromStr for Size {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (w, h) = s
            .split_once(['x', 'X'])
            .ok_or_else(|| format!("expected WIDTHxHEIGHT, for example 1920x1080, got '{s}'"))?;
        let width = w
            .trim()
            .parse::<u32>()
            .map_err(|_| format!("invalid width '{w}'"))?;
        let height = h
            .trim()
            .parse::<u32>()
            .map_err(|_| format!("invalid height '{h}'"))?;
        Self::new(width, height)
    }
}

/// How an image is brought to the output size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Fit {
    /// Scale to fill the output and crop the overflow around the centre.
    #[default]
    Cover,
    /// Scale to fit inside the output and fill the rest with the background colour.
    Contain,
    /// Scale width and height independently.
    Stretch,
}

/// An sRGB colour with 8 bits per channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color(pub [u8; 3]);

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

impl FromStr for Color {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let hex = s.strip_prefix('#').unwrap_or(s);
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("expected a colour like #rrggbb, got '{s}'"));
        }
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).expect("checked hex");
        Ok(Self([channel(0), channel(2), channel(4)]))
    }
}

/// Loads an image file, applies its EXIF orientation and returns the first frame.
pub fn load(path: &Path) -> Result<DynamicImage, PrepareError> {
    let reader = ImageReader::open(path)
        .map_err(|source| PrepareError::Read {
            path: path.to_path_buf(),
            source,
        })?
        .with_guessed_format()
        .map_err(|source| PrepareError::Read {
            path: path.to_path_buf(),
            source,
        })?;
    if reader.format().is_none() {
        return Err(PrepareError::Unsupported {
            path: path.to_path_buf(),
        });
    }
    let decode_err = |source| PrepareError::Decode {
        path: path.to_path_buf(),
        source,
    };
    let mut decoder = reader.into_decoder().map_err(decode_err)?;
    let orientation = decoder.orientation().map_err(decode_err)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(decode_err)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// Composites an image over a background colour and drops the alpha channel.
pub fn flatten(image: &DynamicImage, background: Color) -> RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    let rgba = image.to_rgba8();
    let [br, bg, bb] = background.0.map(u32::from);
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y).0;
        let a = u32::from(p[3]);
        let blend = |c: u8, b: u32| ((u32::from(c) * a + b * (255 - a) + 127) / 255) as u8;
        Rgb([blend(p[0], br), blend(p[1], bg), blend(p[2], bb)])
    })
}

/// Brings an image to the output size with the given fit mode.
pub fn fit(image: &RgbImage, size: Size, mode: Fit, background: Color) -> RgbImage {
    let (w, h) = image.dimensions();
    let (tw, th) = (size.width, size.height);
    match mode {
        Fit::Stretch => resize(image, tw, th),
        Fit::Cover => {
            let scale = f64::max(f64::from(tw) / f64::from(w), f64::from(th) / f64::from(h));
            let sw = ((f64::from(w) * scale).round() as u32).max(tw);
            let sh = ((f64::from(h) * scale).round() as u32).max(th);
            let scaled = resize(image, sw, sh);
            imageops::crop_imm(&scaled, (sw - tw) / 2, (sh - th) / 2, tw, th).to_image()
        }
        Fit::Contain => {
            let scale = f64::min(f64::from(tw) / f64::from(w), f64::from(th) / f64::from(h));
            let sw = ((f64::from(w) * scale).round() as u32).clamp(1, tw);
            let sh = ((f64::from(h) * scale).round() as u32).clamp(1, th);
            let scaled = resize(image, sw, sh);
            let mut canvas = RgbImage::from_pixel(tw, th, Rgb(background.0));
            imageops::replace(
                &mut canvas,
                &scaled,
                i64::from((tw - sw) / 2),
                i64::from((th - sh) / 2),
            );
            canvas
        }
    }
}

fn resize(image: &RgbImage, width: u32, height: u32) -> RgbImage {
    if image.dimensions() == (width, height) {
        image.clone()
    } else {
        imageops::resize(image, width, height, FilterType::Lanczos3)
    }
}

/// Loads an image file and fits it to the output size.
pub fn prepare(
    path: &Path,
    size: Size,
    mode: Fit,
    background: Color,
) -> Result<RgbImage, PrepareError> {
    let image = load(path)?;
    Ok(fit(&flatten(&image, background), size, mode, background))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn gradient(w: u32, h: u32) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| Rgb([(x % 256) as u8, (y % 256) as u8, 7]))
    }

    #[test]
    fn size_parsing_and_limits() {
        assert_eq!(
            "1280x720".parse::<Size>().unwrap(),
            Size::new(1280, 720).unwrap()
        );
        assert_eq!(Size::default(), Size::new(1920, 1080).unwrap());
        let err = "7680x4320".parse::<Size>().unwrap_err();
        assert!(err.contains("3840x2160"), "{err}");
        assert!("1x100".parse::<Size>().is_err());
        assert!("100".parse::<Size>().is_err());
    }

    #[test]
    fn cell_grids_keep_the_aspect_ratio() {
        let hd = Size::default();
        assert_eq!(hd.cell_grid(None), hd);
        assert_eq!(hd.cell_grid(Some(1920)), hd);
        assert_eq!(hd.cell_grid(Some(5000)), hd);
        assert_eq!(hd.cell_grid(Some(128)), Size::new(128, 72).unwrap());
        assert_eq!(
            Size::new(810, 1080).unwrap().cell_grid(Some(128)),
            Size::new(96, 128).unwrap()
        );
        assert_eq!(hd.cell_grid(Some(2)), Size::new(2, 2).unwrap());
    }

    #[test]
    fn upscaled_cells_are_blocks_for_whole_factors() {
        let cells = gradient(4, 3);
        let out = upscale_cells(&cells, Size::new(16, 12).unwrap());
        for (x, y, p) in out.enumerate_pixels() {
            assert_eq!(p, cells.get_pixel(x / 4, y / 4));
        }
        let same = upscale_cells(&cells, Size::new(4, 3).unwrap());
        assert_eq!(same, cells);
    }

    #[test]
    fn colour_parsing() {
        assert_eq!("#ff0080".parse::<Color>().unwrap(), Color([255, 0, 128]));
        assert_eq!("00ff00".parse::<Color>().unwrap(), Color([0, 255, 0]));
        assert!("#fff".parse::<Color>().is_err());
        assert_eq!(Color([1, 2, 255]).to_string(), "#0102ff");
    }

    #[test]
    fn cover_crops_around_the_centre() {
        let img = gradient(2000, 1000);
        let out = fit(
            &img,
            Size::new(1000, 1000).unwrap(),
            Fit::Cover,
            Color::default(),
        );
        assert_eq!(out.dimensions(), (1000, 1000));
        for (x, y) in [(0, 0), (999, 999), (500, 123)] {
            assert_eq!(out.get_pixel(x, y), img.get_pixel(x + 500, y));
        }
    }

    #[test]
    fn contain_pads_with_the_background() {
        let img = gradient(1000, 1000);
        let red = Color([255, 0, 0]);
        let out = fit(&img, Size::new(2000, 1000).unwrap(), Fit::Contain, red);
        assert_eq!(out.dimensions(), (2000, 1000));
        for y in [0, 500, 999] {
            for x in (0..500).chain(1500..2000) {
                assert_eq!(out.get_pixel(x, y).0, red.0);
            }
            assert_eq!(out.get_pixel(500, y), img.get_pixel(0, y));
        }
    }

    #[test]
    fn stretch_keeps_all_content() {
        let mut img = RgbImage::from_pixel(1000, 1000, Rgb([0, 0, 0]));
        img.put_pixel(0, 0, Rgb([255, 255, 255]));
        img.put_pixel(999, 999, Rgb([255, 255, 255]));
        let out = fit(
            &img,
            Size::new(2000, 1000).unwrap(),
            Fit::Stretch,
            Color::default(),
        );
        assert_eq!(out.dimensions(), (2000, 1000));
        assert!(out.get_pixel(0, 0).0[0] > 100);
        assert!(out.get_pixel(1999, 999).0[0] > 100);
    }

    #[test]
    fn transparent_png_becomes_background() {
        let img = DynamicImage::ImageRgba8(RgbaImage::from_pixel(4, 4, Rgba([10, 20, 30, 0])));
        let flat = flatten(&img, Color([255, 255, 255]));
        assert!(flat.pixels().all(|p| p.0 == [255, 255, 255]));
    }

    #[test]
    fn loads_png_jpeg_and_first_gif_frame() {
        let dir = tempfile::tempdir().unwrap();
        let img = gradient(32, 16);
        for ext in ["png", "jpg", "bmp", "tiff", "webp"] {
            let path = dir.path().join(format!("img.{ext}"));
            img.save(&path).unwrap();
            let loaded = load(&path).unwrap();
            assert_eq!((loaded.width(), loaded.height()), (32, 16), "{ext}");
        }

        // Two-frame GIF: the first frame is red, the second blue.
        let path = dir.path().join("anim.gif");
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut encoder = image::codecs::gif::GifEncoder::new(file);
            for colour in [[255, 0, 0, 255], [0, 0, 255, 255]] {
                let frame = image::Frame::new(RgbaImage::from_pixel(8, 8, Rgba(colour)));
                encoder.encode_frame(frame).unwrap();
            }
        }
        let first = load(&path).unwrap().to_rgb8();
        let p = first.get_pixel(3, 3).0;
        assert!(p[0] > 200 && p[2] < 50, "{p:?}");
    }

    #[test]
    fn missing_and_unsupported_files_name_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.png");
        let err = load(&missing).unwrap_err().to_string();
        assert!(err.contains("missing.png"), "{err}");

        let text = dir.path().join("notes.txt");
        std::fs::write(&text, "hello, not an image").unwrap();
        let err = load(&text).unwrap_err();
        assert!(matches!(err, PrepareError::Unsupported { .. }));
        assert!(err.to_string().contains("notes.txt"));
        assert!(err.to_string().contains("not a supported image format"));
    }

    #[test]
    fn exif_rotation_is_applied() {
        // A landscape JPEG with orientation 6 (rotate 90 degrees clockwise) must come out portrait.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rotated.jpg");
        let img = gradient(40, 20);
        let mut jpeg = Vec::new();
        img.write_to(
            &mut std::io::Cursor::new(&mut jpeg),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
        std::fs::write(&path, insert_exif_orientation(&jpeg, 6)).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!((loaded.width(), loaded.height()), (20, 40));
    }

    /// Inserts an APP1 EXIF segment with only an orientation tag after the SOI marker.
    fn insert_exif_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"MM\x00\x2a\x00\x00\x00\x08"); // big-endian header, IFD at 8
        tiff.extend_from_slice(&1u16.to_be_bytes()); // one entry
        tiff.extend_from_slice(&0x0112u16.to_be_bytes()); // Orientation
        tiff.extend_from_slice(&3u16.to_be_bytes()); // SHORT
        tiff.extend_from_slice(&1u32.to_be_bytes()); // count
        tiff.extend_from_slice(&orientation.to_be_bytes());
        tiff.extend_from_slice(&[0, 0]); // padding of the value field
        tiff.extend_from_slice(&0u32.to_be_bytes()); // no next IFD
        let mut payload = b"Exif\x00\x00".to_vec();
        payload.extend_from_slice(&tiff);
        let mut out = jpeg[..2].to_vec();
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&payload);
        out.extend_from_slice(&jpeg[2..]);
        out
    }
}
