//! Enhanced: a misted pane of the player's bus spreads a small, very bright glint behind it
//! into a soft patch, not into a disc of sharp copies of the glint (post.wgsl `misted`).
//!
//! The lobe used to average the picture tap by tap with no bound: the sun on a far car's
//! windscreen, dozens of times brighter than white and a few pixels wide, lit every pixel
//! whose spiral of 24 taps had one tap on it - a disc of bright dots round the car, which
//! ran together into the plain patch only once the car came close.
//!
//! The tone-mapping pass alone, on a picture made for it: a dark street with one glint of
//! a few pixels, the whole picture behind a misted pane, no glow and an exposure of one.

use omsi_render::testing::internals::*;

const SIZE: u32 = 200;
/// The glint's light, in the picture's pre-exposed terms (white is 1).
const GLINT: f32 = 60.0;
const STREET: f32 = 0.05;
/// The mask's misting (`MIST_MASK`: a pane fully misted).
const MISTED: u8 = 61;

fn device() -> (wgpu::Device, wgpu::Queue) {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .expect("graphics adapter");
    pollster::block_on(adapter.request_device(&Default::default())).expect("device")
}

/// An f32 as a half float (the values here are plain normal numbers or zero).
fn half(v: f32) -> u16 {
    if v == 0.0 {
        return 0;
    }
    let b = v.to_bits();
    let exp = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let man = (b >> 13) & 0x3ff;
    ((exp as u32) << 10 | man) as u16
}

fn texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    (w, h): (u32, u32),
    bytes: &[u8],
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    };
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &t,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bytes.len() as u32 / h),
            rows_per_image: Some(h),
        },
        size,
    );
    t.create_view(&Default::default())
}

/// An HDR picture (`HDR_FORMAT`) from linear grey values, row by row.
fn hdr(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    (w, h): (u32, u32),
    v: &[f32],
) -> wgpu::TextureView {
    let mut bytes = Vec::with_capacity(v.len() * 8);
    for &x in v {
        for c in [x, x, x, 1.0] {
            bytes.extend_from_slice(&half(c).to_le_bytes());
        }
    }
    texture(device, queue, HDR_FORMAT, (w, h), &bytes)
}

/// The tone-mapped picture (linear, 0..1) of `picture` behind a pane misted by `mist`.
fn tone_mapped(picture: &[f32], mist: u8) -> Vec<f32> {
    let (device, queue) = device();
    let out_format = wgpu::TextureFormat::Rgba8Unorm;
    let post = post_pipelines(&device, out_format, HDR_FORMAT);
    let size = (SIZE, SIZE);
    let src = hdr(&device, &queue, size, picture);
    let no_glow = hdr(
        &device,
        &queue,
        (SIZE / 2, SIZE / 2),
        &vec![0.0; (SIZE * SIZE / 4) as usize],
    );
    // (the adapted metering, read only with p.c.x on, which stays 0 here)
    let adapt = hdr(&device, &queue, (1, 1), &[1.0]);
    let mask = texture(
        &device,
        &queue,
        MASK_FORMAT,
        size,
        &[mist, 0, 0, 255].repeat((SIZE * SIZE) as usize),
    );
    // glow, metering and night vision off; an exposure of one; no tone contrast
    let pu = PostUniform {
        a: [0.0, 0.0, 0.0, 1.0],
        b: [0.0; 4],
        c: [0.0, 0.0, 1.0, 0.0],
        d: [0.0, 0.0, 0.0, 1.0],
    };
    queue.write_buffer(&post.post_buf, 0, bytemuck::bytes_of(&pu));
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &post.post_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: post.post_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&src),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&post.post_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&no_glow),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&adapt),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(&mask),
            },
        ],
    });
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: out_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let row = SIZE * 4;
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * SIZE) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&post.tonemap);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &read,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(SIZE),
            },
        },
        target.size(),
    );
    queue.submit([enc.finish()]);
    let slice = read.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.expect("read back"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let data = slice.get_mapped_range();
    // (the tone mapping writes the decoded value into a plain 8-bit target)
    data.chunks(4).map(|p| p[1] as f32 / 255.0).collect()
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_misted_pane_spreads_a_glint_into_a_patch_not_a_disc_of_dots() {
    let c = (SIZE / 2) as i32;
    let mut picture = vec![STREET; (SIZE * SIZE) as usize];
    for y in c - 1..=c {
        for x in c - 2..=c + 2 {
            picture[(y as u32 * SIZE + x as u32) as usize] = GLINT;
        }
    }
    let clear = tone_mapped(&picture, 0);
    let misted = tone_mapped(&picture, MISTED);
    // the ring round the glint inside the lobe (dims.y x 0.025 = 5 px at this size, the
    // spiral's outer taps up to there), past the glint's own few pixels
    let ring: Vec<f32> = (0..SIZE as i32)
        .flat_map(|y| (0..SIZE as i32).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let r = (((x - c) * (x - c) + (y - c) * (y - c)) as f32).sqrt();
            (3.5..=5.5).contains(&r)
        })
        .map(|(x, y)| misted[(y as u32 * SIZE + x as u32) as usize])
        .collect();
    let street = clear[0];
    let brightest = ring.iter().cloned().fold(0.0, f32::max);
    eprintln!("street {street}, ring brightest {brightest}");
    assert!(
        brightest < 0.3,
        "a misted pane copies the glint onto the pixels whose taps land on it: {brightest}"
    );
}
