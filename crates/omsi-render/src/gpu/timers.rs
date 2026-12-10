//! Timing render passes (OMSI_GPU_TIMERS): the timestamp writes of a timed pass.

pub const GPU_TIMER_PASSES: u32 = 16;

/// The game asked for its passes to be timeable without OMSI_GPU_TIMERS (developer mode, see
/// [`allow_pass_timers`]).
static PASS_TIMERS_ALLOWED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Let the renderers opened from now on time their passes when the game asks
/// (`Renderer::set_pass_timing`): the device is opened with timestamp queries where the
/// adapter has them, and no pass is timed until timing is switched on. The game asks for it
/// in developer mode only; OMSI_GPU_TIMERS times every pass from the start, as before.
pub fn allow_pass_timers() {
    PASS_TIMERS_ALLOWED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether [`allow_pass_timers`] was called.
pub fn pass_timers_allowed() -> bool {
    PASS_TIMERS_ALLOWED.load(std::sync::atomic::Ordering::Relaxed)
}

/// The timestamp writes of the next timed pass (none when this frame is not timed).
pub fn pass_timer<'a>(
    set: Option<&'a wgpu::QuerySet>,
    timed: &mut Vec<&'static str>,
    label: &'static str,
) -> Option<wgpu::RenderPassTimestampWrites<'a>> {
    let set = set?;
    if timed.len() as u32 >= GPU_TIMER_PASSES {
        return None;
    }
    let i = timed.len() as u32 * 2;
    timed.push(label);
    Some(wgpu::RenderPassTimestampWrites {
        query_set: set,
        beginning_of_pass_write_index: Some(i),
        end_of_pass_write_index: Some(i + 1),
    })
}
