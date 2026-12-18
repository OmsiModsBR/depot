//! The offscreen run's frame, step by step: each step is one part of the frame, in the order
//! the run takes them, reading what the run fixed at its start (`RunInputs`).

use crate::frame::domain::session::Session;
use crate::frame::session;
use crate::gameplay::humans;
use crate::gameplay::player::Player;
use crate::gameplay::traffic;
use crate::gameplay::traffic_link::traffic_inputs;
use crate::offscreen::domain::run_inputs::RunInputs;
use crate::offscreen::implementation::run::triple_extent;
use crate::output::{follow_camera, follow_id};
use crate::weather::weather_setup::{cloud_drift_at, weather_lighting};
use anyhow::Result;
use omsi_render::{Camera, Renderer, Scene};

/// The traffic: the cars told what the player sees, put around the camera or the player every
/// 60 frames (with `OMSI_POPULATION_SHOTS`, a picture of each car put in view), the
/// timetable's trips sent out, the lights and the step itself.
pub(crate) fn traffic(
    inputs: &RunInputs,
    session: &mut Session,
    player: &mut Option<Player>,
    renderer: &mut Renderer,
    scene: &mut Scene,
    i: usize,
    t_s: f32,
) -> Result<()> {
    let RunInputs {
        args,
        out,
        settings,
        graphics,
        world,
        camera,
        center,
        envir,
        weather,
        precip,
        run_clock,
        dt,
        size: (w, h),
        ..
    } = *inputs;
    if let Some(t) = session.traffic.as_mut() {
        // the camera the snapshots are taken with is the player's eye for the traffic
        let view_cam = match follow_id(args, Some(&*t)).and_then(|id| follow_camera(Some(&*t), id))
        {
            Some(c) => c,
            None => match player.as_ref() {
                Some(p) if args.cam.is_none() && args.view != "free" && args.follow.is_none() => {
                    p.camera(&args.view, camera)
                }
                _ => Camera {
                    position: camera.position,
                    yaw: camera.yaw,
                    pitch: camera.pitch,
                    roll: camera.roll,
                    fov_deg: camera.fov_deg,
                    near: camera.near,
                    far: camera.far,
                },
            },
        };
        traffic_inputs(
            t,
            Some(&view_cam),
            w as f64 / h.max(1) as f64,
            triple_extent(settings, &view_cam, w, h),
            weather.fog.0 as f64,
            run_clock,
            session.humans.as_ref(),
            player.as_ref(),
            &renderer.options,
        );
        if i % 60 == 0 {
            // (following a car, the population goes with the camera)
            let pc = if args.follow.is_some() {
                view_cam.position
            } else {
                center
            };
            t.populate(world, renderer, scene, pc);
            // (what the window does every frame: cars that parked become parked objects,
            // released vehicles go back to the world)
            t.sync(world, renderer, scene);
            // `OMSI_POPULATION_SHOTS=1` (with OMSI_DEBUG_POPULATION): a picture from the
            // viewer whenever a car was put inside its frustum (behind something), with
            // where on the picture it stands - to see that it really is hidden
            let framed = std::mem::take(&mut t.framed_spawns);
            if !framed.is_empty() && omsi_cfg::flags::POPULATION_SHOTS.is_set() {
                t.sync(world, renderer, scene);
                if let Some(p) = player.as_mut() {
                    p.sync_transforms(
                        renderer,
                        scene,
                        matches!(args.view.as_str(), "driver" | "pax"),
                    );
                    p.sync_driver(
                        renderer,
                        scene,
                        1.0 / 30.0,
                        settings.driver,
                        args.view == "driver",
                    );
                }
                let daylight = omsi_sim::Daylight::compute(run_clock, envir);
                let lighting = weather_lighting(
                    &daylight,
                    weather,
                    precip,
                    cloud_drift_at(weather, run_clock.time),
                    0.0,
                    settings.shadows,
                    graphics,
                );
                let pixels = renderer.render_to_image(scene, w, h, &view_cam, &lighting)?;
                let path = out.with_file_name(format!(
                    "{}_spawn_{t_s:.0}.png",
                    out.file_stem().and_then(|s| s.to_str()).unwrap_or("snap")
                ));
                image::save_buffer(&path, &pixels, w, h, image::ColorType::Rgba8)?;
                let f = view_cam.forward();
                let r = view_cam.right();
                let u = r.cross(f);
                let tan_y = (view_cam.fov_deg * 0.5).to_radians().tan();
                let tan_x = tan_y * w as f32 / h as f32;
                for (id, pos) in framed {
                    let rel = (pos - view_cam.position).as_vec3() + glam::Vec3::new(0.0, 0.0, 0.8);
                    let z = rel.dot(f);
                    let px = w as f32 * 0.5 * (1.0 + rel.dot(r) / (z * tan_x));
                    let py = h as f32 * 0.5 * (1.0 - rel.dot(u) / (z * tan_y));
                    log::info!("population shot {}: car {id} appeared at pixel ({px:.0}, {py:.0}), {z:.0} m ahead", path.display());
                }
            }
        }
        if let Some(s) = session.schedule.as_mut() {
            // at start, pick up trips that left within the last 20 minutes (a few per
            // frame until they are all out, as the window does)
            if i % 60 == 0 || s.pending() > 0 {
                // no timetable vehicle is put into the player's bus or a LAN player's
                t.keep_clear = player
                    .as_ref()
                    .map(|p| traffic::vehicle_bodies(&p.vehicle))
                    .unwrap_or_default();
                s.tick(
                    world,
                    t,
                    renderer,
                    scene,
                    t.day_time,
                    if i == 0 { 20.0 * 60.0 } else { 2.5 },
                );
            }
        }
        let daylight = omsi_sim::Daylight::compute(run_clock, envir);
        session::traffic_lights(t, daylight, session::gloomy(weather));
        session::traffic_others(t, player.as_ref(), &[]);
        session::traffic_step(t, world, player.as_ref(), dt, None);
        if let Some(p) = player.as_mut() {
            p.vehicle.dynamic_boxes = t.boxes(p.vehicle.position, 80.0);
        }
    }
    Ok(())
}

/// The people on foot and the passengers: their clock and the delay they complain about, the
/// stops around the player filled every 60 frames, the eye they must not be seen appearing in,
/// the step itself, the hand-over of the riders, the career's ticket counts, the people the
/// bus knocked down and the stop request.
pub(crate) fn people(
    inputs: &RunInputs,
    session: &mut Session,
    player: &mut Option<Player>,
    renderer: &Renderer,
    scene: &mut Scene,
    i: usize,
) {
    let RunInputs {
        args,
        settings,
        world,
        camera,
        envir,
        run_clock,
        view_aspect,
        dt,
        size: (w, h),
        ..
    } = *inputs;
    let size = (w, h);
    if let Some(h) = session.humans.as_mut() {
        // keep density and time_of_day up to date every tick, as app_events.rs does
        // (stop_target = enter_mean * density; without this it stays at the startup
        // value and the new formula returns 0 for the whole session when the map has
        // a low hourly density at the start time)
        session::people_clock(h, world, settings, run_clock, envir);
        // how late the duty's bus is, for the passengers' complaints, as the window sets it
        h.delay = session
            .duty
            .as_ref()
            .map(|d| d.delay(run_clock.time))
            .unwrap_or(0.0);
        // populate stops near every LAN player every 2 seconds, as app_events.rs
        // does every 2 s near the local player.  At startup `center` is ZERO (no
        // player bus on a headless server), so stops on the actual map – which can
        // be thousands of metres away – fall outside the 600 m filter in
        // `populate_with` and are never seeded without this loop.
        if i % 60 == 0 {
            let remote_centers: Vec<glam::DVec3> = Vec::new();
            let player_centers: Vec<glam::DVec3> = remote_centers
                .into_iter()
                .chain(player.as_ref().map(|p| p.vehicle.position))
                .collect();
            for c in &player_centers {
                h.populate(world, renderer, scene, *c);
            }
            // also update which stops the LAN players are near
            h.lan_centers = player_centers;
        }
        // what the passengers must not be seen appearing in front of
        let followed = session
            .traffic
            .as_ref()
            .and_then(|t| follow_id(args, Some(t)).and_then(|id| follow_camera(Some(t), id)));
        let eye_cam = match player.as_ref() {
            _ if followed.is_some() => followed.unwrap(),
            Some(p) if args.cam.is_none() && args.view != "free" && args.follow.is_none() => {
                p.camera(&args.view, camera)
            }
            _ => Camera {
                position: camera.position,
                yaw: camera.yaw,
                pitch: camera.pitch,
                roll: camera.roll,
                fov_deg: camera.fov_deg,
                near: camera.near,
                far: camera.far,
            },
        };
        h.eye = Some(
            humans::Eye::of(&eye_cam, view_aspect)
                .widened(triple_extent(settings, &eye_cam, size.0, size.1)),
        );
        h.set_sky_bodies(
            player.as_ref().map(|p| p.sky_bodies()).unwrap_or_default(),
            session.traffic.as_ref(),
        );
        h.set_duty(session.duty.as_ref());
        h.set_player_next_stop(
            session
                .duty
                .as_ref()
                .and_then(|d| d.trip().stops.get(d.next_stop)),
        );
        let took = h.tick(
            dt,
            world,
            player.as_ref().map(|p| &p.vehicle),
            session.traffic.as_ref(),
            renderer,
            scene,
        );
        session::people_after_tick(h, player.as_mut(), session.traffic.as_mut());
        if let Some(m) = h.take_message() {
            log::info!("HUD: {m}");
        }
        session::people_handover(h, world, renderer, scene, player.as_mut(), took);
        if h.tracing() {
            // OMSI_TRACE_PAX wants every frame as a window would draw it
            h.sync(renderer, scene, eye_cam.position);
        }
        session.career.tickets = (h.tickets_sold as i32, h.ticket_cash as f64);
        session.career.boarded = h.boarded as i32;
        session.career.served = h.served as i32;
        session.career.stepped_in = h.stepped_in as i32;
        session.career.content = h.content as i32;
        session.career.ticket_requests = h.ticket_requests as i32;
        session.career.ticket_points = h.ticket_points as i32;
        if let Some(p) = player.as_ref() {
            let hurt = h.run_over(&p.vehicle);
            if hurt > 0 {
                session.career.crashes[1] += hurt as i32;
                log::warn!("{hurt} pedestrian(s) knocked down");
            }
        }
        if std::mem::take(&mut h.stop_request) {
            if let Some(p) = player.as_mut() {
                p.vehicle.trigger("int_haltewunsch");
            }
        }
    }
}
