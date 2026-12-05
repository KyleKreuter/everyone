// SPDX-License-Identifier: GPL-3.0-or-later
//! Rearrange the pixels of any image into any other image, and render the transition.
//!
//! The pipeline has four stages:
//!
//! 1. [`prepare`] loads the source and the reference image and fits both to one size.
//! 2. [`assign`] decides which source pixel moves to which reference position.
//! 3. [`motion`] (flow) or [`swarm`] and [`timeline`] describe where every cell is in
//!    every frame, and [`render`] turns those positions into frames on the GPU or the CPU.
//! 4. [`export`] writes the frames to a video, a GIF or a PNG sequence.
//!
//! A computed assignment can be saved and loaded with [`mapping`].

pub mod assign;
pub mod color;
pub mod export;
pub mod mapping;
pub mod motion;
pub mod pipeline;
pub mod prepare;
pub mod render;
pub mod rng;
pub mod swarm;
pub mod timeline;
