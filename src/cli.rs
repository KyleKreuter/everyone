// SPDX-License-Identifier: GPL-3.0-or-later
//! Command-line arguments.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use everyone::assign::ITERATIONS;
use everyone::export::Format;
use everyone::motion::{Easing, MAX_STAGGER, MotionStyle, StaggerPattern};
use everyone::prepare::{Color, Fit, MIN_CELLS, Size};
use everyone::render::Backend;
use everyone::timeline::{MAX_FPS, MAX_SECONDS};

/// Rearrange the pixels of any image into any other image, and render the transition.
#[derive(Debug, Parser)]
#[command(name = "everyone", version, about, propagate_version = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,

    /// Print nothing except errors.
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,

    /// Print diagnostic details such as the GPU adapter and the ffmpeg command line.
    #[arg(short, long, global = true)]
    pub verbose: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Assign, render and export the transition from SOURCE to REFERENCE.
    Morph(MorphArgs),
    /// Compute the assignment only, and write the still image or the mapping file.
    Assign(AssignArgs),
    /// Render and export the transition of a saved mapping file.
    Render(RenderArgs),
}

#[derive(Debug, Args)]
pub struct MorphArgs {
    /// Image whose pixels are rearranged.
    pub source: PathBuf,
    /// Image that the rearranged pixels imitate.
    pub reference: PathBuf,
    #[command(flatten)]
    pub prepare: PrepareArgs,
    #[command(flatten)]
    pub assign: AssignmentArgs,
    #[command(flatten)]
    pub motion: MotionArgs,
    #[command(flatten)]
    pub export: ExportArgs,
    /// Also write the rearranged still image as PNG.
    #[arg(long, value_name = "PATH")]
    pub still: Option<PathBuf>,
    /// Also write the mapping file for later `everyone render` runs.
    #[arg(long, value_name = "PATH")]
    pub save_mapping: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct AssignArgs {
    /// Image whose pixels are rearranged.
    pub source: PathBuf,
    /// Image that the rearranged pixels imitate.
    pub reference: PathBuf,
    #[command(flatten)]
    pub prepare: PrepareArgs,
    #[command(flatten)]
    pub assign: AssignmentArgs,
    #[command(flatten)]
    pub outputs: AssignOutputs,
    /// Replace existing output files.
    #[arg(long)]
    pub overwrite: bool,
}

#[derive(Debug, Args)]
#[group(required = true, multiple = true)]
pub struct AssignOutputs {
    /// Write the rearranged still image as PNG.
    #[arg(long, value_name = "PATH")]
    pub still: Option<PathBuf>,
    /// Write the mapping file for later `everyone render` runs.
    #[arg(long, value_name = "PATH")]
    pub save_mapping: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct RenderArgs {
    /// Mapping file written by `everyone assign` or `everyone morph`.
    pub mapping: PathBuf,
    /// Output size as WIDTHxHEIGHT, at least the cell grid of the mapping [default: the cell grid of the mapping].
    #[arg(long, value_name = "WxH")]
    pub size: Option<Size>,
    #[command(flatten)]
    pub motion: MotionArgs,
    #[command(flatten)]
    pub export: ExportArgs,
    /// Seed of random stagger delays, of the swirl noise and of the swarm.
    #[arg(long, default_value_t = 0, help_heading = "Animation")]
    pub seed: u64,
}

#[derive(Debug, Args)]
#[command(next_help_heading = "Image preparation")]
pub struct PrepareArgs {
    /// Output size as WIDTHxHEIGHT, at most 3840x2160 pixels in total.
    #[arg(long, default_value = "1920x1080", value_name = "WxH")]
    pub size: Size,
    /// How each image is brought to the output size.
    #[arg(long, value_enum, default_value_t = Fit::Cover)]
    pub fit: Fit,
    /// Colour behind transparent pixels and around `contain` images.
    #[arg(long, default_value = "#000000", value_name = "#RRGGBB")]
    pub background: Color,
    /// Number of cells along the longer side; every cell moves as one block [default: one cell per pixel].
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(i64::from(MIN_CELLS)..))]
    pub cells: Option<u32>,
}

#[derive(Debug, Args)]
#[command(next_help_heading = "Assignment")]
pub struct AssignmentArgs {
    /// Weight of pixel positions against colours; higher values shorten the paths.
    #[arg(long, default_value_t = 0.3, value_parser = non_negative, allow_negative_numbers = true)]
    pub proximity: f32,
    /// Number of sliced optimal transport iterations (1 to 1024).
    #[arg(long, default_value_t = 64, value_parser = clap::value_parser!(u32).range(i64::from(*ITERATIONS.start())..=i64::from(*ITERATIONS.end())))]
    pub iterations: u32,
    /// Seed of the assignment, of random stagger delays, of the swirl noise and of the swarm.
    #[arg(long, default_value_t = 0)]
    pub seed: u64,
}

#[derive(Debug, Args)]
#[command(next_help_heading = "Animation")]
pub struct MotionArgs {
    /// Length of the motion in seconds (greater than 0, at most 600).
    #[arg(long, default_value_t = 4.0, value_parser = duration, allow_negative_numbers = true)]
    pub duration: f32,
    /// Frames per second (1 to 240).
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_FPS)))]
    pub fps: u32,
    /// How the cells move; `swarm` ignores easing, stagger and swirl.
    #[arg(long = "motion", value_enum, default_value_t = MotionStyle::Flow)]
    pub style: MotionStyle,
    /// Easing curve of each pixel's progress.
    #[arg(long, value_enum, default_value_t = Easing::EaseInOut)]
    pub easing: Easing,
    /// Fraction of the motion over which start times are spread (0 to 0.9).
    #[arg(long, default_value_t = 0.5, value_parser = stagger, allow_negative_numbers = true)]
    pub stagger: f32,
    /// How start delays are chosen.
    #[arg(long, value_enum, default_value_t = StaggerPattern::Random)]
    pub stagger_pattern: StaggerPattern,
    /// Largest sideways offset of a path in output pixels.
    #[arg(long, default_value_t = 32.0, value_parser = non_negative, allow_negative_numbers = true)]
    pub swirl: f32,
    /// Seconds to show the first frame before the motion.
    #[arg(long, default_value_t = 0.5, value_parser = hold, allow_negative_numbers = true)]
    pub hold_start: f32,
    /// Seconds to show the last frame after the motion.
    #[arg(long, default_value_t = 0.5, value_parser = hold, allow_negative_numbers = true)]
    pub hold_end: f32,
    /// Play from the rearranged image back to the source image.
    #[arg(long)]
    pub reverse: bool,
    /// Append the motion played backwards so that the output loops.
    #[arg(long)]
    pub boomerang: bool,
    /// Rendering backend.
    #[arg(long, value_enum, default_value_t = Backend::Auto)]
    pub backend: Backend,
}

#[derive(Debug, Args)]
#[command(next_help_heading = "Export")]
pub struct ExportArgs {
    /// Output file (.mp4, .mov, .mkv, .webm, .gif) or directory for a PNG sequence (ending in '/').
    #[arg(short, long, value_name = "PATH")]
    pub output: Option<PathBuf>,
    /// Output format; overrides the file extension. `null` discards all frames.
    #[arg(long, value_enum)]
    pub format: Option<Format>,
    /// Quality of software encoders (0 to 51, lower is better).
    #[arg(long, default_value_t = 18, value_parser = clap::value_parser!(u8).range(0..=51))]
    pub crf: u8,
    /// ffmpeg video encoder to use instead of the automatic choice, for example hevc_videotoolbox.
    #[arg(long, value_name = "NAME")]
    pub encoder: Option<String>,
    /// Path of the ffmpeg binary [default: ffmpeg on PATH].
    #[arg(long, value_name = "PATH")]
    pub ffmpeg: Option<PathBuf>,
    /// Replace existing output files.
    #[arg(long)]
    pub overwrite: bool,
}

fn parse_f32(s: &str) -> Result<f32, String> {
    let v: f32 = s.parse().map_err(|_| format!("'{s}' is not a number"))?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("'{s}' is not a finite number"))
    }
}

fn non_negative(s: &str) -> Result<f32, String> {
    let v = parse_f32(s)?;
    if v >= 0.0 {
        Ok(v)
    } else {
        Err(format!("must be 0 or greater, got {v}"))
    }
}

fn duration(s: &str) -> Result<f32, String> {
    let v = parse_f32(s)?;
    if v > 0.0 && v <= MAX_SECONDS {
        Ok(v)
    } else {
        Err(format!(
            "must be greater than 0 and at most {MAX_SECONDS} seconds, got {v}"
        ))
    }
}

fn hold(s: &str) -> Result<f32, String> {
    let v = parse_f32(s)?;
    if (0.0..=MAX_SECONDS).contains(&v) {
        Ok(v)
    } else {
        Err(format!(
            "must be between 0 and {MAX_SECONDS} seconds, got {v}"
        ))
    }
}

fn stagger(s: &str) -> Result<f32, String> {
    let v = parse_f32(s)?;
    if (0.0..=MAX_STAGGER).contains(&v) {
        Ok(v)
    } else {
        Err(format!("must be between 0 and {MAX_STAGGER}, got {v}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn command_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
