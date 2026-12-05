// SPDX-License-Identifier: GPL-3.0-or-later
//! Assignment of source pixels to reference positions with sliced optimal transport.
//!
//! Every pixel becomes a point in five dimensions: its OKLab colour and its position,
//! scaled by the proximity weight. Each iteration projects the moving source cloud and
//! the fixed reference cloud onto a random direction, sorts both projections, pairs the
//! points by rank and moves each source point by the difference along that direction.
//! Pairing two equally large sorted lists by rank is always a permutation, so the
//! pairing of the last iteration is a one-to-one assignment.
//!
//! The pairing of one projection matches points that are close along that direction
//! only. A refinement pass therefore swaps the source pixels of neighbouring reference
//! positions whenever the swap lowers the summed squared 5D distance, which removes most
//! of the noise and shortens the paths.

use image::{Rgb, RgbImage};
use rayon::prelude::*;

use crate::color::srgb_to_oklab;
use crate::rng::{SplitMix64, unit_vector};

const DIMS: usize = 5;
type Point = [f32; DIMS];

/// Options of the assignment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AssignOptions {
    /// Weight of the pixel position relative to the colour. 0 ignores positions.
    pub proximity: f32,
    /// Number of sliced optimal transport iterations, 1 to 1024.
    pub iterations: u32,
    /// Seed of the random directions.
    pub seed: u64,
}

impl Default for AssignOptions {
    fn default() -> Self {
        Self {
            proximity: 0.3,
            iterations: 64,
            seed: 0,
        }
    }
}

/// Reference positions within this many pixels along x and y are swap candidates.
const REFINE_RADIUS: i32 = 2;

/// Largest number of refinement sweeps.
const REFINE_SWEEPS: u32 = 16;

/// Allowed range of [`AssignOptions::iterations`].
pub const ITERATIONS: std::ops::RangeInclusive<u32> = 1..=1024;

/// For every output position, the index of the source pixel placed there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignment(pub Vec<u32>);

impl Assignment {
    /// Returns `true` if every index from 0 to `len - 1` appears exactly once.
    pub fn is_permutation(&self) -> bool {
        let mut seen = vec![false; self.0.len()];
        for &s in &self.0 {
            match seen.get_mut(s as usize) {
                Some(slot) if !*slot => *slot = true,
                _ => return false,
            }
        }
        true
    }

    /// Mean distance in pixels between each source pixel and its assigned position.
    pub fn mean_travel(&self, width: u32) -> f64 {
        let w = u64::from(width);
        let total: f64 = self
            .0
            .par_iter()
            .enumerate()
            .map(|(t, &s)| {
                let (tx, ty) = ((t as u64 % w) as f64, (t as u64 / w) as f64);
                let (sx, sy) = ((u64::from(s) % w) as f64, (u64::from(s) / w) as f64);
                ((tx - sx).powi(2) + (ty - sy).powi(2)).sqrt()
            })
            .sum();
        total / self.0.len() as f64
    }
}

/// Converts the pixels of an image to 5D points.
fn features(image: &RgbImage, proximity: f32) -> Vec<Point> {
    let width = image.width();
    let scale = proximity / width as f32;
    image
        .as_raw()
        .par_chunks_exact(3)
        .enumerate()
        .map(|(i, p)| {
            let [l, a, b] = srgb_to_oklab([p[0], p[1], p[2]]);
            let x = (i as u32 % width) as f32 + 0.5;
            let y = (i as u32 / width) as f32 + 0.5;
            [l, a, b, x * scale, y * scale]
        })
        .collect()
}

/// Projects all points onto a direction and sorts them by `(projection, index)`.
///
/// The total order makes the result independent of the number of threads.
fn project_sorted(points: &[Point], dir: &Point, out: &mut Vec<(f32, u32)>) {
    points
        .par_iter()
        .enumerate()
        .map(|(i, p)| {
            let mut dot = 0.0f32;
            for c in 0..DIMS {
                dot += p[c] * dir[c];
            }
            (dot, i as u32)
        })
        .collect_into_vec(out);
    out.par_sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
}

/// Computes the assignment of `source` pixels to `reference` positions.
///
/// `progress` is called after every iteration with the number of finished iterations.
///
/// # Panics
///
/// Panics if the two images have different dimensions.
pub fn assign(
    source: &RgbImage,
    reference: &RgbImage,
    options: &AssignOptions,
    mut progress: impl FnMut(u32),
) -> Assignment {
    assert_eq!(
        source.dimensions(),
        reference.dimensions(),
        "source and reference must have the same size"
    );
    let n = source.len() / 3;
    let target = features(reference, options.proximity);
    let mut moved = features(source, options.proximity);

    let mut rng = SplitMix64::new(options.seed);
    let mut src_sorted = Vec::with_capacity(n);
    let mut tgt_sorted = Vec::with_capacity(n);
    let mut shift = vec![0.0f32; n];
    let mut assignment = vec![0u32; n];
    let iterations = options.iterations.max(1);

    for iteration in 1..=iterations {
        let dir: Point = unit_vector(&mut rng);
        project_sorted(&moved, &dir, &mut src_sorted);
        project_sorted(&target, &dir, &mut tgt_sorted);

        if iteration == iterations {
            for (s, t) in src_sorted.iter().zip(&tgt_sorted) {
                assignment[t.1 as usize] = s.1;
            }
        } else {
            for (s, t) in src_sorted.iter().zip(&tgt_sorted) {
                shift[s.1 as usize] = t.0 - s.0;
            }
            moved.par_iter_mut().zip(&shift).for_each(|(p, &d)| {
                for c in 0..DIMS {
                    p[c] += d * dir[c];
                }
            });
        }
        progress(iteration);
    }
    let source_points = features(source, options.proximity);
    refine(&source_points, &target, reference.width(), &mut assignment);
    Assignment(assignment)
}

fn dist2(a: &Point, b: &Point) -> f32 {
    let mut d = 0.0f32;
    for c in 0..DIMS {
        let x = a[c] - b[c];
        d += x * x;
    }
    d
}

/// Swaps the source pixels of neighbouring reference positions while that lowers the
/// summed squared distance between source and reference points.
///
/// The sweeps run in a fixed order on one thread, so the result is deterministic.
fn refine(source: &[Point], target: &[Point], width: u32, assignment: &mut [u32]) {
    let w = width as i32;
    let h = (assignment.len() / width as usize) as i32;
    // Half of the neighbourhood: every unordered pair of positions is visited once.
    let offsets: Vec<(i32, i32)> = (0..=REFINE_RADIUS)
        .flat_map(|dy| (-REFINE_RADIUS..=REFINE_RADIUS).map(move |dx| (dx, dy)))
        .filter(|&(dx, dy)| dy > 0 || dx > 0)
        .collect();
    for _ in 0..REFINE_SWEEPS {
        let mut swaps = 0u64;
        for y in 0..h {
            for x in 0..w {
                let t = (y * w + x) as usize;
                for &(dx, dy) in &offsets {
                    let (ux, uy) = (x + dx, y + dy);
                    if ux < 0 || ux >= w || uy >= h {
                        continue;
                    }
                    let u = (uy * w + ux) as usize;
                    let (a, b) = (assignment[t] as usize, assignment[u] as usize);
                    let now = dist2(&source[a], &target[t]) + dist2(&source[b], &target[u]);
                    let swapped = dist2(&source[b], &target[t]) + dist2(&source[a], &target[u]);
                    if swapped < now {
                        assignment.swap(t, u);
                        swaps += 1;
                    }
                }
            }
        }
        if swaps == 0 {
            break;
        }
    }
}

/// Builds the rearranged image: each position shows the colour of its assigned source pixel.
pub fn still_image(source: &RgbImage, assignment: &Assignment) -> RgbImage {
    let (w, h) = source.dimensions();
    let raw = source.as_raw();
    let mut data = vec![0u8; raw.len()];
    data.par_chunks_exact_mut(3)
        .zip(&assignment.0)
        .for_each(|(px, &s)| {
            let i = s as usize * 3;
            px.copy_from_slice(&raw[i..i + 3]);
        });
    RgbImage::from_raw(w, h, data).expect("buffer has the image size")
}

/// Mean OKLab distance between two images of equal size.
pub fn mean_color_difference(a: &RgbImage, b: &RgbImage) -> f64 {
    let total: f64 = a
        .pixels()
        .zip(b.pixels())
        .map(|(Rgb(p), Rgb(q))| {
            let (x, y) = (srgb_to_oklab(*p), srgb_to_oklab(*q));
            f64::from(
                ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2)).sqrt(),
            )
        })
        .sum();
    total / f64::from(a.width() * a.height())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(w: u32, h: u32, seed: u64) -> RgbImage {
        let mut rng = SplitMix64::new(seed);
        RgbImage::from_fn(w, h, |_, _| {
            let v = rng.next_u64();
            Rgb([v as u8, (v >> 8) as u8, (v >> 16) as u8])
        })
    }

    fn horizontal_gradient(w: u32, h: u32) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| {
            let t = x as f32 / (w - 1) as f32;
            Rgb([
                (255.0 * t) as u8,
                (255.0 * (1.0 - t)) as u8,
                (y * 3 % 256) as u8,
            ])
        })
    }

    fn run(a: &RgbImage, b: &RgbImage, options: AssignOptions) -> Assignment {
        assign(a, b, &options, |_| {})
    }

    fn total_cost(source: &[Point], target: &[Point], assignment: &[u32]) -> f64 {
        assignment
            .iter()
            .enumerate()
            .map(|(t, &s)| f64::from(dist2(&source[s as usize], &target[t])))
            .sum()
    }

    #[test]
    fn refinement_lowers_the_cost_and_keeps_a_permutation() {
        let (a, b) = (noise(48, 32, 21), noise(48, 32, 22));
        let (source, target) = (features(&a, 0.3), features(&b, 0.3));
        let mut rng = SplitMix64::new(9);
        let mut assignment: Vec<u32> = (0..48 * 32).collect();
        for i in (1..assignment.len()).rev() {
            let j = (rng.next_u64() % (i as u64 + 1)) as usize;
            assignment.swap(i, j);
        }
        let before = total_cost(&source, &target, &assignment);
        refine(&source, &target, 48, &mut assignment);
        let after = total_cost(&source, &target, &assignment);
        assert!(after < before * 0.8, "before {before}, after {after}");
        assert!(Assignment(assignment.clone()).is_permutation());
        // A second refinement finds nothing left to swap.
        let again = assignment.clone();
        refine(&source, &target, 48, &mut assignment);
        assert_eq!(assignment, again);
    }

    #[test]
    fn assignment_is_a_permutation() {
        let result = run(
            &noise(64, 36, 1),
            &noise(64, 36, 2),
            AssignOptions::default(),
        );
        assert_eq!(result.0.len(), 2304);
        assert!(result.is_permutation());
    }

    #[test]
    fn identical_images_stay_in_place() {
        let img = noise(64, 36, 5);
        let result = run(&img, &img, AssignOptions::default());
        assert_eq!(still_image(&img, &result), img);
    }

    #[test]
    fn flipped_gradient_is_matched_without_proximity() {
        let source = horizontal_gradient(64, 36);
        let reference = image::imageops::flip_horizontal(&source);
        let result = run(
            &source,
            &reference,
            AssignOptions {
                proximity: 0.0,
                ..Default::default()
            },
        );
        let before = mean_color_difference(&source, &reference);
        let after = mean_color_difference(&still_image(&source, &result), &reference);
        assert!(after < before / 2.0, "before {before}, after {after}");
    }

    #[test]
    fn default_proximity_still_improves_the_match() {
        let source = horizontal_gradient(64, 36);
        let reference = image::imageops::flip_horizontal(&source);
        let result = run(&source, &reference, AssignOptions::default());
        let before = mean_color_difference(&source, &reference);
        let after = mean_color_difference(&still_image(&source, &result), &reference);
        assert!(after < before, "before {before}, after {after}");
    }

    #[test]
    fn higher_proximity_reduces_travel() {
        let source = noise(64, 36, 11);
        let reference = noise(64, 36, 12);
        let far = run(
            &source,
            &reference,
            AssignOptions {
                proximity: 0.0,
                ..Default::default()
            },
        );
        let near = run(
            &source,
            &reference,
            AssignOptions {
                proximity: 2.0,
                ..Default::default()
            },
        );
        assert!(
            near.mean_travel(64) < far.mean_travel(64),
            "{} vs {}",
            near.mean_travel(64),
            far.mean_travel(64)
        );
    }

    #[test]
    fn same_seed_same_result_different_seed_different_result() {
        let (a, b) = (noise(64, 36, 3), noise(64, 36, 4));
        let first = run(
            &a,
            &b,
            AssignOptions {
                seed: 1,
                ..Default::default()
            },
        );
        let again = run(
            &a,
            &b,
            AssignOptions {
                seed: 1,
                ..Default::default()
            },
        );
        let other = run(
            &a,
            &b,
            AssignOptions {
                seed: 2,
                ..Default::default()
            },
        );
        assert_eq!(first, again);
        assert_ne!(first, other);
    }

    #[test]
    fn thread_count_does_not_change_the_result() {
        let (a, b) = (noise(96, 54, 8), noise(96, 54, 9));
        let with_threads = |threads| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .unwrap()
                .install(|| run(&a, &b, AssignOptions::default()))
        };
        assert_eq!(with_threads(1), with_threads(8));
    }

    #[test]
    fn still_image_uses_only_source_colours() {
        let (a, b) = (noise(64, 36, 21), horizontal_gradient(64, 36));
        let still = still_image(&a, &run(&a, &b, AssignOptions::default()));
        let mut expected: Vec<[u8; 3]> = a.pixels().map(|p| p.0).collect();
        let mut actual: Vec<[u8; 3]> = still.pixels().map(|p| p.0).collect();
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(expected, actual);
    }

    #[test]
    fn progress_reports_every_iteration() {
        let img = noise(8, 8, 1);
        let mut calls = Vec::new();
        assign(
            &img,
            &img,
            &AssignOptions {
                iterations: 5,
                ..Default::default()
            },
            |i| calls.push(i),
        );
        assert_eq!(calls, [1, 2, 3, 4, 5]);
    }
}
