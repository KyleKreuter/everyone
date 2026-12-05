// SPDX-License-Identifier: GPL-3.0-or-later
//! The sequence of output frames: motion frames, holds, reverse and boomerang playback.

/// Options of the timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimelineOptions {
    /// Length of the motion in seconds, greater than 0 and at most [`MAX_SECONDS`].
    pub duration: f32,
    /// Frames per second, 1 to [`MAX_FPS`].
    pub fps: u32,
    /// Seconds to show the first frame before the motion.
    pub hold_start: f32,
    /// Seconds to show the last frame after the motion.
    pub hold_end: f32,
    /// Play from the rearranged image to the source image.
    pub reverse: bool,
    /// Append the motion played backwards so that the output can loop.
    pub boomerang: bool,
}

/// Largest motion duration and hold time in seconds.
pub const MAX_SECONDS: f32 = 600.0;

/// Largest frame rate.
pub const MAX_FPS: u32 = 240;

impl Default for TimelineOptions {
    fn default() -> Self {
        Self {
            duration: 4.0,
            fps: 60,
            hold_start: 0.5,
            hold_end: 0.5,
            reverse: false,
            boomerang: false,
        }
    }
}

/// The output frames, each referring to a motion frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timeline {
    /// Number of distinct motion frames.
    pub motion_frames: u32,
    /// For every output frame, the motion frame it shows.
    pub frames: Vec<u32>,
}

impl Timeline {
    /// Builds the timeline for the given options.
    pub fn new(options: &TimelineOptions) -> Self {
        let fps = options.fps as f32;
        let n = ((options.duration * fps).round() as u32).max(2);
        let hold = |seconds: f32| (seconds * fps).round() as usize;
        let last = n - 1;

        let mut frames = Vec::new();
        frames.extend(std::iter::repeat_n(0, hold(options.hold_start)));
        frames.extend(0..n);
        frames.extend(std::iter::repeat_n(last, hold(options.hold_end)));
        if options.boomerang {
            frames.extend((0..last).rev());
        }
        if options.reverse {
            for f in &mut frames {
                *f = last - *f;
            }
        }
        Self {
            motion_frames: n,
            frames,
        }
    }

    /// Normalised time of a motion frame, from 0 for the first to 1 for the last.
    pub fn time(&self, motion_frame: u32) -> f32 {
        if motion_frame + 1 >= self.motion_frames {
            1.0
        } else {
            motion_frame as f32 / (self.motion_frames - 1) as f32
        }
    }

    /// Number of output frames.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Returns `true` if the timeline has no frames.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_timeline_has_300_frames() {
        let t = Timeline::new(&TimelineOptions::default());
        assert_eq!(t.motion_frames, 240);
        assert_eq!(t.len(), 30 + 240 + 30);
        assert_eq!(t.time(0), 0.0);
        assert_eq!(t.time(239), 1.0);
        assert_eq!(t.frames[0], 0);
        assert_eq!(t.frames[30], 0);
        assert_eq!(t.frames[31], 1);
        assert_eq!(*t.frames.last().unwrap(), 239);
    }

    #[test]
    fn boomerang_returns_to_the_start() {
        let t = Timeline::new(&TimelineOptions {
            boomerang: true,
            ..Default::default()
        });
        assert_eq!(t.len(), 30 + 240 + 30 + 239);
        assert_eq!(t.frames.first(), t.frames.last());
        assert_eq!(t.frames[300], 238);
    }

    #[test]
    fn reverse_starts_at_the_end() {
        let t = Timeline::new(&TimelineOptions {
            reverse: true,
            ..Default::default()
        });
        assert_eq!(t.frames[0], 239);
        assert_eq!(*t.frames.last().unwrap(), 0);
    }

    #[test]
    fn reverse_boomerang_starts_and_ends_at_the_still_image() {
        let t = Timeline::new(&TimelineOptions {
            reverse: true,
            boomerang: true,
            ..Default::default()
        });
        assert_eq!(t.frames[0], 239);
        assert_eq!(*t.frames.last().unwrap(), 239);
    }

    #[test]
    fn very_short_motion_has_two_frames() {
        let t = Timeline::new(&TimelineOptions {
            duration: 0.001,
            fps: 1,
            hold_start: 0.0,
            hold_end: 0.0,
            ..Default::default()
        });
        assert_eq!(t.frames, [0, 1]);
    }
}
