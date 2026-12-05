// SPDX-License-Identifier: GPL-3.0-or-later
//! Swarm motion: a particle simulation of the cells.
//!
//! Every cell is pulled towards its assigned place with a force that grows with the
//! distance and with time, keeps a distance of about one cell from its neighbours and
//! aligns its velocity with theirs. Velocities are damped and capped. The cells move as
//! a crowd that squeezes past itself, instead of on independent paths.
//!
//! The model and its constants follow the morph simulation of obamify by Spu7Nix
//! (<https://github.com/Spu7Nix/obamify>, MIT licence). obamify simulates a grid of
//! 128 cells per side at 60 steps per second. This module works in cell units and runs
//! `ceil(cells / 128)` substeps per obamify step, so that larger grids keep the same
//! timing and look.
//!
//! The simulation is deterministic: every step reads only the state of the previous
//! step, and neighbours are visited in index order, so the result does not depend on the
//! number of threads.

use rayon::prelude::*;

use crate::motion::{Particles, cell_scale};
use crate::prepare::Size;
use crate::rng::mix64;

/// obamify seconds that the motion covers from time 0 to time 1.
pub const SIM_SECONDS: f32 = 9.0;

/// Fraction at the end of the motion over which cells are blended onto their exact places.
pub const SETTLE: f32 = 0.15;

/// Largest memory for the simulated positions of all motion frames.
pub const MAX_TRAJECTORY_BYTES: u64 = 2 << 30;

/// obamify simulation steps per second.
const STEPS_PER_SECOND: f32 = 60.0;
/// Cells per side for which one substep equals one obamify step.
const REFERENCE_CELLS: f32 = 128.0;
/// Output pixels per cell in obamify (2048-pixel canvas, 128 cells); converts its
/// pixel-based forces to cell units.
const REFERENCE_CELL_PIXELS: f32 = 16.0;
/// Distance in cells below which neighbours push each other away.
const PERSONAL_SPACE: f32 = 0.95;
/// Largest distance per substep in cells, along each axis.
const MAX_VELOCITY: f32 = 6.0 / REFERENCE_CELL_PIXELS;
/// Share of the velocity difference to the neighbours that is applied per substep.
const ALIGNMENT: f32 = 0.8;
/// Net strength of the neighbour push. obamify pushes with 1 and pulls cells of the same
/// stroke back with 0.8; all cells of an image share one stroke.
const NEIGHBOUR_PUSH: f32 = 0.2 / REFERENCE_CELL_PIXELS;
/// Strength of the push away from the frame border.
const WALL_PUSH: f32 = 1.0 / REFERENCE_CELL_PIXELS;
/// Strength of the random push between cells at exactly the same place.
const JITTER: f32 = 0.1 / REFERENCE_CELL_PIXELS;
/// Velocity kept per obamify step.
const DAMPING: f32 = 0.97;
/// Growth rate of the pull towards the target.
const PULL_RATE: f32 = 0.13;

/// Errors of the swarm simulation.
#[derive(Debug, thiserror::Error)]
pub enum SwarmError {
    /// The positions of all frames would need too much memory.
    #[error(
        "the swarm motion of {cells} cells over {frames} frames needs {} MiB; the maximum is {} MiB (use fewer --cells or a shorter --duration)",
        bytes >> 20,
        MAX_TRAJECTORY_BYTES >> 20
    )]
    TooLarge {
        /// Number of cells.
        cells: usize,
        /// Number of motion frames.
        frames: u32,
        /// Needed bytes.
        bytes: u64,
    },
}

/// Simulated positions of all motion frames, in output pixels.
#[derive(Clone, Debug)]
pub struct Trajectory {
    frames: Vec<Vec<[f32; 2]>>,
}

impl Trajectory {
    /// Number of motion frames.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Returns `true` if there are no frames.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Positions of all cells in motion frame `frame`.
    pub fn positions(&self, frame: u32) -> &[[f32; 2]] {
        &self.frames[frame as usize]
    }
}

/// Number of substeps per obamify step for a grid.
pub fn substeps(grid: Size) -> u32 {
    (grid.width.max(grid.height) as f32 / REFERENCE_CELLS)
        .ceil()
        .max(1.0) as u32
}

/// Blend weight towards the exact target at normalised time `t`.
fn settle_weight(t: f32) -> f32 {
    let u = ((t - (1.0 - SETTLE)) / SETTLE).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Simulates the swarm motion of `particles` over `motion_frames` frames.
///
/// Frame 0 is the start position and the last frame the end position of every cell,
/// exactly. `progress` is called with the number of finished frames.
pub fn simulate(
    particles: &Particles,
    motion_frames: u32,
    seed: u64,
    mut progress: impl FnMut(u32),
) -> Result<Trajectory, SwarmError> {
    let n = particles.len();
    let frames = motion_frames.max(2);
    let bytes = n as u64 * u64::from(frames) * 8;
    if bytes > MAX_TRAJECTORY_BYTES {
        return Err(SwarmError::TooLarge {
            cells: n,
            frames,
            bytes,
        });
    }

    let mut sim = Simulation::new(particles, seed);
    let total_steps = (SIM_SECONDS * STEPS_PER_SECOND * sim.substeps as f32).round() as u64;
    let last = frames - 1;
    let mut out = Vec::with_capacity(frames as usize);
    for f in 0..frames {
        let t = f as f32 / last as f32;
        let target = (u64::from(f) * total_steps + u64::from(last) / 2) / u64::from(last);
        while sim.done < target {
            sim.step();
        }
        out.push(if sim.done == 0 {
            particles.start.clone()
        } else {
            sim.output(&particles.end, settle_weight(t))
        });
        progress(f + 1);
    }
    Ok(Trajectory { frames: out })
}

/// State of the simulation, in cell units.
struct Simulation {
    grid: Size,
    scale: [f32; 2],
    substeps: u32,
    damping: f32,
    seed: u64,
    /// Pull per substep is `d * |d| * pull_scale * growth(time)`.
    pull_scale: f32,
    target: Vec<[f32; 2]>,
    pos: Vec<[f32; 2]>,
    vel: Vec<[f32; 2]>,
    next_pos: Vec<[f32; 2]>,
    next_vel: Vec<[f32; 2]>,
    /// First index into `order` of every grid cell, plus a final end index.
    bin_start: Vec<u32>,
    /// Particle indices sorted by grid cell, then by index.
    order: Vec<u32>,
    bins: Vec<u32>,
    done: u64,
}

impl Simulation {
    fn new(particles: &Particles, seed: u64) -> Self {
        let grid = particles.grid;
        let scale = cell_scale(grid, particles.size);
        let to_cells = |p: &[f32; 2]| [p[0] / scale[0], p[1] / scale[1]];
        let substeps = substeps(grid);
        let k = substeps as f32;
        let long = grid.width.max(grid.height) as f32;
        let n = particles.len();
        Self {
            grid,
            scale,
            substeps,
            damping: DAMPING.powf(1.0 / k),
            seed,
            pull_scale: 1.0 / (long * k * k),
            target: particles.end.iter().map(to_cells).collect(),
            pos: particles.start.iter().map(to_cells).collect(),
            vel: vec![[0.0; 2]; n],
            next_pos: vec![[0.0; 2]; n],
            next_vel: vec![[0.0; 2]; n],
            bin_start: vec![0; grid.len() + 1],
            order: vec![0; n],
            bins: vec![0; n],
            done: 0,
        }
    }

    fn bin_of(&self, p: [f32; 2]) -> (i32, i32) {
        let x = (p[0].floor() as i32).clamp(0, self.grid.width as i32 - 1);
        let y = (p[1].floor() as i32).clamp(0, self.grid.height as i32 - 1);
        (x, y)
    }

    /// Sorts the particle indices by grid cell (counting sort, stable).
    fn sort_into_bins(&mut self) {
        let width = self.grid.width as i32;
        let pos = &self.pos;
        let grid = self.grid;
        self.bins.par_iter_mut().enumerate().for_each(|(i, b)| {
            let p = pos[i];
            let x = (p[0].floor() as i32).clamp(0, grid.width as i32 - 1);
            let y = (p[1].floor() as i32).clamp(0, grid.height as i32 - 1);
            *b = (y * width + x) as u32;
        });
        self.bin_start.fill(0);
        for &b in &self.bins {
            self.bin_start[b as usize + 1] += 1;
        }
        for i in 1..self.bin_start.len() {
            self.bin_start[i] += self.bin_start[i - 1];
        }
        let mut fill = self.bin_start.clone();
        for (i, &b) in self.bins.iter().enumerate() {
            let slot = &mut fill[b as usize];
            self.order[*slot as usize] = i as u32;
            *slot += 1;
        }
    }

    fn step(&mut self) {
        self.sort_into_bins();
        let seconds = self.done as f32 / (STEPS_PER_SECOND * self.substeps as f32);
        let growth = (seconds * PULL_RATE).powi(3).min(1000.0);
        let pull = growth * self.pull_scale;
        let (w, h) = (self.grid.width as i32, self.grid.height as i32);
        let (gw, gh) = (self.grid.width as f32, self.grid.height as f32);
        let wall = PERSONAL_SPACE * 0.5;
        let mut next_pos = std::mem::take(&mut self.next_pos);
        let mut next_vel = std::mem::take(&mut self.next_vel);
        let this = &*self;

        let update = |i: usize| -> ([f32; 2], [f32; 2]) {
            let p = this.pos[i];
            let v = this.vel[i];
            let mut a = [0.0f32; 2];

            // Push away from the frame border.
            for axis in 0..2 {
                let side = if axis == 0 { gw } else { gh };
                if p[axis] < wall {
                    a[axis] += (wall - p[axis]) / wall * WALL_PUSH;
                } else if p[axis] > side - wall {
                    a[axis] -= (p[axis] - (side - wall)) / wall * WALL_PUSH;
                }
            }

            // Pull towards the target.
            let t = this.target[i];
            let d = [t[0] - p[0], t[1] - p[1]];
            let dist = (d[0] * d[0] + d[1] * d[1]).sqrt();
            a[0] += d[0] * dist * pull;
            a[1] += d[1] * dist * pull;

            // Keep distance from neighbours and align with their velocity.
            let (cx, cy) = this.bin_of(p);
            let mut avg = [0.0f32; 2];
            let mut weights = 0.0f32;
            for ny in (cy - 1).max(0)..=(cy + 1).min(h - 1) {
                for nx in (cx - 1).max(0)..=(cx + 1).min(w - 1) {
                    let b = (ny * w + nx) as usize;
                    let range = this.bin_start[b] as usize..this.bin_start[b + 1] as usize;
                    for &j in &this.order[range] {
                        let j = j as usize;
                        if j == i {
                            continue;
                        }
                        let q = this.pos[j];
                        let d = [q[0] - p[0], q[1] - p[1]];
                        let dist = (d[0] * d[0] + d[1] * d[1]).sqrt();
                        if dist < f32::EPSILON {
                            let h = mix64(this.seed ^ mix64(((i as u64) << 32) | j as u64));
                            let r1 = (h >> 40) as f32 / (1u64 << 24) as f32;
                            let r2 = ((h >> 16) & 0xFF_FFFF) as f32 / (1u64 << 24) as f32;
                            a[0] += (r1 - 0.5) * JITTER;
                            a[1] += (r2 - 0.5) * JITTER;
                            continue;
                        }
                        if dist < PERSONAL_SPACE {
                            let weight = (PERSONAL_SPACE - dist) / (PERSONAL_SPACE * dist);
                            a[0] -= d[0] * weight * NEIGHBOUR_PUSH;
                            a[1] -= d[1] * weight * NEIGHBOUR_PUSH;
                            let u = this.vel[j];
                            avg[0] += u[0] * weight;
                            avg[1] += u[1] * weight;
                            weights += weight;
                        }
                    }
                }
            }
            if weights > 0.0 {
                a[0] += (avg[0] / weights - v[0]) * ALIGNMENT;
                a[1] += (avg[1] / weights - v[1]) * ALIGNMENT;
            }

            let v = [(v[0] + a[0]) * this.damping, (v[1] + a[1]) * this.damping];
            let p = [
                p[0] + v[0].clamp(-MAX_VELOCITY, MAX_VELOCITY),
                p[1] + v[1].clamp(-MAX_VELOCITY, MAX_VELOCITY),
            ];
            (p, v)
        };

        next_pos
            .par_iter_mut()
            .zip(next_vel.par_iter_mut())
            .enumerate()
            .for_each(|(i, (p, v))| (*p, *v) = update(i));
        std::mem::swap(&mut self.pos, &mut next_pos);
        std::mem::swap(&mut self.vel, &mut next_vel);
        self.next_pos = next_pos;
        self.next_vel = next_vel;
        self.done += 1;
    }

    /// Current positions in output pixels, blended towards `end` with weight `w`.
    fn output(&self, end: &[[f32; 2]], w: f32) -> Vec<[f32; 2]> {
        let s = self.scale;
        self.pos
            .par_iter()
            .zip(end)
            .map(|(p, e)| {
                let sim = [p[0] * s[0], p[1] * s[1]];
                [sim[0] * (1.0 - w) + e[0] * w, sim[1] * (1.0 - w) + e[1] * w]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assign::Assignment;
    use crate::mapping::Mapping;
    use crate::motion::MotionOptions;
    use crate::rng::SplitMix64;
    use image::{Rgb, RgbImage};

    fn shuffled(w: u32, h: u32, seed: u64) -> Mapping {
        let mut rng = SplitMix64::new(seed);
        let source = RgbImage::from_fn(w, h, |x, y| Rgb([x as u8, y as u8, 0]));
        let mut perm: Vec<u32> = (0..w * h).collect();
        for i in (1..perm.len()).rev() {
            let j = (rng.next_u64() % (i as u64 + 1)) as usize;
            perm.swap(i, j);
        }
        Mapping::new(source, Assignment(perm))
    }

    fn particles(mapping: &Mapping, size: Size) -> Particles {
        Particles::new(mapping, &MotionOptions::default(), size)
    }

    #[test]
    fn first_and_last_frames_are_exact() {
        let m = shuffled(24, 16, 1);
        let p = particles(&m, Size::new(96, 64).unwrap());
        let traj = simulate(&p, 60, 0, |_| {}).unwrap();
        assert_eq!(traj.len(), 60);
        assert_eq!(traj.positions(0), p.start.as_slice());
        assert_eq!(traj.positions(59), p.end.as_slice());
    }

    #[test]
    fn cells_move_in_between() {
        let m = shuffled(24, 16, 2);
        let p = particles(&m, m.size);
        let traj = simulate(&p, 60, 0, |_| {}).unwrap();
        let mid = traj.positions(40);
        let moved = mid.iter().zip(&p.start).filter(|(a, b)| a != b).count();
        assert!(
            moved * 2 > p.len(),
            "only {moved} of {} cells moved",
            p.len()
        );
    }

    #[test]
    fn most_cells_arrive_before_the_settle_phase() {
        let m = shuffled(64, 48, 3);
        let p = particles(&m, m.size);
        let frames = 100;
        let traj = simulate(&p, frames, 0, |_| {}).unwrap();
        // The last frame before the blend towards the targets starts.
        let f = ((1.0 - SETTLE) * (frames - 1) as f32).floor() as u32;
        let near = traj
            .positions(f)
            .iter()
            .zip(&p.end)
            .filter(|(a, b)| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt() <= 2.0)
            .count();
        let share = near as f64 / p.len() as f64;
        assert!(share >= 0.9, "only {share} of the cells are within 2 cells");
    }

    #[test]
    fn simulation_is_deterministic_and_thread_independent() {
        let m = shuffled(32, 20, 4);
        let p = particles(&m, m.size);
        let a = simulate(&p, 30, 7, |_| {}).unwrap();
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap();
        let b = pool.install(|| simulate(&p, 30, 7, |_| {}).unwrap());
        assert_eq!(a.frames, b.frames);
    }

    #[test]
    fn substeps_grow_with_the_grid() {
        assert_eq!(substeps(Size::new(96, 128).unwrap()), 1);
        assert_eq!(substeps(Size::new(129, 20).unwrap()), 2);
        assert_eq!(substeps(Size::new(1920, 1080).unwrap()), 15);
    }

    #[test]
    fn too_many_frames_are_rejected() {
        let m = shuffled(4, 4, 5);
        let p = particles(&m, m.size);
        let frames = (MAX_TRAJECTORY_BYTES / (16 * 8)) as u32 + 1;
        let err = simulate(&p, frames, 0, |_| {}).unwrap_err();
        assert!(err.to_string().contains("--cells"), "{err}");
    }
}
