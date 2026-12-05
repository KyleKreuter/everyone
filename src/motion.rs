// SPDX-License-Identifier: GPL-3.0-or-later
//! Where every pixel is at a given time of the transition.
//!
//! The functions in this module are the reference implementation of the motion.
//! `src/render/shaders/render.wgsl` mirrors them line by line; a change here needs the
//! same change there.

use rayon::prelude::*;

use crate::mapping::Mapping;
use crate::prepare::Size;
use crate::rng::hash_unit;

/// Easing curve of each pixel's progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Easing {
    /// Constant speed.
    Linear,
    /// Slow start and slow end (cubic).
    #[default]
    EaseInOut,
    /// Fast start and slow end (cubic).
    EaseOut,
}

impl Easing {
    /// Numeric code used by the GPU shader.
    pub fn code(self) -> u32 {
        match self {
            Self::Linear => 0,
            Self::EaseInOut => 1,
            Self::EaseOut => 2,
        }
    }
}

/// How the cells move from their source to their assigned places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum MotionStyle {
    /// Every cell follows its own smooth path, shaped by easing, stagger and swirl.
    #[default]
    Flow,
    /// The cells move as a crowd that pushes and flows around itself (simulated).
    Swarm,
}

/// How the start delay of each pixel is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum StaggerPattern {
    /// Pseudo-random delay from the seed and the pixel index.
    #[default]
    Random,
    /// Pixels near the centre of the source start first.
    Radial,
    /// Pixels on the left of the source start first.
    Sweep,
}

/// Options of the motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionOptions {
    /// Easing curve.
    pub easing: Easing,
    /// Fraction of the timeline over which start times are spread, 0 to [`MAX_STAGGER`].
    pub stagger: f32,
    /// How start delays are chosen.
    pub pattern: StaggerPattern,
    /// Largest sideways offset of a path in output pixels.
    pub swirl: f32,
    /// Seed of random delays and of the noise field.
    pub seed: u64,
}

/// Largest stagger.
pub const MAX_STAGGER: f32 = 0.9;

/// Ratio between the swirl amplitude and the raw curl-noise vector.
const SWIRL_NORM: f32 = 0.5;

impl Default for MotionOptions {
    fn default() -> Self {
        Self {
            easing: Easing::EaseInOut,
            stagger: 0.5,
            pattern: StaggerPattern::Random,
            swirl: 32.0,
            seed: 0,
        }
    }
}

/// Parameters of the position function that are the same for all pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionParams {
    /// Easing code, see [`Easing::code`].
    pub easing: u32,
    /// Stagger, 0 to [`MAX_STAGGER`].
    pub stagger: f32,
    /// Swirl amplitude in pixels, already multiplied by the noise normalisation.
    pub swirl: f32,
    /// Noise cells per output pixel.
    pub inv_noise_scale: f32,
    /// Seed of the noise field.
    pub noise_seed: u32,
}

impl MotionParams {
    /// Derives the parameters for an output size.
    pub fn new(options: &MotionOptions, size: Size) -> Self {
        let noise_scale = size.width.max(size.height) as f32 / 6.0;
        Self {
            easing: options.easing.code(),
            stagger: options.stagger.clamp(0.0, MAX_STAGGER),
            swirl: options.swirl.max(0.0) * SWIRL_NORM,
            inv_noise_scale: 1.0 / noise_scale,
            noise_seed: (options.seed as u32) ^ ((options.seed >> 32) as u32) ^ 0x5EED_0F5E,
        }
    }

    /// Position of one pixel at normalised time `t`.
    pub fn position(&self, start: [f32; 2], end: [f32; 2], delay: f32, t: f32) -> [f32; 2] {
        let u = ((t - delay * self.stagger) / (1.0 - self.stagger)).clamp(0.0, 1.0);
        let e = ease(self.easing, u);
        let bx = start[0] + (end[0] - start[0]) * e;
        let by = start[1] + (end[1] - start[1]) * e;
        let w = 4.0 * e * (1.0 - e) * self.swirl;
        let c = curl(
            bx * self.inv_noise_scale,
            by * self.inv_noise_scale,
            self.noise_seed,
        );
        [bx + c[0] * w, by + c[1] * w]
    }
}

/// Applies an easing curve to a progress value in `[0, 1]`.
pub fn ease(code: u32, u: f32) -> f32 {
    match code {
        1 => {
            if u < 0.5 {
                4.0 * u * u * u
            } else {
                let v = 2.0 - 2.0 * u;
                1.0 - v * v * v * 0.5
            }
        }
        2 => {
            let v = 1.0 - u;
            1.0 - v * v * v
        }
        _ => u,
    }
}

/// PCG hash of a 32-bit value (O'Neill, "PCG: A Family of Simple Fast Space-Efficient
/// Statistically Good Algorithms for Random Number Generation", 2014).
pub fn pcg(v: u32) -> u32 {
    let state = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

/// Value of the noise lattice at an integer point, in `[-1, 1)`.
fn lattice(ix: i32, iy: i32, seed: u32) -> f32 {
    let h =
        pcg((ix as u32).wrapping_mul(0x8DA6_B343)
            ^ pcg((iy as u32).wrapping_mul(0xD816_3841) ^ seed));
    (h >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0
}

/// Curl of a 2D value-noise potential at a point given in noise cells.
pub fn curl(x: f32, y: f32, seed: u32) -> [f32; 2] {
    let fx0 = x.floor();
    let fy0 = y.floor();
    let ix = fx0 as i32;
    let iy = fy0 as i32;
    let fx = x - fx0;
    let fy = y - fy0;
    let a = lattice(ix, iy, seed);
    let b = lattice(ix + 1, iy, seed);
    let c = lattice(ix, iy + 1, seed);
    let d = lattice(ix + 1, iy + 1, seed);
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let dsx = 6.0 * fx * (1.0 - fx);
    let dsy = 6.0 * fy * (1.0 - fy);
    let k = a - b - c + d;
    let dvdx = dsx * ((b - a) + k * sy);
    let dvdy = dsy * ((c - a) + k * sx);
    [dvdy, -dvdx]
}

/// Per-cell data of the motion. Index `i` is source cell `i`.
///
/// Positions are in output pixels. With one cell per pixel, a cell is a pixel.
#[derive(Clone, Debug)]
pub struct Particles {
    /// Output size.
    pub size: Size,
    /// Size of the cell grid of the mapping.
    pub grid: Size,
    /// Centre of the source position.
    pub start: Vec<[f32; 2]>,
    /// Centre of the assigned position.
    pub end: Vec<[f32; 2]>,
    /// Delay value in `[0, 1]`.
    pub delay: Vec<f32>,
    /// Colour as little-endian RGBA8 (`r | g << 8 | b << 16 | 255 << 24`).
    pub color: Vec<u32>,
}

/// Centre of pixel `index` in an image of the given width.
pub fn pixel_center(index: usize, width: u32) -> [f32; 2] {
    let w = width as usize;
    [(index % w) as f32 + 0.5, (index / w) as f32 + 0.5]
}

/// Output pixels per cell along x and y.
pub fn cell_scale(grid: Size, size: Size) -> [f32; 2] {
    [
        size.width as f32 / grid.width as f32,
        size.height as f32 / grid.height as f32,
    ]
}

/// Centre of cell `index` of `grid`, in output pixels.
pub fn cell_center(index: usize, grid: Size, scale: [f32; 2]) -> [f32; 2] {
    let [x, y] = pixel_center(index, grid.width);
    if scale == [1.0, 1.0] {
        [x, y]
    } else {
        [x * scale[0], y * scale[1]]
    }
}

impl Particles {
    /// Builds the particles of a mapping rendered at the output size `size`.
    pub fn new(mapping: &Mapping, options: &MotionOptions, size: Size) -> Self {
        let grid = mapping.size;
        let scale = cell_scale(grid, size);
        let n = grid.len();
        let start: Vec<[f32; 2]> = (0..n)
            .into_par_iter()
            .map(|i| cell_center(i, grid, scale))
            .collect();
        let mut end = vec![[0.0f32; 2]; n];
        for (t, &s) in mapping.assignment.0.iter().enumerate() {
            end[s as usize] = cell_center(t, grid, scale);
        }
        let (w, h) = (size.width as f32, size.height as f32);
        let max_radius = (w * w + h * h).sqrt() * 0.5;
        let delay = (0..n)
            .into_par_iter()
            .map(|i| match options.pattern {
                StaggerPattern::Random => hash_unit(options.seed, i as u64),
                StaggerPattern::Radial => {
                    let [x, y] = start[i];
                    let (dx, dy) = (x - w * 0.5, y - h * 0.5);
                    ((dx * dx + dy * dy).sqrt() / max_radius).min(1.0)
                }
                StaggerPattern::Sweep => (i % grid.width as usize) as f32 / (grid.width - 1) as f32,
            })
            .collect();
        let color = mapping
            .source
            .as_raw()
            .par_chunks_exact(3)
            .map(|p| u32::from_le_bytes([p[0], p[1], p[2], 255]))
            .collect();
        Self {
            size,
            grid,
            start,
            end,
            delay,
            color,
        }
    }

    /// Number of particles.
    pub fn len(&self) -> usize {
        self.start.len()
    }

    /// Returns `true` if there are no particles.
    pub fn is_empty(&self) -> bool {
        self.start.is_empty()
    }

    /// Positions of all particles at time `t`.
    pub fn positions(&self, params: &MotionParams, t: f32, out: &mut Vec<[f32; 2]>) {
        (0..self.len())
            .into_par_iter()
            .map(|i| params.position(self.start[i], self.end[i], self.delay[i], t))
            .collect_into_vec(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assign::Assignment;
    use image::{Rgb, RgbImage};

    fn mapping(w: u32, h: u32) -> Mapping {
        let n = w * h;
        let source = RgbImage::from_fn(w, h, |x, y| Rgb([x as u8, y as u8, 0]));
        // Reverse order: every pixel moves to the point-mirrored position.
        Mapping::new(source, Assignment((0..n).rev().collect()))
    }

    fn all_options() -> Vec<MotionOptions> {
        let mut out = Vec::new();
        for easing in [Easing::Linear, Easing::EaseInOut, Easing::EaseOut] {
            for pattern in [
                StaggerPattern::Random,
                StaggerPattern::Radial,
                StaggerPattern::Sweep,
            ] {
                for stagger in [0.0, 0.5, 0.9] {
                    for swirl in [0.0, 32.0, 500.0] {
                        out.push(MotionOptions {
                            easing,
                            stagger,
                            pattern,
                            swirl,
                            seed: 3,
                        });
                    }
                }
            }
        }
        out
    }

    #[test]
    fn endpoints_are_exact() {
        let m = mapping(16, 9);
        for options in all_options() {
            let particles = Particles::new(&m, &options, m.size);
            let params = MotionParams::new(&options, m.size);
            let mut pos = Vec::new();
            particles.positions(&params, 0.0, &mut pos);
            assert_eq!(pos, particles.start, "{options:?}");
            particles.positions(&params, 1.0, &mut pos);
            assert_eq!(pos, particles.end, "{options:?}");
        }
    }

    #[test]
    fn easing_curves_are_monotonic_with_fixed_ends() {
        for code in 0..3 {
            assert_eq!(ease(code, 0.0), 0.0);
            assert_eq!(ease(code, 1.0), 1.0);
            let mut prev = 0.0;
            for i in 0..=1000 {
                let v = ease(code, i as f32 / 1000.0);
                assert!(v >= prev, "easing {code} decreases at {i}");
                prev = v;
            }
        }
    }

    #[test]
    fn linear_midpoint() {
        let options = MotionOptions {
            easing: Easing::Linear,
            stagger: 0.0,
            swirl: 0.0,
            ..Default::default()
        };
        let params = MotionParams::new(&options, Size::default());
        assert_eq!(
            params.position([0.5, 0.5], [10.5, 20.5], 0.7, 0.5),
            [5.5, 10.5]
        );
    }

    #[test]
    fn pixel_waits_for_its_delay() {
        let options = MotionOptions {
            stagger: 0.5,
            ..Default::default()
        };
        let params = MotionParams::new(&options, Size::default());
        assert_eq!(
            params.position([3.5, 4.5], [900.5, 700.5], 1.0, 0.49),
            [3.5, 4.5]
        );
    }

    #[test]
    fn sweep_starts_on_the_left() {
        let m = mapping(16, 9);
        let options = MotionOptions {
            pattern: StaggerPattern::Sweep,
            stagger: 0.5,
            ..Default::default()
        };
        let particles = Particles::new(&m, &options, m.size);
        let params = MotionParams::new(&options, m.size);
        let mut pos = Vec::new();
        particles.positions(&params, 0.1, &mut pos);
        for (i, p) in pos.iter().enumerate() {
            let x = i % 16;
            if x == 0 && particles.start[i] != particles.end[i] {
                assert_ne!(*p, particles.start[i], "left pixel {i} has not moved");
            }
            if x == 15 {
                assert_eq!(*p, particles.start[i], "right pixel {i} moved");
            }
        }
    }

    #[test]
    fn no_swirl_gives_straight_paths_and_swirl_bends_them() {
        let m = mapping(64, 36);
        let straight = MotionOptions {
            swirl: 0.0,
            stagger: 0.0,
            ..Default::default()
        };
        let bent = MotionOptions {
            swirl: 32.0,
            stagger: 0.0,
            ..Default::default()
        };
        let particles = Particles::new(&m, &straight, m.size);
        let mut pos = Vec::new();

        particles.positions(&MotionParams::new(&straight, m.size), 0.5, &mut pos);
        for (i, p) in pos.iter().enumerate() {
            assert!(distance_to_line(*p, particles.start[i], particles.end[i]) < 1e-3);
        }

        particles.positions(&MotionParams::new(&bent, m.size), 0.5, &mut pos);
        let moving: Vec<usize> = (0..particles.len())
            .filter(|&i| particles.start[i] != particles.end[i])
            .collect();
        let off = moving
            .iter()
            .filter(|&&i| distance_to_line(pos[i], particles.start[i], particles.end[i]) > 1.0)
            .count();
        assert!(off * 2 >= moving.len(), "{off} of {}", moving.len());
    }

    fn distance_to_line(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        if len == 0.0 {
            return ((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2)).sqrt();
        }
        ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / len
    }

    #[test]
    fn delays_are_in_range_and_reproducible() {
        let m = mapping(16, 9);
        for pattern in [
            StaggerPattern::Random,
            StaggerPattern::Radial,
            StaggerPattern::Sweep,
        ] {
            let options = MotionOptions {
                pattern,
                ..Default::default()
            };
            let a = Particles::new(&m, &options, m.size);
            let b = Particles::new(&m, &options, m.size);
            assert_eq!(a.delay, b.delay);
            assert!(
                a.delay.iter().all(|d| (0.0..=1.0).contains(d)),
                "{pattern:?}"
            );
        }
    }

    #[test]
    fn pcg_reference_values() {
        // Values of the reference PCG-RXS-M-XS 32-bit output function.
        assert_eq!(pcg(0), 129_708_002);
        assert_eq!(pcg(1), 2_831_084_092);
    }
}
