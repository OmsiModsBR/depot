//! The numbers a frame leaves behind: GPU time per pass (OMSI_GPU_TIMERS).

use crate::gpu::{catch, GPU_TIMER_PASSES};
use crate::lighting::ExposureLog;
use std::sync::Arc;

/// GPU time per render pass from timestamp queries (OMSI_GPU_TIMERS). One frame is timed
/// at a time: its readback has to arrive before the next one is measured. The passes
/// partition the frame: each counts from the end of the one the GPU finished before it, so
/// untimed passes are in the next timed one's figure and the figures add up to
/// "(all passes)".
pub struct GpuTimers {
    pub set: wgpu::QuerySet,
    pub resolve: wgpu::Buffer,
    pub read: wgpu::Buffer,
    /// The passes of the frame being read back, in query order.
    pub pending: Vec<&'static str>,
    /// The frame's passes are timed, their stamps not yet resolved (see `collect_gpu_timers`).
    pub unresolved: bool,
    pub waiting: bool,
    pub ready: Arc<std::sync::atomic::AtomicBool>,
    /// The passes are timed now: always with OMSI_GPU_TIMERS, else while the game asks
    /// (`Renderer::set_pass_timing`, developer mode).
    pub on: bool,
    /// pass → (seconds, frames)
    pub totals: std::collections::BTreeMap<&'static str, (f64, u32)>,
}

impl GpuTimers {
    /// Take in the pass times of the last timed frame once its readback has arrived.
    pub fn collect(&mut self, period: f64) {
        let t = self;
        if !t.waiting || !t.ready.swap(false, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let n = t.pending.len() * 2;
        {
            let view = t.read.slice(0..n as u64 * 8).get_mapped_range();
            let stamps: &[u64] = bytemuck::cast_slice(&view[..n * 8]);
            // The passes in the order the GPU finished them, each counted from where the one
            // before it ended (the untimed passes in between go to the next timed one). A
            // tile-based GPU takes a pass's first stamp when its vertex stage starts, well
            // before the pass in front of it has finished its fragments: measured from their
            // own first stamps the post passes of the enhanced path overlapped and added up
            // to 25 ms of a 10 ms frame.
            if crate::gpu::debug().gpu_timers_raw {
                log::info!(
                    "gpu stamps: {:?}",
                    t.pending
                        .iter()
                        .enumerate()
                        .map(|(k, label)| (*label, stamps[k * 2], stamps[k * 2 + 1]))
                        .collect::<Vec<_>>()
                );
            }
            let mut order: Vec<(u64, u64, &'static str)> = t
                .pending
                .iter()
                .enumerate()
                .map(|(k, label)| (stamps[k * 2], stamps[k * 2 + 1], *label))
                .filter(|(a, b, _)| *b >= *a && *b > 0)
                .collect();
            order.sort_by_key(|(_, b, _)| *b);
            let mut prev: Option<u64> = None;
            for (a, b, label) in &order {
                let from = prev.unwrap_or(*a);
                let e = t.totals.entry(label).or_default();
                e.0 += b.saturating_sub(from) as f64 * period * 1e-9;
                e.1 += 1;
                prev = Some(*b);
            }
            if let (Some(first), Some(last)) = (order.iter().map(|o| o.0).min(), order.last()) {
                let e = t.totals.entry("(all passes)").or_default();
                e.0 += last.1.saturating_sub(first) as f64 * period * 1e-9;
                e.1 += 1;
            }
        }
        t.read.unmap();
        t.waiting = false;
    }
}

impl GpuTimers {
    /// Timers on `device` when its passes are to be timed: OMSI_GPU_TIMERS, or the game's
    /// `RenderOptions::pass_timers` (`allowed`).
    pub fn new(device: &wgpu::Device, allowed: bool) -> Option<GpuTimers> {
        if !(crate::gpu::debug().gpu_timers || allowed)
            || !device.features().contains(wgpu::Features::TIMESTAMP_QUERY)
        {
            return None;
        }
        let set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("pass timers"),
            ty: wgpu::QueryType::Timestamp,
            count: GPU_TIMER_PASSES * 2,
        });
        let size = (GPU_TIMER_PASSES as u64 * 16).div_ceil(wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT)
            * wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT;
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pass timers"),
            size,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pass timers read"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Some(GpuTimers {
            set,
            resolve,
            read,
            pending: Vec::new(),
            unresolved: false,
            waiting: false,
            ready: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            on: crate::gpu::debug().gpu_timers,
            totals: Default::default(),
        })
    }
}

impl Diagnostics {
    /// Take in the pass times of the last timed frame once its readback has arrived.
    pub fn collect_gpu_timers(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        // (no timer is on and none has a frame in flight: nothing to ask the driver)
        if !self
            .gpu_timers
            .iter()
            .flatten()
            .any(|t| t.on || t.waiting || t.unresolved)
        {
            return;
        }
        // (DirectX 12 asks the driver, and a removed device's answer is a panic in wgpu-hal:
        // no times then - the frame sees the device lost)
        let Some(period) = catch(|| queue.get_timestamp_period() as f64) else {
            return;
        };
        for t in self.gpu_timers.iter_mut().flatten() {
            t.collect(period);
            // The last frame's stamps are read in a command buffer of their own, submitted
            // after that frame's: resolved in the frame's own buffer, the end stamp of its
            // last pass was often not written yet (Metal) and read as a stale number.
            if t.unresolved {
                t.unresolved = false;
                let n = t.pending.len() as u32 * 2;
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("pass timers"),
                });
                enc.resolve_query_set(&t.set, 0..n, &t.resolve, 0);
                enc.copy_buffer_to_buffer(&t.resolve, 0, &t.read, 0, n as u64 * 8);
                queue.submit([enc.finish()]);
                let ready = t.ready.clone();
                t.read.map_async(wgpu::MapMode::Read, .., move |r| {
                    ready.store(r.is_ok(), std::sync::atomic::Ordering::Relaxed)
                });
                t.waiting = true;
            }
        }
    }
}

/// What the renderer measures and logs about itself.
/// What the GPU took for one pass so far (`Renderer::gpu_pass_totals`): the sums only grow,
/// so what a span of time took is the difference of two of them.
#[derive(Clone, Debug, PartialEq)]
pub struct PassTotal {
    /// The pass; the mirrors' passes are named "mirrors: ...", the whole frame
    /// "(all passes)".
    pub name: String,
    /// Seconds in all, over the frames timed.
    pub secs: f64,
    /// How many frames timed it.
    pub frames: u32,
}

pub struct Diagnostics {
    /// OMSI_DEBUG_EXPOSURE: the adapted metering read back now and then, and logged.
    pub exposure_log: Option<ExposureLog>,
    /// GPU time per pass (OMSI_GPU_TIMERS, when the device has timestamp queries): the
    /// mirrors and the window's picture apart, each timed on its own.
    pub gpu_timers: [Option<GpuTimers>; 2],
    pub profiling: bool,
    pub draw_audit_at: std::time::Instant,
}

impl Diagnostics {
    /// The GPU timers and the exposure log, when asked for (`pass_timers`: the game may ask
    /// for its passes to be timed, `RenderOptions::pass_timers`).
    pub fn new(device: &wgpu::Device, pass_timers: bool) -> Self {
        let gpu_timers = [
            GpuTimers::new(device, pass_timers),
            GpuTimers::new(device, pass_timers),
        ];
        Self {
            exposure_log: ExposureLog::new(device),
            gpu_timers,
            profiling: crate::gpu::debug().profile,
            draw_audit_at: std::time::Instant::now(),
        }
    }
}
