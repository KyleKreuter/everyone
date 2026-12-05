// SPDX-License-Identifier: GPL-3.0-or-later
//! Progress bars and messages on standard error.

use std::time::Duration;

use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};

/// Output settings chosen with `--quiet` and `--verbose`.
pub struct Ui {
    quiet: bool,
    verbose: bool,
}

impl Ui {
    pub fn new(quiet: bool, verbose: bool) -> Self {
        Self { quiet, verbose }
    }

    /// A result line, such as a written file.
    pub fn info(&self, message: &str) {
        if !self.quiet {
            eprintln!("{message}");
        }
    }

    /// A notice about a decision the user did not make, such as a fallback.
    pub fn notice(&self, message: &str) {
        if !self.quiet {
            eprintln!("note: {message}");
        }
    }

    /// A diagnostic detail, printed only with `--verbose`.
    pub fn debug(&self, message: &str) {
        if self.verbose {
            eprintln!("debug: {message}");
        }
    }

    fn target(&self) -> ProgressDrawTarget {
        if self.quiet {
            ProgressDrawTarget::hidden()
        } else {
            ProgressDrawTarget::stderr()
        }
    }

    /// A progress bar with a known length.
    pub fn bar(&self, label: &'static str, len: u64) -> ProgressBar {
        let bar = ProgressBar::with_draw_target(Some(len), self.target());
        bar.set_style(
            ProgressStyle::with_template("{msg:18} [{bar:32}] {pos}/{len} ({eta})")
                .expect("valid template")
                .progress_chars("=> "),
        );
        bar.set_message(label);
        bar
    }

    /// A spinner for a step without measurable progress.
    pub fn spinner(&self, label: &'static str) -> ProgressBar {
        let spinner = ProgressBar::with_draw_target(None, self.target());
        spinner.set_style(ProgressStyle::with_template("{spinner} {msg}").expect("valid template"));
        spinner.set_message(label);
        spinner.enable_steady_tick(Duration::from_millis(100));
        spinner
    }
}
