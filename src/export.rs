// SPDX-License-Identifier: GPL-3.0-or-later
//! Writing frames to videos, GIFs and PNG sequences.

use std::collections::{HashSet, VecDeque};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crate::prepare::Size;

/// Output format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    /// H.264 in an MP4 container.
    Mp4,
    /// H.264 in a QuickTime container.
    Mov,
    /// H.264 in a Matroska container.
    Mkv,
    /// VP9 in a WebM container.
    Webm,
    /// Animated GIF.
    Gif,
    /// Numbered PNG files in a directory.
    Png,
    /// Discard all frames.
    Null,
}

impl Format {
    /// Returns `true` for formats that are encoded by ffmpeg.
    pub fn needs_ffmpeg(self) -> bool {
        !matches!(self, Self::Png | Self::Null)
    }

    /// Returns `true` for video formats that need an even width and height.
    pub fn needs_even_size(self) -> bool {
        matches!(self, Self::Mp4 | Self::Mov | Self::Mkv | Self::Webm)
    }

    fn muxer(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mov => "mov",
            Self::Mkv => "matroska",
            Self::Webm => "webm",
            Self::Gif => "gif",
            Self::Png | Self::Null => unreachable!("not encoded by ffmpeg"),
        }
    }
}

/// Errors while exporting frames.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// The output path does not determine a format.
    #[error(
        "cannot tell the output format of '{0}'; use one of .mp4, .mov, .mkv, .webm, .gif, a directory ending in '/', or --format"
    )]
    UnknownFormat(PathBuf),
    /// The output already exists.
    #[error("'{0}' already exists; pass --overwrite to replace it")]
    Exists(PathBuf),
    /// A video format was combined with an odd frame size.
    #[error("video formats need an even width and height, got {0}")]
    OddSize(Size),
    /// No ffmpeg binary was found.
    #[error(
        "ffmpeg is required for this output format but was not found{0}; install ffmpeg, pass --ffmpeg <PATH>, or write a PNG sequence by giving a directory such as 'frames/' as output"
    )]
    FfmpegMissing(String),
    /// No suitable encoder is available in the ffmpeg build.
    #[error("{0}")]
    NoEncoder(String),
    /// ffmpeg failed.
    #[error("ffmpeg failed ({status}):\n{log}")]
    Ffmpeg {
        /// Exit status of ffmpeg.
        status: String,
        /// Last lines of ffmpeg's error output.
        log: String,
    },
    /// Reading or writing a file failed.
    #[error("cannot write '{path}': {source}")]
    Io {
        /// Path involved.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// Encoding a PNG frame failed.
    #[error("cannot write '{path}': {source}")]
    Image {
        /// Path involved.
        path: PathBuf,
        /// Underlying encoder error.
        source: image::ImageError,
    },
}

/// Determines the output format from an explicit choice or the output path.
pub fn detect_format(
    output: Option<&Path>,
    explicit: Option<Format>,
) -> Result<Format, ExportError> {
    if let Some(format) = explicit {
        return Ok(format);
    }
    let Some(path) = output else {
        return Err(ExportError::UnknownFormat(PathBuf::new()));
    };
    let text = path.as_os_str().to_string_lossy();
    if text.ends_with('/') || text.ends_with(std::path::MAIN_SEPARATOR) || path.is_dir() {
        return Ok(Format::Png);
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" => Ok(Format::Mp4),
        "mov" => Ok(Format::Mov),
        "mkv" => Ok(Format::Mkv),
        "webm" => Ok(Format::Webm),
        "gif" => Ok(Format::Gif),
        _ => Err(ExportError::UnknownFormat(path.to_path_buf())),
    }
}

/// Fails if writing to `path` would replace existing output and `overwrite` is not set.
pub fn check_output(path: &Path, format: Format, overwrite: bool) -> Result<(), ExportError> {
    if overwrite || format == Format::Null {
        return Ok(());
    }
    if format == Format::Png {
        if let Ok(entries) = std::fs::read_dir(path) {
            let has_frames = entries.flatten().any(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.starts_with("frame_") && name.ends_with(".png")
            });
            if has_frames {
                return Err(ExportError::Exists(path.to_path_buf()));
            }
        }
        return Ok(());
    }
    if path.exists() {
        return Err(ExportError::Exists(path.to_path_buf()));
    }
    Ok(())
}

/// Receives the frames of an animation.
pub trait FrameSink: Send {
    /// Writes one RGBA8 frame.
    fn write_frame(&mut self, rgba: &[u8]) -> Result<(), ExportError>;

    /// Completes the output.
    fn finish(self: Box<Self>) -> Result<(), ExportError>;

    /// Stops after an error and removes incomplete output where possible.
    fn abort(self: Box<Self>);
}

/// Discards all frames.
pub struct NullSink;

impl FrameSink for NullSink {
    fn write_frame(&mut self, _: &[u8]) -> Result<(), ExportError> {
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<(), ExportError> {
        Ok(())
    }

    fn abort(self: Box<Self>) {}
}

/// Writes numbered PNG files into a directory.
pub struct PngSequenceSink {
    dir: PathBuf,
    size: Size,
    next: usize,
}

impl PngSequenceSink {
    /// Creates the directory if needed.
    pub fn new(dir: &Path, size: Size) -> Result<Self, ExportError> {
        std::fs::create_dir_all(dir).map_err(|source| ExportError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        Ok(Self {
            dir: dir.to_path_buf(),
            size,
            next: 0,
        })
    }
}

impl FrameSink for PngSequenceSink {
    fn write_frame(&mut self, rgba: &[u8]) -> Result<(), ExportError> {
        let path = self.dir.join(format!("frame_{:06}.png", self.next));
        // Frames are opaque; store RGB to keep the files smaller.
        let rgb: Vec<u8> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        image::save_buffer(
            &path,
            &rgb,
            self.size.width,
            self.size.height,
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|source| ExportError::Image { path, source })?;
        self.next += 1;
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<(), ExportError> {
        Ok(())
    }

    fn abort(self: Box<Self>) {}
}

/// Settings of the ffmpeg sink.
#[derive(Clone, Debug)]
pub struct FfmpegSettings {
    /// Path of the ffmpeg binary.
    pub ffmpeg: PathBuf,
    /// Encoder chosen by the user, replacing the automatic choice.
    pub encoder: Option<String>,
    /// Quality for software encoders, 0 to 51, lower is better.
    pub crf: u8,
    /// Frames per second.
    pub fps: u32,
    /// Frame size.
    pub size: Size,
}

/// Finds the ffmpeg binary: the explicit path if given, otherwise `ffmpeg` on `PATH`.
pub fn find_ffmpeg(explicit: Option<&Path>) -> Result<PathBuf, ExportError> {
    if let Some(path) = explicit {
        return if path.is_file() {
            Ok(path.to_path_buf())
        } else {
            Err(ExportError::FfmpegMissing(format!(
                " at '{}'",
                path.display()
            )))
        };
    }
    let names: &[&str] = if cfg!(windows) {
        &["ffmpeg.exe", "ffmpeg"]
    } else {
        &["ffmpeg"]
    };
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path_var)
        .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| ExportError::FfmpegMissing(" on PATH".to_string()))
}

/// Lists the video encoders of an ffmpeg binary.
pub fn list_encoders(ffmpeg: &Path) -> Result<HashSet<String>, ExportError> {
    let output = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .stdin(Stdio::null())
        .output()
        .map_err(|source| ExportError::Io {
            path: ffmpeg.to_path_buf(),
            source,
        })?;
    Ok(parse_encoders(&String::from_utf8_lossy(&output.stdout)))
}

fn parse_encoders(listing: &str) -> HashSet<String> {
    listing
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let flags = parts.next()?;
            let name = parts.next()?;
            (flags.len() == 6 && flags.starts_with('V') && name != "=").then(|| name.to_string())
        })
        .collect()
}

/// Chooses the video encoder for a format.
pub fn choose_encoder(
    format: Format,
    available: &HashSet<String>,
    explicit: Option<&str>,
) -> Result<String, ExportError> {
    if let Some(name) = explicit {
        return Ok(name.to_string());
    }
    let candidates: &[&str] = match format {
        Format::Mp4 | Format::Mov | Format::Mkv => &["libx264", "h264_videotoolbox", "h264_mf"],
        Format::Webm => &["libvpx-vp9"],
        Format::Gif => &["gif"],
        Format::Png | Format::Null => return Ok(String::new()),
    };
    candidates
        .iter()
        .find(|c| available.contains(**c))
        .map(|c| c.to_string())
        .ok_or_else(|| {
            ExportError::NoEncoder(format!(
                "this ffmpeg build has none of the encoders {} for {format:?} output; choose one with --encoder or write a PNG sequence",
                candidates.join(", ")
            ))
        })
}

/// Builds the ffmpeg arguments for writing raw RGBA frames from standard input to `output`.
pub fn ffmpeg_args(
    format: Format,
    encoder: &str,
    settings: &FfmpegSettings,
    output: &Path,
) -> Vec<OsString> {
    let Size { width, height } = settings.size;
    let mut args: Vec<OsString> = [
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &format!("{width}x{height}"),
        "-r",
        &settings.fps.to_string(),
        "-i",
        "-",
    ]
    .iter()
    .map(OsString::from)
    .collect();
    let mut push = |items: &[&str]| args.extend(items.iter().map(OsString::from));

    let crf = settings.crf.to_string();
    let bitrate = format!(
        "{}",
        (u64::from(width) * u64::from(height) * u64::from(settings.fps) / 7).max(1_000_000)
    );
    match format {
        Format::Gif => {
            push(&[
                "-filter_complex",
                "[0:v]split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=sierra2_4a",
                "-loop",
                "0",
            ]);
        }
        _ => {
            push(&["-c:v", encoder]);
            match encoder {
                "libx264" => push(&["-preset", "medium", "-crf", &crf]),
                "libvpx-vp9" => push(&["-crf", &crf, "-b:v", "0", "-row-mt", "1"]),
                "h264_videotoolbox" | "h264_mf" => push(&["-b:v", &bitrate]),
                _ => {}
            }
            push(&["-pix_fmt", "yuv420p"]);
            if matches!(format, Format::Mp4 | Format::Mov) {
                push(&["-movflags", "+faststart"]);
            }
        }
    }
    push(&["-f", format.muxer()]);
    args.push(output.as_os_str().to_owned());
    args
}

/// Encodes frames with an ffmpeg child process.
///
/// ffmpeg writes to a temporary file next to the output, which replaces the output only
/// after ffmpeg succeeded. On failure the temporary file is removed and an existing
/// output stays untouched.
pub struct FfmpegSink {
    child: Child,
    stdin: Option<ChildStdin>,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    stderr_thread: Option<JoinHandle<()>>,
    temp: PathBuf,
    output: PathBuf,
}

/// Number of ffmpeg error lines kept for error messages.
const STDERR_LINES: usize = 20;

impl FfmpegSink {
    /// Starts ffmpeg. `log_command` receives the command line for diagnostics.
    pub fn spawn(
        format: Format,
        encoder: &str,
        settings: &FfmpegSettings,
        output: &Path,
        log_command: impl FnOnce(&str),
    ) -> Result<Self, ExportError> {
        let temp = temp_path(output);
        let args = ffmpeg_args(format, encoder, settings, &temp);
        log_command(&format!(
            "{} {}",
            settings.ffmpeg.display(),
            args.iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        ));
        let mut child = Command::new(&settings.ffmpeg)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|source| ExportError::Io {
                path: settings.ffmpeg.clone(),
                source,
            })?;
        let stdin = child.stdin.take();
        let stderr = child.stderr.take().expect("stderr is piped");
        let stderr_tail = Arc::new(Mutex::new(VecDeque::new()));
        let tail = Arc::clone(&stderr_tail);
        let stderr_thread = std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut tail = tail.lock().expect("stderr lock");
                if tail.len() == STDERR_LINES {
                    tail.pop_front();
                }
                tail.push_back(line);
            }
        });
        Ok(Self {
            child,
            stdin,
            stderr_tail,
            stderr_thread: Some(stderr_thread),
            temp,
            output: output.to_path_buf(),
        })
    }

    fn wait(&mut self) -> Result<(), ExportError> {
        drop(self.stdin.take());
        let status = self.child.wait().map_err(|source| ExportError::Io {
            path: self.output.clone(),
            source,
        })?;
        if let Some(thread) = self.stderr_thread.take() {
            let _ = thread.join();
        }
        if status.success() {
            Ok(())
        } else {
            let log = self
                .stderr_tail
                .lock()
                .expect("stderr lock")
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n");
            Err(ExportError::Ffmpeg {
                status: status.to_string(),
                log,
            })
        }
    }
}

fn temp_path(output: &Path) -> PathBuf {
    let name = output
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_string());
    output.with_file_name(format!(".{name}.partial"))
}

impl FrameSink for FfmpegSink {
    fn write_frame(&mut self, rgba: &[u8]) -> Result<(), ExportError> {
        let stdin = self.stdin.as_mut().expect("stdin is open while writing");
        if let Err(source) = stdin.write_all(rgba) {
            // A broken pipe means ffmpeg stopped; its own error is more useful.
            self.wait()?;
            return Err(ExportError::Io {
                path: self.output.clone(),
                source,
            });
        }
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> Result<(), ExportError> {
        if let Err(err) = self.wait() {
            let _ = std::fs::remove_file(&self.temp);
            return Err(err);
        }
        std::fs::rename(&self.temp, &self.output).map_err(|source| ExportError::Io {
            path: self.output.clone(),
            source,
        })
    }

    fn abort(mut self: Box<Self>) {
        drop(self.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(thread) = self.stderr_thread.take() {
            let _ = thread.join();
        }
        let _ = std::fs::remove_file(&self.temp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_from_extensions() {
        let f = |p: &str| detect_format(Some(Path::new(p)), None);
        assert_eq!(f("a.mp4").unwrap(), Format::Mp4);
        assert_eq!(f("a.MOV").unwrap(), Format::Mov);
        assert_eq!(f("a.mkv").unwrap(), Format::Mkv);
        assert_eq!(f("a.webm").unwrap(), Format::Webm);
        assert_eq!(f("a.gif").unwrap(), Format::Gif);
        assert_eq!(f("frames/").unwrap(), Format::Png);
        let err = f("transition.avi").unwrap_err().to_string();
        assert!(err.contains(".mp4") && err.contains(".gif"), "{err}");
        assert_eq!(
            detect_format(Some(Path::new("x.bin")), Some(Format::Mp4)).unwrap(),
            Format::Mp4
        );
        assert_eq!(
            detect_format(None, Some(Format::Null)).unwrap(),
            Format::Null
        );
    }

    #[test]
    fn existing_directory_is_a_png_sequence() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(detect_format(Some(dir.path()), None).unwrap(), Format::Png);
    }

    #[test]
    fn existing_outputs_are_protected() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("out.mp4");
        assert!(check_output(&file, Format::Mp4, false).is_ok());
        std::fs::write(&file, b"old").unwrap();
        assert!(matches!(
            check_output(&file, Format::Mp4, false),
            Err(ExportError::Exists(_))
        ));
        assert!(check_output(&file, Format::Mp4, true).is_ok());

        let frames = dir.path().join("frames");
        std::fs::create_dir(&frames).unwrap();
        assert!(check_output(&frames, Format::Png, false).is_ok());
        std::fs::write(frames.join("frame_000000.png"), b"x").unwrap();
        assert!(check_output(&frames, Format::Png, false).is_err());
        assert!(check_output(&frames, Format::Png, true).is_ok());
    }

    #[test]
    fn png_sequence_names() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("seq");
        let size = Size::new(4, 2).unwrap();
        let mut sink = Box::new(PngSequenceSink::new(&out, size).unwrap());
        for _ in 0..3 {
            sink.write_frame(&[255u8; 32]).unwrap();
        }
        sink.finish().unwrap();
        for i in 0..3 {
            assert!(out.join(format!("frame_{i:06}.png")).is_file());
        }
        assert!(!out.join("frame_000003.png").exists());
    }

    #[test]
    fn encoder_listing_is_parsed() {
        let listing = "Encoders:\n V..... = Video\n ------\n V....D libx264              libx264 H.264\n V....D h264_videotoolbox    VideoToolbox H.264 Encoder\n A....D aac                  AAC\n";
        let encoders = parse_encoders(listing);
        assert!(encoders.contains("libx264"));
        assert!(encoders.contains("h264_videotoolbox"));
        assert!(!encoders.contains("aac"));
        assert!(!encoders.contains("="));
    }

    #[test]
    fn encoder_choice_prefers_libx264_and_respects_explicit_choice() {
        let set = |names: &[&str]| names.iter().map(|s| s.to_string()).collect::<HashSet<_>>();
        let both = set(&["libx264", "h264_videotoolbox"]);
        assert_eq!(choose_encoder(Format::Mp4, &both, None).unwrap(), "libx264");
        let hw = set(&["h264_videotoolbox"]);
        assert_eq!(
            choose_encoder(Format::Mov, &hw, None).unwrap(),
            "h264_videotoolbox"
        );
        assert!(choose_encoder(Format::Mp4, &set(&[]), None).is_err());
        assert_eq!(
            choose_encoder(Format::Mp4, &set(&[]), Some("hevc_videotoolbox")).unwrap(),
            "hevc_videotoolbox"
        );
    }

    #[test]
    fn ffmpeg_arguments_for_mp4() {
        let settings = FfmpegSettings {
            ffmpeg: PathBuf::from("ffmpeg"),
            encoder: None,
            crf: 18,
            fps: 60,
            size: Size::new(1920, 1080).unwrap(),
        };
        let args = ffmpeg_args(Format::Mp4, "libx264", &settings, Path::new("o.mp4"));
        let text: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let joined = text.join(" ");
        assert!(joined.contains("-s 1920x1080 -r 60 -i -"), "{joined}");
        assert!(joined.contains("-c:v libx264 -preset medium -crf 18 -pix_fmt yuv420p"));
        assert!(joined.ends_with("-f mp4 o.mp4"));
    }
}
