// SPDX-License-Identifier: GPL-3.0-or-later
//! The `everyone` command-line tool.

mod cli;
mod ui;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use anyhow::{Context, Result};
use clap::error::ErrorKind;
use clap::{CommandFactory, Parser};

use cli::{AssignmentArgs, Cli, Command, ExportArgs, MotionArgs, PrepareArgs};
use everyone::assign::{self, AssignOptions};
use everyone::export::{
    self, FfmpegSettings, FfmpegSink, Format, FrameSink, NullSink, PngSequenceSink,
};
use everyone::mapping::Mapping;
use everyone::motion::{MotionOptions, MotionParams, MotionStyle, Particles};
use everyone::prepare::{self, Size};
use everyone::render::{self, Renderer};
use everyone::swarm;
use everyone::timeline::{Timeline, TimelineOptions};
use ui::Ui;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let ui = Ui::new(cli.quiet, cli.verbose);
    let result = match cli.command {
        Command::Morph(args) => morph(&ui, args),
        Command::Assign(args) => assign_command(&ui, args),
        Command::Render(args) => render_command(&ui, args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

/// Stops with a usage error (exit code 2) in clap's format.
fn usage_error(kind: ErrorKind, message: impl std::fmt::Display) -> ! {
    Cli::command().error(kind, message).exit()
}

/// Export decisions that are checked before any expensive work starts.
struct ExportPlan {
    format: Format,
    output: PathBuf,
    ffmpeg: Option<(FfmpegSettings, String)>,
}

impl ExportPlan {
    fn new(ui: &Ui, args: &ExportArgs, size: Size, fps: u32) -> Result<Self> {
        let format = export::detect_format(args.output.as_deref(), args.format)
            .unwrap_or_else(|err| usage_error(ErrorKind::InvalidValue, err));
        let output = match (&args.output, format) {
            (Some(path), _) => path.clone(),
            (None, Format::Null) => PathBuf::new(),
            (None, _) => usage_error(
                ErrorKind::MissingRequiredArgument,
                "--output <PATH> is required unless --format null is given",
            ),
        };
        if format.needs_even_size() && (size.width % 2 == 1 || size.height % 2 == 1) {
            usage_error(ErrorKind::InvalidValue, export::ExportError::OddSize(size));
        }
        export::check_output(&output, format, args.overwrite)?;

        let ffmpeg = if format.needs_ffmpeg() {
            let binary = export::find_ffmpeg(args.ffmpeg.as_deref())?;
            ui.debug(&format!("ffmpeg: {}", binary.display()));
            let available = export::list_encoders(&binary)?;
            let encoder = export::choose_encoder(format, &available, args.encoder.as_deref())?;
            let settings = FfmpegSettings {
                ffmpeg: binary,
                encoder: args.encoder.clone(),
                crf: args.crf,
                fps,
                size,
            };
            Some((settings, encoder))
        } else {
            None
        };
        Ok(Self {
            format,
            output,
            ffmpeg,
        })
    }

    fn sink(&self, ui: &Ui, size: Size) -> Result<Box<dyn FrameSink>> {
        Ok(match (self.format, &self.ffmpeg) {
            (Format::Null, _) => Box::new(NullSink),
            (Format::Png, _) => Box::new(PngSequenceSink::new(&self.output, size)?),
            (format, Some((settings, encoder))) => Box::new(FfmpegSink::spawn(
                format,
                encoder,
                settings,
                &self.output,
                |cmd| ui.debug(&format!("running {cmd}")),
            )?),
            (_, None) => unreachable!("ffmpeg settings exist for ffmpeg formats"),
        })
    }
}

fn check_file_output(path: Option<&Path>, overwrite: bool) -> Result<()> {
    if let Some(path) = path
        && path.exists()
        && !overwrite
    {
        anyhow::bail!(export::ExportError::Exists(path.to_path_buf()));
    }
    Ok(())
}

fn timeline_options(args: &MotionArgs) -> TimelineOptions {
    TimelineOptions {
        duration: args.duration,
        fps: args.fps,
        hold_start: args.hold_start,
        hold_end: args.hold_end,
        reverse: args.reverse,
        boomerang: args.boomerang,
    }
}

fn motion_options(args: &MotionArgs, seed: u64) -> MotionOptions {
    MotionOptions {
        easing: args.easing,
        stagger: args.stagger,
        pattern: args.stagger_pattern,
        swirl: args.swirl,
        seed,
    }
}

fn assign_options(args: &AssignmentArgs) -> AssignOptions {
    AssignOptions {
        proximity: args.proximity,
        iterations: args.iterations,
        seed: args.seed,
    }
}

/// Loads both images at the cell grid and computes the mapping.
fn compute_mapping(
    ui: &Ui,
    source: &Path,
    reference: &Path,
    prepare_args: &PrepareArgs,
    assign_args: &AssignmentArgs,
) -> Result<Mapping> {
    let started = Instant::now();
    let spinner = ui.spinner("Loading images");
    let grid = prepare_args.size.cell_grid(prepare_args.cells);
    if grid != prepare_args.size {
        ui.debug(&format!("cell grid: {grid}"));
    }
    let load =
        |path: &Path| prepare::prepare(path, grid, prepare_args.fit, prepare_args.background);
    let (source_img, reference_img) = rayon::join(|| load(source), || load(reference));
    let (source_img, reference_img) = (source_img?, reference_img?);
    spinner.finish_and_clear();
    ui.debug(&format!("loaded images in {:.2?}", started.elapsed()));

    let started = Instant::now();
    let options = assign_options(assign_args);
    let bar = ui.bar("Assigning pixels", u64::from(options.iterations));
    let assignment = assign::assign(&source_img, &reference_img, &options, |i| {
        bar.set_position(u64::from(i))
    });
    bar.finish_and_clear();
    ui.debug(&format!(
        "assigned {} cells in {:.2?}, mean travel {:.1} cells",
        assignment.0.len(),
        started.elapsed(),
        assignment.mean_travel(source_img.width())
    ));
    Ok(Mapping::new(source_img, assignment))
}

fn write_side_outputs(
    ui: &Ui,
    mapping: &Mapping,
    size: Size,
    still: Option<&Path>,
    save_mapping: Option<&Path>,
) -> Result<()> {
    if let Some(path) = still {
        prepare::upscale_cells(&mapping.still_image(), size)
            .save(path)
            .with_context(|| format!("cannot write still image '{}'", path.display()))?;
        ui.info(&format!("Wrote {}", path.display()));
    }
    if let Some(path) = save_mapping {
        mapping.save(path)?;
        ui.info(&format!("Wrote {}", path.display()));
    }
    Ok(())
}

/// Renders the timeline of a mapping at the output size and writes it with the planned
/// export.
fn animate(
    ui: &Ui,
    mapping: &Mapping,
    size: Size,
    motion: &MotionArgs,
    seed: u64,
    plan: &ExportPlan,
) -> Result<()> {
    let started = Instant::now();
    let options = motion_options(motion, seed);
    let particles = Particles::new(mapping, &options, size);
    let params = MotionParams::new(&options, size);
    let timeline = Timeline::new(&timeline_options(motion));

    let trajectory = match motion.style {
        MotionStyle::Flow => None,
        MotionStyle::Swarm => {
            let sim_started = Instant::now();
            let bar = ui.bar("Simulating swarm", u64::from(timeline.motion_frames));
            let trajectory = swarm::simulate(&particles, timeline.motion_frames, seed, |f| {
                bar.set_position(u64::from(f))
            })?;
            bar.finish_and_clear();
            ui.debug(&format!(
                "simulated {} cells with {} substeps per step in {:.2?}",
                particles.len(),
                swarm::substeps(particles.grid),
                sim_started.elapsed()
            ));
            Some(trajectory)
        }
    };

    let mut renderer = render::create(motion.backend, particles, params, |msg| ui.notice(msg))?;
    ui.debug(&format!("renderer: {}", renderer.description()));
    let sink = plan.sink(ui, size)?;
    let bar = ui.bar("Rendering frames", timeline.len() as u64);
    let renderer: &mut dyn Renderer = renderer.as_mut();
    let render = |frame: u32, out: &mut [u8]| match &trajectory {
        Some(trajectory) => renderer.render_positions(trajectory.positions(frame), out),
        None => renderer.render(timeline.time(frame), out),
    };
    everyone::pipeline::run(render, &timeline, size.len() * 4, sink, |done| {
        bar.set_position(done as u64)
    })?;
    bar.finish_and_clear();
    let target = match plan.format {
        Format::Null => "nothing (null format)".to_string(),
        _ => plan.output.display().to_string(),
    };
    ui.info(&format!(
        "Wrote {target}: {} frames at {} fps, {} in {:.1} s",
        timeline.len(),
        motion.fps,
        size,
        started.elapsed().as_secs_f32()
    ));
    Ok(())
}

fn morph(ui: &Ui, args: cli::MorphArgs) -> Result<()> {
    let plan = ExportPlan::new(ui, &args.export, args.prepare.size, args.motion.fps)?;
    check_file_output(args.still.as_deref(), args.export.overwrite)?;
    check_file_output(args.save_mapping.as_deref(), args.export.overwrite)?;
    let mapping = compute_mapping(
        ui,
        &args.source,
        &args.reference,
        &args.prepare,
        &args.assign,
    )?;
    write_side_outputs(
        ui,
        &mapping,
        args.prepare.size,
        args.still.as_deref(),
        args.save_mapping.as_deref(),
    )?;
    animate(
        ui,
        &mapping,
        args.prepare.size,
        &args.motion,
        args.assign.seed,
        &plan,
    )
}

fn assign_command(ui: &Ui, args: cli::AssignArgs) -> Result<()> {
    check_file_output(args.outputs.still.as_deref(), args.overwrite)?;
    check_file_output(args.outputs.save_mapping.as_deref(), args.overwrite)?;
    let mapping = compute_mapping(
        ui,
        &args.source,
        &args.reference,
        &args.prepare,
        &args.assign,
    )?;
    write_side_outputs(
        ui,
        &mapping,
        args.prepare.size,
        args.outputs.still.as_deref(),
        args.outputs.save_mapping.as_deref(),
    )
}

fn render_command(ui: &Ui, args: cli::RenderArgs) -> Result<()> {
    let mapping = Mapping::load(&args.mapping)?;
    let size = args.size.unwrap_or(mapping.size);
    if size.width < mapping.size.width || size.height < mapping.size.height {
        usage_error(
            ErrorKind::InvalidValue,
            format!(
                "--size {size} is smaller than the cell grid {} of the mapping",
                mapping.size
            ),
        );
    }
    let plan = ExportPlan::new(ui, &args.export, size, args.motion.fps)?;
    animate(ui, &mapping, size, &args.motion, args.seed, &plan)
}
