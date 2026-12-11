//! Timing the passes on the game's request (developer mode's Perf page): a renderer opened
//! with `RenderOptions::pass_timers` times no pass until `set_pass_timing(true)`, times them while
//! it is on, and stops when it is switched off again.
//!
//! Needs a graphics adapter that has timestamp queries (a software one may have them):
//!
//! ```text
//! cargo test -p omsi-render --test pass_timing -- --ignored --nocapture
//! ```

use glam::DVec3;
use omsi_render::{Camera, Lighting, RenderOptions, Renderer};

/// The frames each pass was timed in, summed over the passes.
fn timed(r: &Renderer) -> u32 {
    r.gpu_pass_totals()
        .unwrap_or_default()
        .iter()
        .map(|p| p.frames)
        .sum()
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn the_passes_are_timed_only_while_the_game_asks() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(mut r) = pollster::block_on(Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        RenderOptions {
            msaa: 1,
            ssao: false,
            shadow_size: 1024,
            fxaa: false,
            render_scale: 1.0,
            pass_timers: true,
            ..Default::default()
        },
    )) else {
        eprintln!("no graphics adapter: skipped");
        return;
    };
    if !r.can_time_passes() {
        eprintln!("the adapter has no timestamp queries: skipped");
        return;
    }
    let mut scene = r.new_scene();
    let camera = Camera {
        position: DVec3::new(0.0, 0.0, 2.0),
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        fov_deg: 60.0,
        near: 0.1,
        far: 2000.0,
    };
    let lighting = Lighting {
        shadows: false,
        ..Default::default()
    };
    let mut frames = |r: &mut Renderer, n: usize| {
        for _ in 0..n {
            r.render_to_image(&mut scene, 64, 64, &camera, &lighting)
                .unwrap();
        }
    };
    // not asked: nothing is timed
    frames(&mut r, 6);
    assert_eq!(timed(&r), 0);
    // asked: the passes are timed (one frame at a time)
    r.set_pass_timing(true);
    frames(&mut r, 8);
    let on = timed(&r);
    assert!(on > 0, "no pass was timed");
    // no longer asked: what was in flight is taken in, then nothing more
    r.set_pass_timing(false);
    frames(&mut r, 4);
    let after = timed(&r);
    frames(&mut r, 6);
    assert_eq!(timed(&r), after);
}
