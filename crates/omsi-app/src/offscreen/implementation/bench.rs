//! `OMSI_BENCH`: the offscreen run's final picture drawn again and timed.

use crate::gameplay::player::Player;
use crate::output::render_mirrors;
use crate::world::scene::World;
use omsi_render::{Camera, Lighting, Renderer, Scene};
use std::time::Instant;

/// OMSI_BENCH=n: the final picture drawn n more times as a window frame would be (one
/// mirror, then the view), with the median CPU time of the drawing calls and of the wait
/// for the GPU - medians shrug off what else the machine is doing
pub(crate) fn bench(
    renderer: &mut Renderer,
    scene: &mut Scene,
    world: &World,
    player_ref: Option<&Player>,
    camera: &Camera,
    lighting: &Lighting,
    (w, h): (u32, u32),
) {
    if let Some(n) = omsi_cfg::flags::BENCH.number::<usize>() {
        let target = renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bench"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: renderer.format(),
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let (mut cpu, mut gpu) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for k in 0..n {
            let t = Instant::now();
            if let Some(p) = player_ref {
                render_mirrors(renderer, scene, world, p, lighting, Some(k), None);
            }
            renderer.render(scene, &view, w, h, camera, lighting);
            let drawn = t.elapsed().as_secs_f64();
            let t = Instant::now();
            let _ = renderer.wait_gpu(None);
            cpu.push(drawn * 1000.0);
            gpu.push(t.elapsed().as_secs_f64() * 1000.0);
            if omsi_cfg::flags::BENCH_FRAMES.is_set() {
                log::info!(
                    "bench frame {k}: drawing {:.2} ms, GPU wait {:.2} ms",
                    drawn * 1000.0,
                    gpu[k]
                );
            }
        }
        let median = |v: &mut Vec<f64>| {
            v.sort_by(|a, b| a.total_cmp(b));
            v.get(v.len() / 2).copied().unwrap_or(0.0)
        };
        let total: Vec<f64> = cpu.iter().zip(&gpu).map(|(a, b)| a + b).collect();
        let worst = total.iter().copied().fold(0.0f64, f64::max);
        let mean = total.iter().sum::<f64>() / total.len().max(1) as f64;
        log::info!(
            "bench: {n} frames of {w}x{h}: drawing {:.2} ms, GPU wait {:.2} ms (medians), frame mean {mean:.2} ms, worst {worst:.2} ms",
            median(&mut cpu),
            median(&mut gpu)
        );
        for (k, v) in renderer.stats.borrow().iter() {
            log::info!("bench stage {k:18}: {:.2} ms/frame", v / n as f64 * 1000.0);
        }
        for (k, v) in renderer.counts.borrow().iter() {
            log::info!("bench count {k}: {:.0} a frame", v / n as f64);
        }
        // (each pass from the end of the one before it; the mirrors' frames on their own)
        for (pass, ms, frames) in renderer.gpu_pass_times() {
            log::info!("bench gpu pass {pass:12}: {ms:.2} ms ({frames} frames measured)");
        }
    }
}
