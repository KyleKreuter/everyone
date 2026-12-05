// SPDX-License-Identifier: GPL-3.0-or-later
//! CPU renderer with the same passes as the GPU shader.

use std::sync::atomic::{AtomicU32, Ordering};

use rayon::prelude::*;

use super::{NONE, RenderError, Renderer, flood_steps};
use crate::motion::{MotionParams, Particles};

/// Renders frames on the CPU with `rayon`.
pub struct CpuRenderer {
    particles: Particles,
    params: MotionParams,
    positions: Vec<[f32; 2]>,
    cells: Vec<u32>,
    scratch: Vec<u32>,
    steps: Vec<u32>,
}

impl CpuRenderer {
    /// Creates a CPU renderer.
    pub fn new(particles: Particles, params: MotionParams) -> Self {
        let n = particles.size.len();
        let steps = flood_steps(particles.size.width, particles.size.height);
        Self {
            particles,
            params,
            positions: Vec::with_capacity(n),
            cells: vec![NONE; n],
            scratch: vec![NONE; n],
            steps,
        }
    }

    /// Index of the pixel shown by every cell after the last render.
    pub fn cells(&self) -> &[u32] {
        &self.cells
    }

    /// Positions of the pixels after the last render.
    pub fn positions(&self) -> &[[f32; 2]] {
        &self.positions
    }

    /// Puts into every cell the pixel nearest to the cell centre, lowest index on ties.
    fn splat(&mut self) {
        let (w, h) = (
            self.particles.size.width as i32,
            self.particles.size.height as i32,
        );
        let cell_of = |p: &[f32; 2]| {
            let cx = (p[0].floor() as i32).clamp(0, w - 1);
            let cy = (p[1].floor() as i32).clamp(0, h - 1);
            let d = dist2(*p, [cx as f32 + 0.5, cy as f32 + 0.5]);
            ((cy * w + cx) as usize, d.to_bits())
        };
        // Squared distances are never negative, so their bit patterns order like the values.
        let nearest: Vec<AtomicU32> = (0..self.cells.len())
            .map(|_| AtomicU32::new(u32::MAX))
            .collect();
        self.positions.par_iter().for_each(|p| {
            let (cell, d) = cell_of(p);
            nearest[cell].fetch_min(d, Ordering::Relaxed);
        });
        let cells: Vec<AtomicU32> = (0..self.cells.len())
            .map(|_| AtomicU32::new(NONE))
            .collect();
        self.positions.par_iter().enumerate().for_each(|(i, p)| {
            let (cell, d) = cell_of(p);
            if nearest[cell].load(Ordering::Relaxed) == d {
                cells[cell].fetch_min(i as u32, Ordering::Relaxed);
            }
        });
        self.cells
            .par_iter_mut()
            .zip(cells)
            .for_each(|(c, a)| *c = a.into_inner());
    }

    fn flood(&mut self, step: u32) {
        let width = self.particles.size.width as usize;
        let (w, h) = (width as i32, self.particles.size.height as i32);
        let s = step as i32;
        let cells = &self.cells;
        let positions = &self.positions;
        self.scratch
            .par_chunks_mut(width)
            .enumerate()
            .for_each(|(y, row)| {
                let y = y as i32;
                for (x, out) in row.iter_mut().enumerate() {
                    let x = x as i32;
                    let cell = [x as f32 + 0.5, y as f32 + 0.5];
                    let mut best = cells[(y * w + x) as usize];
                    let mut best_d = f32::MAX;
                    if best != NONE {
                        best_d = dist2(positions[best as usize], cell);
                    }
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let (nx, ny) = (x + dx * s, y + dy * s);
                            if nx < 0 || ny < 0 || nx >= w || ny >= h {
                                continue;
                            }
                            let cand = cells[(ny * w + nx) as usize];
                            if cand == NONE {
                                continue;
                            }
                            let d = dist2(positions[cand as usize], cell);
                            if d < best_d || (d == best_d && cand < best) {
                                best = cand;
                                best_d = d;
                            }
                        }
                    }
                    *out = best;
                }
            });
        std::mem::swap(&mut self.cells, &mut self.scratch);
    }
}

fn dist2(p: [f32; 2], cell: [f32; 2]) -> f32 {
    let (dx, dy) = (p[0] - cell[0], p[1] - cell[1]);
    dx * dx + dy * dy
}

impl CpuRenderer {
    /// Draws the frame of the current positions.
    fn draw(&mut self, out: &mut [u8]) {
        self.splat();
        for step in self.steps.clone() {
            self.flood(step);
        }
        let colors = &self.particles.color;
        out.par_chunks_exact_mut(4)
            .zip(&self.cells)
            .for_each(|(px, &id)| {
                let rgba = if id == NONE {
                    0xFF00_0000
                } else {
                    colors[id as usize]
                };
                px.copy_from_slice(&rgba.to_le_bytes());
            });
    }
}

impl Renderer for CpuRenderer {
    fn render(&mut self, t: f32, out: &mut [u8]) -> Result<(), RenderError> {
        self.particles
            .positions(&self.params, t, &mut self.positions);
        self.draw(out);
        Ok(())
    }

    fn render_positions(
        &mut self,
        positions: &[[f32; 2]],
        out: &mut [u8],
    ) -> Result<(), RenderError> {
        assert_eq!(
            positions.len(),
            self.particles.len(),
            "one position per particle"
        );
        self.positions.clear();
        self.positions.extend_from_slice(positions);
        self.draw(out);
        Ok(())
    }

    fn description(&self) -> String {
        format!("CPU ({} threads)", rayon::current_num_threads())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assign::{Assignment, still_image};
    use crate::mapping::Mapping;
    use crate::motion::MotionOptions;
    use crate::prepare::{Size, upscale_cells};
    use crate::rng::SplitMix64;
    use image::{Rgb, RgbImage, RgbaImage};

    fn noise_mapping(w: u32, h: u32, seed: u64) -> Mapping {
        let mut rng = SplitMix64::new(seed);
        let source = RgbImage::from_fn(w, h, |_, _| {
            let v = rng.next_u64();
            Rgb([v as u8, (v >> 8) as u8, (v >> 16) as u8])
        });
        // A pseudo-random permutation (Fisher-Yates).
        let mut perm: Vec<u32> = (0..w * h).collect();
        for i in (1..perm.len()).rev() {
            let j = (rng.next_u64() % (i as u64 + 1)) as usize;
            perm.swap(i, j);
        }
        Mapping::new(source, Assignment(perm))
    }

    fn render_rgb(mapping: &Mapping, options: &MotionOptions, t: f32) -> RgbImage {
        let particles = Particles::new(mapping, options, mapping.size);
        let params = MotionParams::new(options, mapping.size);
        let mut r = CpuRenderer::new(particles, params);
        let mut buf = vec![0u8; mapping.size.len() * 4];
        r.render(t, &mut buf).unwrap();
        let rgba = RgbaImage::from_raw(mapping.size.width, mapping.size.height, buf).unwrap();
        image::DynamicImage::ImageRgba8(rgba).to_rgb8()
    }

    #[test]
    fn first_and_last_frames_are_exact() {
        let mapping = noise_mapping(64, 36, 4);
        let options = MotionOptions {
            swirl: 80.0,
            ..Default::default()
        };
        assert_eq!(render_rgb(&mapping, &options, 0.0), mapping.source);
        assert_eq!(
            render_rgb(&mapping, &options, 1.0),
            still_image(&mapping.source, &mapping.assignment)
        );
    }

    #[test]
    fn given_positions_render_like_the_flow_motion() {
        let mapping = noise_mapping(32, 18, 6);
        let options = MotionOptions::default();
        let particles = Particles::new(&mapping, &options, mapping.size);
        let params = MotionParams::new(&options, mapping.size);
        let mut positions = Vec::new();
        particles.positions(&params, 0.4, &mut positions);
        let mut r = CpuRenderer::new(particles, params);
        let bytes = mapping.size.len() * 4;
        let (mut a, mut b) = (vec![0u8; bytes], vec![0u8; bytes]);
        r.render(0.4, &mut a).unwrap();
        r.render_positions(&positions, &mut b).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn cells_are_drawn_as_blocks_at_the_start_and_end() {
        let mapping = noise_mapping(16, 9, 8);
        let size = Size::new(64, 36).unwrap();
        let options = MotionOptions {
            swirl: 80.0,
            ..Default::default()
        };
        let particles = Particles::new(&mapping, &options, size);
        let mut r = CpuRenderer::new(particles, MotionParams::new(&options, size));
        let mut buf = vec![0u8; size.len() * 4];
        let rgb = |buf: &[u8]| {
            let rgba = RgbaImage::from_raw(size.width, size.height, buf.to_vec()).unwrap();
            image::DynamicImage::ImageRgba8(rgba).to_rgb8()
        };
        r.render(0.0, &mut buf).unwrap();
        assert_eq!(rgb(&buf), upscale_cells(&mapping.source, size));
        r.render(1.0, &mut buf).unwrap();
        assert_eq!(
            rgb(&buf),
            upscale_cells(&still_image(&mapping.source, &mapping.assignment), size)
        );
    }

    #[test]
    fn clustered_pixels_fill_the_whole_frame() {
        // All pixels move to the left half: the right half must show their colours too.
        let size = Size::new(32, 8).unwrap();
        let source = RgbImage::from_pixel(32, 8, Rgb([200, 10, 10]));
        let mapping = Mapping::new(source, Assignment((0..256).collect()));
        let mut particles = Particles::new(&mapping, &MotionOptions::default(), mapping.size);
        for (i, p) in particles.end.iter_mut().enumerate() {
            *p = [(i % 16) as f32 * 0.5 + 0.25, (i / 32) as f32 + 0.5];
        }
        let options = MotionOptions {
            stagger: 0.0,
            swirl: 0.0,
            ..Default::default()
        };
        let mut r = CpuRenderer::new(particles, MotionParams::new(&options, size));
        let mut buf = vec![0u8; size.len() * 4];
        r.render(1.0, &mut buf).unwrap();
        assert!(
            buf.as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [200, 10, 10, 255])
        );
    }

    #[test]
    fn pixel_nearest_to_the_centre_wins_the_cell() {
        let size = Size::new(4, 4).unwrap();
        let source = RgbImage::from_fn(4, 4, |x, y| Rgb([(x * 60) as u8, (y * 60) as u8, 99]));
        let mapping = Mapping::new(source, Assignment((0..16).collect()));
        let mut particles = Particles::new(&mapping, &MotionOptions::default(), mapping.size);
        // Pixel 0 lands at the edge of cell (1, 1), pixel 15 near its centre.
        particles.end[0] = [1.05, 1.05];
        particles.end[15] = [1.55, 1.45];
        particles.end[5] = [3.5, 3.5];
        let options = MotionOptions {
            stagger: 0.0,
            swirl: 0.0,
            ..Default::default()
        };
        let mut r = CpuRenderer::new(particles, MotionParams::new(&options, size));
        let mut buf = vec![0u8; size.len() * 4];
        r.render(1.0, &mut buf).unwrap();
        assert_eq!(r.cells()[5], 15);
    }

    #[test]
    fn flooding_matches_brute_force() {
        let (w, h) = (64u32, 36u32);
        let mapping = noise_mapping(w, h, 7);
        let options = MotionOptions {
            swirl: 64.0,
            stagger: 0.3,
            ..Default::default()
        };
        let particles = Particles::new(&mapping, &options, mapping.size);
        let params = MotionParams::new(&options, mapping.size);
        let mut r = CpuRenderer::new(particles, params);
        let mut buf = vec![0u8; mapping.size.len() * 4];
        for t in [0.25, 0.5, 0.75] {
            r.render(t, &mut buf).unwrap();
            let positions = r.positions().to_vec();
            let mut close = 0;
            for (i, &id) in r.cells().iter().enumerate() {
                let cell = [(i as u32 % w) as f32 + 0.5, (i as u32 / w) as f32 + 0.5];
                let (best_d, best) = positions
                    .iter()
                    .enumerate()
                    .map(|(j, p)| (dist2(*p, cell), j as u32))
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                    .unwrap();
                let found = dist2(positions[id as usize], cell);
                let error = found.sqrt() - best_d.sqrt();
                assert!(
                    error <= 1.5,
                    "t = {t}: cell {i} is {error} pixels off (pixel {id}, nearest {best})"
                );
                if error <= 0.5 {
                    close += 1;
                }
            }
            let ratio = close as f64 / (w * h) as f64;
            assert!(ratio >= 0.98, "t = {t}: only {ratio} within 0.5 pixels");
        }
    }
}
