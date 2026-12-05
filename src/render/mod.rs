// SPDX-License-Identifier: GPL-3.0-or-later
//! Turning pixel positions into frames.
//!
//! Both backends run the same passes: compute positions, let the pixel nearest to each
//! cell centre claim the cell (lowest index on ties), fill every empty cell with the
//! nearest claimed pixel by jump flooding, and shade each cell with its pixel's colour.

pub mod cpu;
pub mod gpu;

use crate::motion::{MotionParams, Particles};

/// Marker for a cell that holds no pixel.
pub const NONE: u32 = u32::MAX;

/// Rendering backend selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Backend {
    /// Use the GPU when a compatible adapter is available, otherwise the CPU.
    #[default]
    Auto,
    /// Use the GPU and fail if no compatible adapter is available.
    Gpu,
    /// Use the CPU.
    Cpu,
}

/// Errors while rendering.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// No GPU adapter with the required capabilities was found.
    #[error("no compatible GPU adapter was found (Metal, Vulkan or DirectX 12 is required)")]
    NoAdapter,
    /// The GPU device could not be created or failed.
    #[error("GPU error: {0}")]
    Gpu(String),
}

/// Renders frames of one mapping.
pub trait Renderer: Send {
    /// Renders the frame at normalised time `t` of the flow motion into `out` as RGBA8,
    /// row by row.
    fn render(&mut self, t: f32, out: &mut [u8]) -> Result<(), RenderError>;

    /// Renders a frame with the given position of every particle, in output pixels.
    fn render_positions(
        &mut self,
        positions: &[[f32; 2]],
        out: &mut [u8],
    ) -> Result<(), RenderError>;

    /// Human-readable description of the backend, for example the GPU adapter name.
    fn description(&self) -> String;
}

/// Step sizes of jump flooding for a frame of the given size.
///
/// The steps go from half the next power of two of the larger side down to 1, followed
/// by the extra steps 2 and 1, which repair most of the errors of plain jump flooding.
pub fn flood_steps(width: u32, height: u32) -> Vec<u32> {
    let mut step = width.max(height).next_power_of_two() / 2;
    let mut steps = Vec::new();
    while step >= 1 {
        steps.push(step);
        step /= 2;
    }
    steps.extend([2, 1]);
    steps
}

/// Creates a renderer for the given backend.
///
/// With [`Backend::Auto`] a missing GPU adapter falls back to the CPU; `notice` receives
/// a message about the fallback.
pub fn create(
    backend: Backend,
    particles: Particles,
    params: MotionParams,
    notice: impl FnOnce(&str),
) -> Result<Box<dyn Renderer>, RenderError> {
    select(
        backend,
        || gpu::GpuRenderer::new(&particles, params).map(|r| Box::new(r) as Box<dyn Renderer>),
        || Box::new(cpu::CpuRenderer::new(particles.clone(), params)) as Box<dyn Renderer>,
        notice,
    )
}

/// Backend selection logic, separated from renderer construction for testing.
pub fn select(
    backend: Backend,
    gpu: impl FnOnce() -> Result<Box<dyn Renderer>, RenderError>,
    cpu: impl FnOnce() -> Box<dyn Renderer>,
    notice: impl FnOnce(&str),
) -> Result<Box<dyn Renderer>, RenderError> {
    match backend {
        Backend::Cpu => Ok(cpu()),
        Backend::Gpu => gpu(),
        Backend::Auto => match gpu() {
            Ok(renderer) => Ok(renderer),
            Err(err) => {
                notice(&format!("{err}; using the CPU renderer"));
                Ok(cpu())
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dummy(&'static str);

    impl Renderer for Dummy {
        fn render(&mut self, _: f32, _: &mut [u8]) -> Result<(), RenderError> {
            Ok(())
        }
        fn render_positions(&mut self, _: &[[f32; 2]], _: &mut [u8]) -> Result<(), RenderError> {
            Ok(())
        }
        fn description(&self) -> String {
            self.0.to_string()
        }
    }

    fn no_gpu() -> Result<Box<dyn Renderer>, RenderError> {
        Err(RenderError::NoAdapter)
    }

    fn cpu() -> Box<dyn Renderer> {
        Box::new(Dummy("cpu"))
    }

    #[test]
    fn auto_falls_back_to_cpu_with_a_notice() {
        let mut message = None;
        let r = select(Backend::Auto, no_gpu, cpu, |m| {
            message = Some(m.to_string())
        })
        .unwrap();
        assert_eq!(r.description(), "cpu");
        assert!(message.unwrap().contains("CPU renderer"));
    }

    #[test]
    fn gpu_backend_fails_without_adapter() {
        let err = select(Backend::Gpu, no_gpu, cpu, |_| {}).err().unwrap();
        assert!(err.to_string().contains("no compatible GPU adapter"));
    }

    #[test]
    fn auto_uses_gpu_when_available() {
        let gpu = || Ok(Box::new(Dummy("gpu")) as Box<dyn Renderer>);
        let r = select(Backend::Auto, gpu, cpu, |_| panic!("no notice expected")).unwrap();
        assert_eq!(r.description(), "gpu");
    }

    #[test]
    fn flood_steps_for_full_hd() {
        assert_eq!(
            flood_steps(1920, 1080),
            [1024, 512, 256, 128, 64, 32, 16, 8, 4, 2, 1, 2, 1]
        );
        assert_eq!(flood_steps(2, 2), [1, 2, 1]);
    }
}
