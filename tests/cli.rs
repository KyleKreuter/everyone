// SPDX-License-Identifier: GPL-3.0-or-later
//! End-to-end tests of the `everyone` binary on generated images.

use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;

use assert_cmd::Command;
use image::{Rgb, RgbImage};
use predicates::prelude::*;
use tempfile::TempDir;

const W: u32 = 64;
const H: u32 = 36;

struct Fixture {
    dir: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let source = RgbImage::from_fn(W, H, |x, y| {
            Rgb([(x * 4) as u8, (y * 7) as u8, ((x * y) % 256) as u8])
        });
        let reference = RgbImage::from_fn(W, H, |x, y| {
            let d = ((x as i32 - 32).pow(2) + (y as i32 - 18).pow(2)) as u32;
            Rgb([(d % 256) as u8, 255 - (x * 4) as u8, (y * 5) as u8])
        });
        source.save(dir.path().join("source.png")).unwrap();
        reference.save(dir.path().join("reference.png")).unwrap();
        Self { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn arg(&self, name: &str) -> String {
        self.path(name).to_string_lossy().into_owned()
    }

    /// `everyone <subcommand> source.png reference.png` with a small, fast setup.
    fn cmd(&self, subcommand: &str) -> Command {
        let mut cmd = Command::cargo_bin("everyone").unwrap();
        cmd.arg(subcommand);
        if subcommand != "render" {
            cmd.args([self.arg("source.png"), self.arg("reference.png")]);
            cmd.args(["--size", &format!("{W}x{H}"), "--iterations", "16"]);
        }
        cmd
    }
}

fn short_animation() -> [&'static str; 10] {
    [
        "--duration",
        "0.5",
        "--fps",
        "10",
        "--hold-start",
        "0",
        "--hold-end",
        "0",
        "--backend",
        "cpu",
    ]
}

fn frame_count(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("frame_")
        })
        .count()
}

fn rgb(path: &Path) -> RgbImage {
    image::open(path).unwrap().to_rgb8()
}

fn ffmpeg_available() -> bool {
    StdCommand::new("ffmpeg").arg("-version").output().is_ok()
        && StdCommand::new("ffprobe").arg("-version").output().is_ok()
}

#[test]
fn version_and_help() {
    Command::cargo_bin("everyone")
        .unwrap()
        .arg("--version")
        .assert()
        .success()
        .stdout(format!("everyone {}\n", env!("CARGO_PKG_VERSION")));

    let help = Command::cargo_bin("everyone")
        .unwrap()
        .args(["morph", "--help"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let help = String::from_utf8(help).unwrap();
    for expected in [
        "--size <WxH>",
        "[default: 1920x1080]",
        "[default: cover]",
        "[default: #000000]",
        "[default: 0.3]",
        "[default: 64]",
        "[default: 4]",
        "[default: 60]",
        "[default: ease-in-out]",
        "[default: 0.5]",
        "[default: random]",
        "[default: 32]",
        "[default: auto]",
        "[default: 18]",
        "--reverse",
        "--boomerang",
        "--overwrite",
        "--still <PATH>",
        "--save-mapping <PATH>",
        "--encoder <NAME>",
        "--ffmpeg <PATH>",
        "--format <FORMAT>",
        "--cells <N>",
        "[default: flow]",
    ] {
        assert!(help.contains(expected), "help lacks {expected}:\n{help}");
    }
}

#[test]
fn usage_errors_exit_with_code_2() {
    let f = Fixture::new();
    Command::cargo_bin("everyone")
        .unwrap()
        .args(["morph", "--does-not-exist"])
        .assert()
        .code(2);
    f.cmd("assign").assert().code(2).stderr(
        predicate::str::contains("--still").and(predicate::str::contains("--save-mapping")),
    );
    Command::cargo_bin("everyone")
        .unwrap()
        .args(["assign", &f.arg("source.png"), &f.arg("reference.png")])
        .args(["--still", "x.png", "--size", "7680x4320"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("3840x2160"));
    for (args, needle) in [
        (vec!["--still", "x.png", "--iterations", "0"], "1..=1024"),
        (vec!["--still", "x.png", "--proximity", "-1"], "--proximity"),
    ] {
        // The fixture already passes --iterations, so build the command by hand.
        Command::cargo_bin("everyone")
            .unwrap()
            .args(["assign", &f.arg("source.png"), &f.arg("reference.png")])
            .args(&args)
            .assert()
            .code(2)
            .stderr(predicate::str::contains(needle));
    }
    for (args, needle) in [
        (vec!["--duration", "0"], "--duration"),
        (vec!["--duration", "601"], "--duration"),
        (vec!["--fps", "0"], "--fps"),
        (vec!["--fps", "241"], "--fps"),
        (vec!["--stagger", "0.95"], "--stagger"),
    ] {
        f.cmd("morph")
            .args(["-o", "out.mp4"])
            .args(&args)
            .assert()
            .code(2)
            .stderr(predicate::str::contains(needle));
    }
    f.cmd("morph")
        .args(["-o", &f.arg("transition.avi")])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(".mp4").and(predicate::str::contains(".gif")));
    Command::cargo_bin("everyone")
        .unwrap()
        .args(["morph", &f.arg("source.png"), &f.arg("reference.png")])
        .args(["--size", "65x36", "-o", &f.arg("odd.mp4")])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("even width and height"));
}

#[test]
fn runtime_errors_exit_with_code_1_and_name_the_file() {
    let f = Fixture::new();
    Command::cargo_bin("everyone")
        .unwrap()
        .args(["assign", &f.arg("missing.png"), &f.arg("reference.png")])
        .args(["--still", &f.arg("x.png")])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("missing.png"));
}

#[test]
fn assign_writes_still_image_only() {
    let f = Fixture::new();
    f.cmd("assign")
        .args(["--still", &f.arg("still.png"), "--quiet"])
        .assert()
        .success()
        .stderr(predicate::str::is_empty());
    let still = rgb(&f.path("still.png"));
    assert_eq!(still.dimensions(), (W, H));
    let mut a: Vec<_> = still.pixels().map(|p| p.0).collect();
    let mut b: Vec<_> = rgb(&f.path("source.png")).pixels().map(|p| p.0).collect();
    a.sort_unstable();
    b.sort_unstable();
    assert_eq!(a, b, "the still image must use exactly the source colours");
}

#[test]
fn png_sequence_starts_at_source_and_ends_at_still() {
    let f = Fixture::new();
    let frames = f.path("frames");
    f.cmd("morph")
        .args(["-o", &format!("{}/", frames.display())])
        .args(["--still", &f.arg("still.png")])
        .args(short_animation())
        .assert()
        .success();
    assert_eq!(frame_count(&frames), 5);
    assert_eq!(
        rgb(&frames.join("frame_000000.png")),
        rgb(&f.path("source.png"))
    );
    assert_eq!(
        rgb(&frames.join("frame_000004.png")),
        rgb(&f.path("still.png"))
    );
}

#[test]
fn cells_and_swarm_motion() {
    let f = Fixture::new();
    let frames = f.path("swarm");
    f.cmd("morph")
        .args(["-o", &format!("{}/", frames.display())])
        .args(["--still", &f.arg("still.png")])
        .args(["--save-mapping", &f.arg("m.evm")])
        .args(["--cells", "16", "--motion", "swarm"])
        .args(short_animation())
        .assert()
        .success();
    assert_eq!(frame_count(&frames), 5);
    let first = rgb(&frames.join("frame_000000.png"));
    let last = rgb(&frames.join("frame_000004.png"));
    assert_eq!(first.dimensions(), (W, H));
    assert_eq!(last, rgb(&f.path("still.png")));
    // A 16x9 grid enlarged by 4 shows blocks of 4x4 equal pixels.
    for (x, y, p) in first.enumerate_pixels() {
        assert_eq!(p, first.get_pixel(x / 4 * 4, y / 4 * 4));
    }

    // The mapping holds the cell grid; render enlarges it to --size.
    let big = f.path("big");
    f.cmd("render")
        .arg(f.arg("m.evm"))
        .args(["-o", &format!("{}/", big.display()), "--size", "128x72"])
        .args(short_animation())
        .assert()
        .success();
    assert_eq!(rgb(&big.join("frame_000000.png")).dimensions(), (128, 72));
    f.cmd("render")
        .arg(f.arg("m.evm"))
        .args(["--format", "null", "--size", "8x8"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cell grid 16x9"));
}

#[test]
fn render_reuses_a_mapping_without_the_input_images() {
    let f = Fixture::new();
    f.cmd("assign")
        .args([
            "--save-mapping",
            &f.arg("m.evm"),
            "--still",
            &f.arg("still.png"),
        ])
        .assert()
        .success();
    std::fs::remove_file(f.path("source.png")).unwrap();
    std::fs::remove_file(f.path("reference.png")).unwrap();

    let frames = f.path("reverse");
    f.cmd("render")
        .arg(f.arg("m.evm"))
        .args([
            "-o",
            &format!("{}/", frames.display()),
            "--reverse",
            "--boomerang",
        ])
        .args(short_animation())
        .assert()
        .success();
    // 5 motion frames, then 4 frames back.
    assert_eq!(frame_count(&frames), 9);
    let first = rgb(&frames.join("frame_000000.png"));
    assert_eq!(first, rgb(&f.path("still.png")));
    assert_eq!(rgb(&frames.join("frame_000008.png")), first);
}

#[test]
fn null_format_writes_nothing() {
    let f = Fixture::new();
    f.cmd("morph")
        .args(["--format", "null"])
        .args(short_animation())
        .assert()
        .success()
        .stderr(predicate::str::contains("5 frames"));
}

#[test]
fn existing_outputs_are_protected() {
    let f = Fixture::new();
    let out = f.path("out.mp4");
    std::fs::write(&out, b"keep me").unwrap();
    f.cmd("morph")
        .args(["-o", &f.arg("out.mp4")])
        .args(short_animation())
        .assert()
        .code(1)
        .stderr(predicate::str::contains("already exists"));
    assert_eq!(std::fs::read(&out).unwrap(), b"keep me");
}

#[test]
fn missing_ffmpeg_is_reported_before_rendering() {
    let f = Fixture::new();
    f.cmd("morph")
        .args([
            "-o",
            &f.arg("out.mp4"),
            "--ffmpeg",
            &f.arg("no-such-ffmpeg"),
        ])
        .args(short_animation())
        .assert()
        .code(1)
        .stderr(
            predicate::str::contains("ffmpeg is required")
                .and(predicate::str::contains("PNG sequence")),
        );
    assert!(!f.path("out.mp4").exists());
}

#[test]
fn mp4_and_gif_through_ffmpeg() {
    if !ffmpeg_available() {
        eprintln!("skipping: ffmpeg or ffprobe not found");
        return;
    }
    let f = Fixture::new();
    f.cmd("morph")
        .args(["-o", &f.arg("out.mp4")])
        .args(short_animation())
        .assert()
        .success();
    let probe = StdCommand::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-count_frames"])
        .args([
            "-show_entries",
            "stream=codec_name,pix_fmt,r_frame_rate,nb_read_frames",
        ])
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(f.path("out.mp4"))
        .output()
        .unwrap();
    let probe = String::from_utf8_lossy(&probe.stdout);
    for expected in [
        "codec_name=h264",
        "pix_fmt=yuv420p",
        "r_frame_rate=10/1",
        "nb_read_frames=5",
    ] {
        assert!(probe.contains(expected), "{expected} missing in:\n{probe}");
    }

    f.cmd("morph")
        .args(["-o", &f.arg("out.gif")])
        .args(short_animation())
        .assert()
        .success();
    let gif = std::fs::read(f.path("out.gif")).unwrap();
    assert!(gif.starts_with(b"GIF89a"));
    assert!(
        gif.windows(11).any(|w| w == b"NETSCAPE2.0"),
        "the GIF must contain a loop extension"
    );
}

#[test]
fn ffmpeg_failures_leave_no_output() {
    if !ffmpeg_available() {
        eprintln!("skipping: ffmpeg not found");
        return;
    }
    let f = Fixture::new();
    f.cmd("morph")
        .args(["-o", &f.arg("out.mp4"), "--encoder", "no_such_encoder"])
        .args(short_animation())
        .assert()
        .code(1)
        .stderr(predicate::str::contains("ffmpeg failed"));
    let leftovers: Vec<_> = std::fs::read_dir(f.dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("out.mp4"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}
