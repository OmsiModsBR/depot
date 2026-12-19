//! The offscreen run's frame, step by step: each step is one part of the frame, in the order
//! the run takes them, reading what the run fixed at its start (`RunInputs`).

use crate::core::cli::parse_time;
use crate::core::situation::start_clock;
use crate::frame::domain::session::Session;
use crate::frame::session;
use crate::gameplay::diagnostics::{log_physics, standing_reasons};
use crate::gameplay::humans;
use crate::gameplay::player::Player;
use crate::gameplay::traffic;
use crate::gameplay::traffic_link::{lay_down_poles, traffic_inputs};
use crate::offscreen::domain::run_inputs::RunInputs;
use crate::offscreen::implementation::run::{
    triple_extent, tyre_lows, vehicle_camera, DRIVE_EXTREMES,
};
use crate::output::{follow_camera, follow_id, look_of, offscreen_orbit};
use crate::weather::puddles;
use crate::weather::weather_setup::{cloud_drift_at, weather_lighting};
use crate::world::lights;
use anyhow::Result;
use glam::DVec3;
use omsi_geometry::util::{wrap_deg, wrap_deg_f32};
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

#[allow(clippy::too_many_arguments)]
/// The player's bus: the duty and the career, then, while `--drive` lasts, the timed
/// triggers, the pedals and the steering (the drive profile, `OMSI_DRIVE_PROFILE`,
/// `OMSI_AUTOPILOT`), the vehicle step and the rail drive, with the traces asked for
/// (`OMSI_DEBUG_VARS`, `OMSI_SUSP_TRACE`, `OMSI_WHEEL_TRACE`, the HUD's reasons for not
/// moving, the drive's extremes, `OMSI_TRACE_VARS`).
pub(crate) fn player(
    inputs: &RunInputs,
    session: &mut Session,
    player: &mut Option<Player>,
    renderer: &Renderer,
    scene: &mut Scene,
    wheel_worst: &mut Option<(DVec3, f64)>,
    last_reasons: &mut Vec<String>,
    snapshots_due: bool,
    i: usize,
) {
    let RunInputs {
        args,
        settings,
        world,
        dt,
        drive_frames,
        timed,
        drive_profile,
        drive_v0,
        physics_log,
        ..
    } = *inputs;
    // (the frame's time, as the run counts it)
    let t_s = i as f32 * dt;
    if let Some(player) = player.as_mut() {
        player.tick_startup(dt);
        if let Some(d) = session.duty.as_mut() {
            session::duty_begin(d, player, world);
            session::duty_update(
                d,
                player,
                parse_time(&args.time) + t_s as f64,
                &mut session.career,
                &mut session.journey,
                &args.root,
                world,
                None,
            );
            session::duty_after(d, player, world);
        }
        session.career.tick(
            dt,
            &player.vehicle,
            session.humans.as_ref().map(|h| h.riding()).unwrap_or(0),
        );
        let crash = std::mem::take(&mut player.vehicle.last_crash);
        if crash > 0.0 {
            session
                .career
                .crashed(crash, player.vehicle.motion().velocity_kmh() / 3.6);
            if let Some(h) = session.humans.as_mut() {
                h.bus_crashed();
            }
        }
        if i < drive_frames {
            for (name, at) in timed {
                if *at > t_s - dt && *at <= t_s {
                    // (a gate of a manual gearbox comes with the automatic clutch, as
                    // from the keys)
                    player.clutch_for_gate(name);
                    // (the game's door actions, `door_<n>` / `doors_all`, as a button
                    // pressed and let go)
                    if crate::gameplay::player::door_action(name).is_some() {
                        player.action(name, true);
                        player.action(name, false);
                    } else {
                        player.vehicle.trigger(name);
                    }
                }
            }
            player.axes.clutch = (player.axes.clutch - 0.7 * dt).max(0.0);
            // --drive test profile: full throttle, steering from --setvar drive_steer, brake after drive_brake_at
            let steer = args
                .setvar
                .as_ref()
                .and_then(|s| {
                    s.split(',').find_map(|kv| {
                        kv.strip_prefix("drive_steer=")
                            .and_then(|v| v.parse::<f32>().ok())
                    })
                })
                .unwrap_or(0.0);
            let brake_at = args
                .setvar
                .as_ref()
                .and_then(|s| {
                    s.split(',').find_map(|kv| {
                        kv.strip_prefix("drive_brake_at=")
                            .and_then(|v| v.parse::<f32>().ok())
                    })
                })
                .unwrap_or(f32::MAX);
            let throttle_from = args
                .setvar
                .as_ref()
                .and_then(|s| {
                    s.split(',').find_map(|kv| {
                        kv.strip_prefix("drive_throttle_from=")
                            .and_then(|v| v.parse::<f32>().ok())
                    })
                })
                .unwrap_or(0.0);
            // `drive_brake_until=S`: the foot on the brake until S, as a driver holds it
            // to select a gear (the Citaro's ZF/Voith D button wants the brake pressed)
            let brake_until = args
                .setvar
                .as_ref()
                .and_then(|s| {
                    s.split(',').find_map(|kv| {
                        kv.strip_prefix("drive_brake_until=")
                            .and_then(|v| v.parse::<f32>().ok())
                    })
                })
                .unwrap_or(0.0);
            let braking = t_s >= brake_at || t_s < brake_until;
            let throttle = if braking || t_s < throttle_from {
                0.0
            } else {
                1.0
            };
            let mut controls = omsi_sim::Controls {
                throttle,
                brake: if braking { 1.0 } else { 0.0 },
                steering: steer,
                ..Default::default()
            };
            if let Some(step) = drive_profile.iter().rev().find(|s| s[0] <= t_s) {
                controls = omsi_sim::Controls {
                    throttle: step[1],
                    brake: step[2],
                    steering: step[3],
                    ..Default::default()
                };
            }
            // OMSI_AUTOPILOT=<km/h>: the player's bus follows the road network's lanes at
            // that speed (a steering wheel on a pure-pursuit point 12 m ahead, a throttle
            // and brake on the speed) - to drive it round a map's roundabouts and bends
            // and see where it falls through or leaves the road; each lane taken is the
            // straightest on
            if let (Some(kmh), Some(net)) = (
                omsi_cfg::flags::AUTOPILOT.number::<f32>(),
                session.traffic.as_ref().map(|t| &t.net),
            ) {
                let v = &player.vehicle;
                let h = v.heading.to_radians();
                let fwd = DVec3::new(h.sin(), h.cos(), 0.0);
                let probe = v.position + fwd * 3.0;
                if let Some((mut lane, mut s, _)) =
                    net.nearest_lane(probe, omsi_sim::traffic::LaneKind::Street)
                {
                    // (the lane that runs our way)
                    let lh = net.lanes[lane].at(s).1 as f64;
                    let dh = wrap_deg(lh - v.heading);
                    if dh.abs() > 100.0 {
                        if let Some((l2, s2, _)) = (0..net.lanes.len())
                            .filter(|&k| net.lanes[k].kind == omsi_sim::traffic::LaneKind::Street)
                            .filter_map(|k| {
                                net.lanes[k].nearest_point(probe).map(|(s, d)| (k, s, d))
                            })
                            .filter(|(k, s, d)| {
                                *d < 6.0
                                    && wrap_deg(net.lanes[*k].at(*s).1 as f64 - v.heading).abs()
                                        < 80.0
                            })
                            .min_by(|a, b| a.2.total_cmp(&b.2))
                        {
                            lane = l2;
                            s = s2;
                        }
                    }
                    let mut ahead = 12.0f32;
                    loop {
                        let len = net.lanes[lane].length();
                        if s + ahead <= len || net.lanes[lane].next.is_empty() {
                            s = (s + ahead).min(len);
                            break;
                        }
                        ahead -= len - s;
                        let here = net.lanes[lane].at(len).1;
                        lane = *net.lanes[lane]
                            .next
                            .iter()
                            .min_by(|a, b| {
                                let da = wrap_deg_f32(net.lanes[**a].at(0.0).1 - here);
                                let db = wrap_deg_f32(net.lanes[**b].at(0.0).1 - here);
                                da.abs().total_cmp(&db.abs())
                            })
                            .unwrap();
                        s = 0.0;
                    }
                    let target = net.lanes[lane].at(s).0;
                    let d = (target - v.position).truncate();
                    let want = d.x.atan2(d.y).to_degrees();
                    let alpha = wrap_deg(want - v.heading) as f32;
                    let speed = v.motion().velocity_kmh();
                    controls.steering = (alpha / 30.0).clamp(-1.0, 1.0);
                    controls.throttle = ((kmh - speed) / 10.0).clamp(0.0, 1.0);
                    controls.brake = ((speed - kmh - 3.0) / 10.0).clamp(0.0, 1.0);
                }
            }
            player.tick_auto_shift(dt, controls.throttle, controls.brake);
            player.auto_clutch_bite(controls.throttle);
            controls.clutch = controls.clutch.max(player.axes.clutch);
            player.vehicle.set_controls(controls);
            if i == 0 {
                if let Some(v0) = drive_v0 {
                    player.vehicle.set_speed(v0 / 3.6);
                }
            }
            player.vehicle.update(dt);
            // OMSI_DEBUG_VARS with OMSI_DEBUG_VARS_EVERY=<s>: the variables through the drive
            if let (Some(list), Some(every)) = (
                omsi_cfg::flags::DEBUG_VARS.text(),
                omsi_cfg::flags::DEBUG_VARS_EVERY.number::<f32>(),
            ) {
                if (t_s / every).floor() != ((t_s - dt) / every).floor() {
                    let vals: Vec<String> = list
                        .split(',')
                        .map(str::trim)
                        .map(|v| format!("{v}={:.2}", player.vehicle.var(v).unwrap_or(f32::NAN)))
                        .collect();
                    log::info!("t={t_s:.1}: {}", vals.join(" "));
                }
            }
            // OMSI_JOINT_ANGLE=degrees: the rear section held at that angle to the front
            // one (the joint and its bellows seen bent, without driving a curve)
            if let Some(a) = omsi_cfg::flags::JOINT_ANGLE
                .text()
                .and_then(|v| v.trim().parse::<f64>().ok())
            {
                let v = &mut player.vehicle;
                let (pos, rot, heading) = (v.position, v.body_rotation(), v.heading);
                if let Some(t) = v.trailers.first_mut() {
                    let c = t.coupling_point(pos, rot);
                    let h = (heading + a).to_radians();
                    t.place_pivot(c - DVec3::new(h.sin(), h.cos(), 0.0) * t.pivot_length() as f64);
                }
            }
            crate::gameplay::rail_drive::frame(
                player,
                session.traffic.as_ref().map(|t| &t.net),
                world,
                dt,
            );
            // (the autopilot's log: where the bus is against the ground under it, twice a
            // second, and at once when the ground is not under it any more)
            if omsi_cfg::flags::AUTOPILOT.is_set() {
                let at = player.vehicle.position;
                let under = crate::world::scene::drive_probe(
                    &world.terrains,
                    &world.surfaces,
                    at.x,
                    at.y,
                    at.z + 1.5,
                )
                .below;
                let lost = under.is_none_or(|g| at.z < g - 0.6);
                if i % 15 == 0 || lost {
                    log::info!("autopilot t={t_s:.1} at ({:.1}, {:.1}, {:.2}) heading {:.0} {:.0} km/h, ground under {:?}{}", at.x, at.y, at.z, player.vehicle.heading, player.vehicle.motion().velocity_kmh(), under.map(|g| (g * 100.0).round() / 100.0), if lost { " FELL" } else { "" });
                }
            }
            // the driver's hands follow the wheel frame by frame (as in the window), so
            // that the snapshots show them where the hand-over-hand has got to
            if settings.driver && snapshots_due {
                player.sync_driver(renderer, scene, dt, true, false);
            }
            // OMSI_SUSP_TRACE=<csv>: every frame, the body's height and vertical speed and
            // each wheel's travel, load and the ground under it (bumps and hops)
            if let Some(path) = omsi_cfg::flags::SUSP_TRACE.text() {
                use std::io::Write;
                static TRACE: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
                let mut f = TRACE.lock().unwrap_or_else(|e| e.into_inner());
                if f.is_none() {
                    *f = std::fs::File::create(&path).ok();
                    if let Some(f) = f.as_mut() {
                        let _ = writeln!(
                            f,
                            "t,x,y,z,vz,kmh,wheel,compression,rate,load,ground_z,on_ground"
                        );
                    }
                }
                if let (Some(f), Some(rb)) = (f.as_mut(), player.vehicle.rigid()) {
                    for (k, w) in rb.wheels().iter().enumerate() {
                        let _ = writeln!(
                            f,
                            "{:.4},{:.2},{:.2},{:.4},{:.3},{:.1},{k},{:.4},{:.3},{:.0},{:.4},{}",
                            t_s,
                            rb.position().x,
                            rb.position().y,
                            rb.position().z,
                            rb.velocity().z,
                            player.vehicle.motion().velocity_kmh(),
                            w.compression(),
                            w.compression_rate(),
                            w.load(),
                            w.ground_z(),
                            w.on_ground() as u8
                        );
                    }
                }
            }
            // OMSI_WHEEL_TRACE: the deepest a drawn tyre goes into the road (or floats
            // over it), once a second while driving
            if omsi_cfg::flags::WHEEL_TRACE.is_set() {
                let lows = tyre_lows(&player.vehicle, world);
                if let Some((p, d)) = lows.iter().min_by(|a, b| a.1.total_cmp(&b.1)) {
                    *wheel_worst = match *wheel_worst {
                        Some((_, w)) if w <= *d => *wheel_worst,
                        _ => Some((*p, *d)),
                    };
                }
                if (t_s % 1.0) < dt {
                    if let Some((p, d)) = wheel_worst.take() {
                        log::info!("wheel trace t={t_s:.0}: deepest tyre {d:+.3} m at ({:.1}, {:.1}, {:.2}), {:.0} km/h", p.x, p.y, p.z, player.vehicle.motion().velocity_kmh());
                    }
                }
            }
            // what the window's HUD would say about a bus that does not move
            // (once per reason: the numbers in a line change all the time)
            if i % 30 == 0 {
                let why = standing_reasons(&player.vehicle, &|a| {
                    crate::gameplay::diagnostics::rebound_key(&player.bindings, a)
                });
                let key = |l: &String| l.split('(').next().unwrap_or_default().to_string();
                for line in why
                    .iter()
                    .filter(|l| !last_reasons.iter().any(|o| key(o) == key(l)))
                {
                    log::info!("HUD at {t_s:.1} s (not moving): {line}");
                }
                *last_reasons = why;
            }
            lay_down_poles(world, renderer, scene, &mut player.vehicle);
            // the worst the bus did on the way (a bus on end, flying, through the ground)
            {
                let v = &player.vehicle;
                let g = world
                    .ground_height(v.position.x, v.position.y)
                    .map(|g| v.position.z - g)
                    .unwrap_or(0.0);
                let mut e = DRIVE_EXTREMES.lock();
                if v.pitch.abs() > e.0.abs() {
                    e.0 = v.pitch;
                    e.4 = (v.position, t_s);
                }
                if v.bank.abs() > e.1.abs() {
                    e.1 = v.bank;
                }
                e.2 = e.2.max(g);
                e.3 = e.3.min(g);
            }
            if physics_log > 0.0
                && (t_s / physics_log).floor() != ((t_s + dt) / physics_log).floor()
            {
                log_physics(&player.vehicle, t_s + dt);
            }
            // `OMSI_TRACE_VARS=a,b,$c`: the listed variables every half second of the run
            // (a leading `$` reads a string variable) - how a start-up sequence unfolds
            if i % 15 == 0 {
                if let Some(list) = omsi_cfg::flags::TRACE_VARS.text() {
                    let vals: Vec<String> = list
                        .split(',')
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .map(|v| match v.strip_prefix('$') {
                            Some(s) => format!("{v}={:?}", player.vehicle.str_var(s)),
                            None => format!(
                                "{v}={}",
                                player
                                    .vehicle
                                    .var(v)
                                    .map(|x| format!("{x:.3}"))
                                    .unwrap_or_else(|| "-".into())
                            ),
                        })
                        .collect();
                    log::info!("t={t_s:.1} {}", vals.join(" "));
                }
            }
        }
    }
}

/// The tyres' spray, frame by frame as the window throws it (the camera that matters for its
/// detail: the followed car's, else the player's bus).
pub(crate) fn spray(
    inputs: &RunInputs,
    session: &Session,
    player: Option<&Player>,
    spray: &mut puddles::Spray,
) {
    let RunInputs {
        args,
        world,
        camera,
        dt,
        spray_wet,
        spray_wind,
        ..
    } = *inputs;
    if spray_wet > 0.0 && !omsi_cfg::flags::NO_SPRAY.is_set() {
        let eye = session
            .traffic
            .as_ref()
            .and_then(|t| follow_id(args, Some(t)).and_then(|id| follow_camera(Some(t), id)))
            .map(|c| c.position)
            .or(player
                .filter(|_| args.cam.is_none())
                .map(|p| p.vehicle.position))
            .unwrap_or(camera.position);
        let mut vehicles: Vec<(u64, &omsi_sim::VehicleInstance)> = Vec::new();
        if let Some(p) = player {
            vehicles.push((0, &p.vehicle));
        }
        if let Some(t) = session.traffic.as_ref() {
            vehicles.extend(t.cars.iter().map(|c| (c.id.wrapping_add(1), &c.vehicle)));
        }
        spray.frame(dt, &vehicles, eye, spray_wind, &|x, y| {
            puddles::water_at(x, y, world.wet_road_at(x, y, spray_wet))
        });
    }
}

#[allow(clippy::too_many_arguments)]
/// A snapshot in the middle of the run (`--snapshots`): when the frame reaches the next of
/// the times asked for (counted from the first overtake, turn, red light, yield or pass with
/// `--follow auto|turn|red|yield|pass`), the scene at this moment, with its time of day and
/// lights, drawn into a picture named after the run's.
pub(crate) fn snapshot(
    inputs: &RunInputs,
    session: &mut Session,
    player: &mut Option<Player>,
    renderer: &mut Renderer,
    scene: &mut Scene,
    spray: &puddles::Spray,
    snapshot_times: &mut Vec<f32>,
    i: usize,
) -> Result<()> {
    let RunInputs {
        args,
        out,
        settings,
        graphics,
        world,
        camera,
        envir,
        weather,
        precip,
        dt,
        service_seconds,
        size: (w, h),
        ..
    } = *inputs;
    // (the frame's time, as the run counts it)
    let t_s = i as f32 * dt;
    let auto_base = match args.follow.as_deref() {
        Some("auto") => session
            .traffic
            .as_ref()
            .and_then(|t| t.last_overtaker)
            .map(|o| o.1),
        Some("turn") => session
            .traffic
            .as_ref()
            .and_then(|t| t.first_turner)
            .map(|o| o.1),
        Some("red") => session
            .traffic
            .as_ref()
            .and_then(|t| t.first_red)
            .map(|o| o.1),
        Some("yield") => session
            .traffic
            .as_ref()
            .and_then(|t| t.first_yield)
            .map(|o| o.1),
        Some("pass") => session
            .traffic
            .as_ref()
            .and_then(|t| t.first_passer)
            .map(|o| o.1),
        _ => Some(0.0),
    };
    if let (Some(&ts), Some(base)) = (snapshot_times.first(), auto_base) {
        if t_s + dt > ts + base {
            snapshot_times.remove(0);
            if let Some(t) = session.traffic.as_mut() {
                t.sync(world, renderer, scene);
            }
            let mut cam = Camera {
                position: camera.position,
                yaw: camera.yaw,
                pitch: camera.pitch,
                roll: camera.roll,
                fov_deg: camera.fov_deg,
                near: camera.near,
                far: camera.far,
            };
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
                if args.cam.is_none() && args.view != "free" && args.follow.is_none() {
                    // the head turned as --look says, like the final image
                    let look = crate::gameplay::player::driver_head_look(
                        look_of(args),
                        &args.view,
                        settings.seat_pitch_deg,
                        false,
                    );
                    cam = p.camera_look(&args.view, camera, look, offscreen_orbit());
                    if args.view == "outside" {
                        cam = p.camera_clipped(cam, world, offscreen_orbit(), 0.0);
                    }
                }
                vehicle_camera(p, &mut cam);
            }
            if let Some(id) = follow_id(args, session.traffic.as_ref()) {
                if let Some(c) = follow_camera(session.traffic.as_ref(), id) {
                    cam = c;
                }
            }
            if let Some(h) = session.humans.as_mut() {
                h.sync(renderer, scene, cam.position);
            }
            // the time of day of this moment, and its lights: street lamps by night and
            // the vehicles' own (indicators, brake and tail lights) as they are now -
            // without them a snapshot showed no vehicle light at all
            let snap_clock = {
                let mut c = start_clock(args);
                c.time += t_s as f64 + service_seconds;
                c
            };
            let daylight = omsi_sim::Daylight::compute(&snap_clock, envir);
            world.set_lamps(renderer, scene, daylight.lamps_on);
            world.update_night_modes(renderer, scene, &snap_clock, daylight.brightness);
            {
                let mut vehicles: Vec<&omsi_sim::VehicleInstance> = Vec::new();
                if let Some(p) = player.as_ref() {
                    vehicles.push(&p.vehicle);
                }
                if let Some(t) = session.traffic.as_ref() {
                    vehicles.extend(t.cars.iter().map(|c| &c.vehicle));
                }
                lights::set_cone_strength(weather.fog.0, precip.1, daylight.night);
                lights::upload_corona_textures(renderer);
                world.update_light_map_atlas(renderer, cam.position);
                lights::collect(
                    world,
                    scene,
                    &daylight,
                    cam.position,
                    &vehicles,
                    usize::from(player.is_some()),
                );
            }
            if lights::smoke_active() {
                spray.sprites(cam.position, graphics, &mut scene.smoke);
            }
            let rate = precip.1;
            let mut lighting = weather_lighting(
                &daylight,
                weather,
                precip,
                cloud_drift_at(weather, snap_clock.time),
                if rate > 0.0 {
                    (0.4 + rate).min(1.0)
                } else {
                    0.0
                },
                settings.shadows,
                graphics,
            );
            lighting.inside = player.as_ref().and_then(|p| {
                p.vehicle
                    .ty
                    .def
                    .bounding_box
                    .map(|bb| (p.vehicle.position, p.vehicle.heading, bb))
            });
            let puddle_surface = lighting
                .inside
                .and_then(|(o, _, _)| world.puddle_surface(o));
            lighting.puddle_ground = puddle_surface.map(|(h, _)| h);
            lighting.puddle_normal = puddle_surface.map_or(glam::Vec3::Z, |(_, n)| n);
            lighting.puddle_parts = player
                .as_ref()
                .into_iter()
                .flat_map(|p| &p.vehicle.trailers)
                .filter_map(|t| t.ty.def.bounding_box.map(|bb| (t.position, t.heading, bb)))
                .take(3)
                .collect();
            lighting.detail = settings.detail_textures;
            lighting.windy_trees = settings.windy_trees();
            lighting.sun_glow = settings.sun_glow;
            lighting.lamp_cap = settings.night_light_cap();
            lighting.night_brightness = settings.night_brightness;
            world.finish_texture_upgrades(renderer, scene);
            let pixels = renderer.render_to_image(scene, w, h, &cam, &lighting)?;
            let path = out.with_file_name(format!(
                "{}_{ts:.1}.png",
                out.file_stem().and_then(|s| s.to_str()).unwrap_or("snap")
            ));
            image::save_buffer(&path, &pixels, w, h, image::ColorType::Rgba8)?;
            if omsi_cfg::flags::BLEND_AB.is_set() {
                // the same moment with the blended draws in the old order (by origin
                // distance only), for a before/after picture of the draw order
                renderer.blend_by_origin = true;
                let old = renderer.render_to_image(scene, w, h, &cam, &lighting)?;
                renderer.blend_by_origin = false;
                image::save_buffer(
                    path.with_extension("old.png"),
                    &old,
                    w,
                    h,
                    image::ColorType::Rgba8,
                )?;
            }
            log::info!(
                "snapshot at {ts:.1} s -> {} (camera ({:.1}, {:.1}, {:.1}) yaw {:.0})",
                path.display(),
                cam.position.x,
                cam.position.y,
                cam.position.z,
                cam.yaw
            );
        }
    }
    Ok(())
}
