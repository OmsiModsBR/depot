//! The frame's pace: how many VR mirror pictures a frame draws, the texture budget after
//! the card ran out of memory, and the render scale's steps. Pure rules, no world or window.

/// Consume the VR redraw budget without updating a mirror twice in one frame.
/// Negative rates request every mirror each frame; zero freezes immediately.
pub fn vr_mirror_updates(budget: &mut f32, dt: f32, rate: f32, mirrors: usize) -> usize {
    if mirrors == 0 || rate == 0.0 {
        *budget = 0.0;
        return 0;
    }
    if rate < 0.0 {
        *budget = 0.0;
        return mirrors;
    }
    // Keep only a frame's worth of work after a stall, with the fractional
    // credit carried forward for rates below the game's frame rate.
    *budget = (*budget + dt.clamp(0.0, 0.1) * rate).min(mirrors as f32 + 0.5);
    let updates = (budget.floor() as usize).min(mirrors);
    *budget -= updates as f32;
    updates
}

/// The textures' budget (bytes) after the card ran out of memory with `now` (0 = none yet):
/// 600 MB to start with, then three fifths of it each time, never under 300 MB.
pub fn reduced_texture_budget(now: u64) -> u64 {
    if now == 0 {
        600_000_000
    } else {
        (now * 3 / 5).max(300_000_000)
    }
}

pub fn render_scale_step(fps: f32, slow_frame_wait_share: f32) -> f32 {
    // (three levels, far apart, and a wide band between going down and up again: every
    // step makes the picture's targets anew - hundreds of MB with MSAA and HDR - and a
    // scale that went up and down by 5 % every two seconds stuttered at each change and
    // filled the card's memory with the old ones until the driver gave up)
    if fps < 40.0 && slow_frame_wait_share >= 0.4 {
        -0.15
    } else if fps > 58.0 || slow_frame_wait_share < 0.2 {
        0.15
    } else {
        0.0
    }
}
