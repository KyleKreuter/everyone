// SPDX-License-Identifier: GPL-3.0-or-later
//! Rendering a timeline and handing the frames to a sink on a separate thread.

use std::sync::Arc;

use crossbeam_channel::bounded;

use crate::export::{ExportError, FrameSink};
use crate::render::RenderError;
use crate::timeline::Timeline;

/// Number of frames that may wait for the writer thread.
const QUEUE: usize = 4;

/// Errors of the frame pipeline.
#[derive(Debug, thiserror::Error)]
pub enum PipelineError {
    /// Rendering a frame failed.
    #[error(transparent)]
    Render(#[from] RenderError),
    /// Writing a frame failed.
    #[error(transparent)]
    Export(#[from] ExportError),
}

/// Renders every frame of `timeline` with `render` and writes it to `sink`.
///
/// `render` receives a motion frame index and fills an RGBA8 buffer. Consecutive output
/// frames that show the same motion frame are rendered once. `progress` is called with
/// the number of output frames handed to the writer.
pub fn run(
    mut render: impl FnMut(u32, &mut [u8]) -> Result<(), RenderError>,
    timeline: &Timeline,
    frame_bytes: usize,
    sink: Box<dyn FrameSink>,
    mut progress: impl FnMut(usize),
) -> Result<(), PipelineError> {
    let (tx, rx) = bounded::<Arc<Vec<u8>>>(QUEUE);
    let writer = std::thread::spawn(move || -> (Box<dyn FrameSink>, Result<(), ExportError>) {
        let mut sink = sink;
        for frame in rx {
            if let Err(err) = sink.write_frame(&frame) {
                return (sink, Err(err));
            }
        }
        (sink, Ok(()))
    });

    let mut render_result = Ok(());
    let mut previous: Option<(u32, Arc<Vec<u8>>)> = None;
    for (index, &motion_frame) in timeline.frames.iter().enumerate() {
        let frame = match &previous {
            Some((m, frame)) if *m == motion_frame => Arc::clone(frame),
            _ => {
                let mut buffer = vec![0u8; frame_bytes];
                if let Err(err) = render(motion_frame, &mut buffer) {
                    render_result = Err(err);
                    break;
                }
                let frame = Arc::new(buffer);
                previous = Some((motion_frame, Arc::clone(&frame)));
                frame
            }
        };
        if tx.send(frame).is_err() {
            // The writer stopped because of an error; it is reported below.
            break;
        }
        progress(index + 1);
    }
    drop(tx);

    let (sink, write_result) = writer.join().expect("writer thread panicked");
    match (render_result, write_result) {
        (Ok(()), Ok(())) => Ok(sink.finish()?),
        (Err(err), _) => {
            sink.abort();
            Err(err.into())
        }
        (Ok(()), Err(err)) => {
            sink.abort();
            Err(err.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Renderer;
    use crate::timeline::TimelineOptions;
    use std::sync::Mutex;

    struct CountingRenderer(Arc<Mutex<usize>>);

    impl Renderer for CountingRenderer {
        fn render(&mut self, t: f32, out: &mut [u8]) -> Result<(), RenderError> {
            *self.0.lock().unwrap() += 1;
            out.fill((t * 255.0) as u8);
            Ok(())
        }
        fn render_positions(&mut self, _: &[[f32; 2]], _: &mut [u8]) -> Result<(), RenderError> {
            unreachable!()
        }
        fn description(&self) -> String {
            "counting".into()
        }
    }

    struct CollectSink(Arc<Mutex<Vec<u8>>>);

    impl FrameSink for CollectSink {
        fn write_frame(&mut self, rgba: &[u8]) -> Result<(), ExportError> {
            self.0.lock().unwrap().push(rgba[0]);
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<(), ExportError> {
            Ok(())
        }
        fn abort(self: Box<Self>) {}
    }

    fn run_timeline(options: TimelineOptions) -> (usize, Vec<u8>) {
        let renders = Arc::new(Mutex::new(0));
        let frames = Arc::new(Mutex::new(Vec::new()));
        let timeline = Timeline::new(&options);
        let mut renderer = CountingRenderer(Arc::clone(&renders));
        run(
            |f, out| renderer.render(timeline.time(f), out),
            &timeline,
            4,
            Box::new(CollectSink(Arc::clone(&frames))),
            |_| {},
        )
        .unwrap();
        let renders = *renders.lock().unwrap();
        let frames = frames.lock().unwrap().clone();
        (renders, frames)
    }

    #[test]
    fn default_timeline_writes_300_frames_and_renders_holds_once() {
        let (renders, frames) = run_timeline(TimelineOptions::default());
        assert_eq!(frames.len(), 300);
        assert_eq!(renders, 240);
        assert_eq!(frames[0], 0);
        assert_eq!(frames[299], 255);
    }

    #[test]
    fn boomerang_writes_539_frames() {
        let (_, frames) = run_timeline(TimelineOptions {
            boomerang: true,
            ..Default::default()
        });
        assert_eq!(frames.len(), 539);
        assert_eq!(frames.first(), frames.last());
    }

    struct FailingSink;

    impl FrameSink for FailingSink {
        fn write_frame(&mut self, _: &[u8]) -> Result<(), ExportError> {
            Err(ExportError::Ffmpeg {
                status: "exit status: 1".into(),
                log: "boom".into(),
            })
        }
        fn finish(self: Box<Self>) -> Result<(), ExportError> {
            panic!("finish must not be called after an error")
        }
        fn abort(self: Box<Self>) {}
    }

    #[test]
    fn writer_errors_stop_the_pipeline() {
        let timeline = Timeline::new(&TimelineOptions::default());
        let mut renderer = CountingRenderer(Arc::new(Mutex::new(0)));
        let err = run(
            |f, out| renderer.render(timeline.time(f), out),
            &timeline,
            4,
            Box::new(FailingSink),
            |_| {},
        )
        .unwrap_err();
        assert!(err.to_string().contains("boom"));
    }
}
