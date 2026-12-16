//! The redraw's phases, in the order the frame runs them. Each phase is a method of `App`;
//! the values a later phase reads from an earlier one travel in `FrameLocals`.

use crate::core::app::App;
use crate::frame::domain::frame_locals::FrameLocals;
use crate::frame::domain::pace::{reduced_texture_budget, render_scale_step};
use crate::frame::session;
use crate::gameplay::traffic;
use crate::gameplay::traffic_link::traffic_inputs;
use crate::weather::weather_setup::street_condition;
use glam::DVec3;
use omsi_render::Camera;
use std::time::Instant;
use winit::event_loop::ActiveEventLoop;

impl App {
    /// The frame's start: the VR navigator's editing and options, the autosave, the time a
    /// script set, the card's memory and a lost device. False when the device is lost and
    /// the session ends (nothing more is drawn this frame).
    pub(crate) fn frame_begin(&mut self, event_loop: &ActiveEventLoop) -> bool {
        if self.vr_nav_edit.is_some() && (!self.vr_active() || self.view != "driver") {
            self.finish_vr_nav_edit();
        }
        if (!self.vr_active() || self.player.is_none())
            && matches!(
                self.list_kind,
                Some(crate::hud::lists::ListKind::Options(_))
            )
            && self
                .admin_list
                .as_ref()
                .is_some_and(|rows| rows.iter().any(|(_, action)| action.starts_with("vr_nav_")))
        {
            self.open_list(crate::hud::lists::ListKind::Options(0));
        }
        #[cfg(windows)]
        self.poll_vr_cursor_position();
        // OMSI's autosave of the last situation: every few minutes of play (five unless
        // the settings say otherwise, 0 turns it off)
        let autosave_minutes = self.settings.autosave_minutes;
        if autosave_minutes > 0
            && !self.paused
            && self.player.is_some()
            && self.clock.run_time - self.autosave_t >= f64::from(autosave_minutes) * 60.0
        {
            self.autosave_t = self.clock.run_time;
            self.save_last_situation();
        }
        // the time of day a script set last frame (the nearer way round the clock)
        // (not with the real-time sync on: the clock stays the device's)
        if let Some(t) = self
            .pending_time
            .take()
            .filter(|_| !self.real_time_locked())
        {
            let d = (t - self.clock.time + 43_200.0).rem_euclid(86_400.0) - 43_200.0;
            self.shift_clock(d);
        }
        // the card ran out of memory: fewer textures (the finest levels of the far
        // ones go), before the driver gives the device up
        if self
            .renderer
            .as_ref()
            .is_some_and(|r| r.take_out_of_memory())
        {
            if let Some(w) = self.world.as_ref() {
                let less = reduced_texture_budget(w.texture_budget_bytes());
                w.set_texture_budget(less);
                log::warn!(
                    "the graphics card ran out of memory: textures kept to {:.0} MB from now on",
                    less as f64 / 1e6
                );
            }
        }
        // the graphics device is gone (a driver reset, an external card unplugged):
        // nothing can be drawn again - end the session the ordinary way, so that the
        // summary, the personnel file and the LAN goodbye are not lost
        if let Some(why) = self.renderer.as_ref().and_then(|r| r.device_lost()) {
            if self.restart_after_device_loss() {
                log::warn!("device lost ({why}): the game goes on in a new start");
            } else {
                log::error!("ending the session: the graphics device was lost ({why})");
            }
            crate::core::platform::exit(event_loop);
            return false;
        }
        true
    }

    /// The output's settings for this frame (V-sync, quality, the render scale) and whether
    /// the camera is in the own bus's cab.
    pub(crate) fn frame_output_settings(&mut self) {
        let desktop_vsync = self.settings.vsync && !self.vr_active();
        if let (Some(surface), Some(renderer)) = (self.surface.as_mut(), self.renderer.as_ref()) {
            surface.set_vsync(renderer, desktop_vsync);
        }
        self.output.set_vsync_and_quality(
            desktop_vsync,
            self.settings.msaa,
            u32::from(self.settings.anisotropy),
            self.settings.vanilla_effects(),
        );
        self.output.set_render_scale(
            self.settings.dx9_render_scale(),
            self.settings.dx9_sharp_upscale(),
        );
        // in the own bus's cab: at the wheel, a passenger's view, or sitting in a
        // seat of it after getting up (its inside is drawn and heard from inside)
        self.in_cab = matches!(self.view.as_str(), "driver" | "pax")
            || (self.view == "foot"
                && self.foot_bus() == Some(crate::gameplay::humans::BusId::Player));
    }

    /// The frame's time: the stutter log, the render scale governor, and the step (`dt`, at
    /// most 0.1 s) the simulation takes.
    pub(crate) fn frame_timing(&mut self) -> FrameLocals {
        let now = Instant::now();
        let raw_dt = (now - self.last).as_secs_f32();
        self.log_frame(raw_dt);
        self.log_profile_window(raw_dt);
        let profiling = omsi_cfg::flags::PROFILE.is_set();
        let waited: f64 = ["acquire", "present", "gpu"]
            .iter()
            .map(|&k| self.profile.get(k).copied().unwrap_or(0.0))
            .sum();
        let wait_this_frame = (waited - self.governor_wait_prev).max(0.0) as f32;
        self.governor_wait_prev = waited;
        if self.total_frames > 60 {
            if raw_dt > 0.05 {
                self.spikes += 1;
                if profiling {
                    // where the slow frame went: the stages that took more than 2 ms,
                    // and what no stage accounts for (waiting for the window, the
                    // system, other processes)
                    let mut parts: Vec<(&'static str, f64)> = self
                        .profile
                        .iter()
                        .map(|(k, v)| (*k, v - self.profile_prev.get(k).copied().unwrap_or(0.0)))
                        .collect();
                    let staged: f64 = parts
                        .iter()
                        .filter(|(k, _)| !k.contains('.'))
                        .map(|p| p.1)
                        .sum();
                    parts.retain(|p| p.1 > 0.002);
                    parts.sort_by(|a, b| b.1.total_cmp(&a.1));
                    let list: Vec<String> = parts
                        .iter()
                        .map(|(k, v)| format!("{k} {:.0}", v * 1000.0))
                        .collect();
                    log::info!(target: "profile",
                        "stutter: frame {} took {:.0} ms ({}; outside the stages {:.0} ms)",
                        self.total_frames,
                        raw_dt * 1000.0,
                        list.join(", "),
                        (raw_dt as f64 - staged).max(0.0) * 1000.0
                    );
                }
            }
            self.worst_ms = self.worst_ms.max(raw_dt * 1000.0);
            // Reduce resolution only when slow frames spend substantial time waiting
            // for presentation or the GPU. Traffic, scripts and tile work can drop
            // the frame rate too, but fewer pixels cannot make those stages faster.
            // Keep the player's chosen scale and explicit fixed-scale override.
            // A fast V-synced frame can wait for the next refresh without being
            // GPU-bound. Count presentation wait only on slow frames.
            if raw_dt > 0.02 {
                self.governor.2 += wait_this_frame;
            }
            self.governor.0 += raw_dt;
            self.governor.1 += 1;
            if self.governor.0 >= 5.0 {
                let fps = self.governor.1 as f32 / self.governor.0;
                let wait_share = self.governor.2 / self.governor.0;
                self.governor = (0.0, 0, 0.0);
                let free = self.settings.render_scale <= 0.0
                    && (self.settings.max_fps == 0 || self.settings.max_fps >= 50)
                    && !omsi_cfg::flags::FIXED_SCALE.is_set();
                if let (Some(r), true) = (self.renderer.as_mut(), free) {
                    let s = r.dynamic_scale();
                    let step = render_scale_step(fps, wait_share);
                    r.set_dynamic_scale(s + step);
                    if (r.dynamic_scale() - s).abs() > 1e-3 {
                        log::info!("frame rate {fps:.0} fps (presentation wait {:.0}%): the 3D picture is drawn at {:.0} % of the window now", wait_share * 100.0, r.dynamic_scale() * 100.0);
                        self.governor_low = 0;
                    } else if step < 0.0 {
                        // at the smallest scale and still waiting for the card: after
                        // two such readings the picture gets lighter itself (a weak or
                        // old graphics chip keeps a playable frame rate)
                        self.governor_low += 1;
                        if self.governor_low >= 2 && fps < 30.0 {
                            self.governor_low = 0;
                            // (SSAO first, then the shadows; for this drive only)
                            let what =
                                r.lighten()
                                    .inspect(|_| self.settings.ssao = false)
                                    .or_else(|| {
                                        std::mem::replace(&mut self.settings.shadows, false)
                                            .then_some("shadows off")
                                    });
                            if let Some(what) = what {
                                log::warn!("frame rate {fps:.0} fps at the smallest render scale: {what} to keep up");
                                self.service_msg = Some((
                                    format!("The graphics card cannot keep up: {what}"),
                                    4.0,
                                ));
                            }
                        }
                    }
                }
            }
        }
        if profiling {
            self.profile_prev.clone_from(&self.profile);
        }
        let dt = raw_dt.min(0.1);
        self.last = now;
        FrameLocals { now, raw_dt, dt }
    }

    /// The cursor over the game menu, the input script, and the start menu: while it is
    /// open only it is drawn. Then the drive's start (`drive_start`). False when this frame
    /// ends here (the start menu was drawn, or the drive is not ready).
    pub(crate) fn frame_menu(&mut self, event_loop: &ActiveEventLoop) -> bool {
        // (the cursor over the game menu: a hand over what can be clicked)
        if self.game_menu.is_some() {
            let kind = self.menu_cursor_kind();
            self.set_cursor_kind(kind);
        }
        self.run_input_script(event_loop);
        if let Some(m) = self.menu.as_ref() {
            if let Some(limit) = self.args.exit_after {
                if self.started.elapsed().as_secs_f32() > limit {
                    log::info!("menu: {} maps, {} vehicles", m.maps.len(), m.vehicles.len());
                    crate::core::platform::exit(event_loop);
                }
            }
            let lines = m.lines();
            if let (Some(hud), Some(s), Some(r), Some(scene), Some(win)) = (
                self.hud.as_mut(),
                self.surface.as_ref(),
                self.renderer.as_mut(),
                self.scene.as_mut(),
                self.window.as_ref(),
            ) {
                hud.update(r, scene, &lines);
                let (frame, view) = match s.acquire() {
                    wgpu::CurrentSurfaceTexture::Success(frame)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                        let view = frame.texture.create_view(&Default::default());
                        (Some(frame), Some(view))
                    }
                    // ("DirectX9 (D3D9Ex)": drawn into a stand-in, shown by its device)
                    wgpu::CurrentSurfaceTexture::Occluded if s.is_shown_elsewhere() => (
                        None,
                        Some(crate::core::app::stand_in_view(
                            &mut self.stand_in,
                            r,
                            s.config.width,
                            s.config.height,
                        )),
                    ),
                    _ => (None, None),
                };
                if let Some(view) = view {
                    let cam = Camera {
                        position: DVec3::ZERO,
                        yaw: 0.0,
                        pitch: 0.0,
                        roll: 0.0,
                        fov_deg: 60.0,
                        near: 0.5,
                        far: 100.0,
                    };
                    let lighting = omsi_render::Lighting {
                        sky_color: glam::Vec3::new(0.08, 0.10, 0.14),
                        ..Default::default()
                    };
                    r.render(
                        scene,
                        &view,
                        s.config.width,
                        s.config.height,
                        &cam,
                        &lighting,
                    );
                    if let Some(frame) = frame {
                        win.pre_present_notify();
                        frame.present();
                    }
                }
            }
            self.output.present();
            return false;
        }
        if !self.drive_start(event_loop) {
            return false;
        }
        true
    }

    /// The map's streaming and the AI traffic: what it sees, its population, the timetable's
    /// departures, its lights, its step of `dt` seconds, the player's bus among it, its sound
    /// and its drawing.
    pub(crate) fn frame_traffic(&mut self, dt: f32) {
        let __t = Instant::now();
        self.drive_streaming();
        *self.profile.entry("streaming").or_default() += __t.elapsed().as_secs_f64();
        let __t = Instant::now();
        // (with a triple screen, all of its three panels are in sight)
        let sight = self
            .camera
            .as_ref()
            .zip(self.surface.as_ref())
            .and_then(|(c, s)| self.sight_extent(c, (s.config.width, s.config.height)));
        if let (Some(t), Some(w), Some(r), Some(scene)) = (
            self.session.traffic.as_mut(),
            self.world.as_ref(),
            self.renderer.as_ref(),
            self.scene.as_mut(),
        ) {
            let center = self
                .player
                .as_ref()
                .map(|p| p.vehicle.position)
                .or(self.camera.as_ref().map(|c| c.position))
                .unwrap_or(DVec3::ZERO);
            let aspect = self
                .surface
                .as_ref()
                .map(|s| s.config.width as f64 / s.config.height.max(1) as f64)
                .unwrap_or(16.0 / 9.0);
            let fog = self
                .weather
                .as_ref()
                .map(|w| w.fog.0 as f64)
                .unwrap_or(50000.0);
            traffic_inputs(
                t,
                self.camera.as_ref(),
                aspect,
                sight,
                fog,
                &self.clock,
                self.session.humans.as_ref(),
                self.player.as_ref(),
                &r.options,
            );
            self.populate_t -= dt;
            if self.populate_t <= 0.0 && !self.paused {
                // come back quickly while there is a backlog of departures to put out
                self.populate_t = if self
                    .session
                    .schedule
                    .as_ref()
                    .map(|s| s.pending() > 0)
                    .unwrap_or(false)
                {
                    0.1
                } else {
                    2.0
                };
                let __t5 = Instant::now();
                let view = self.camera.as_ref().map(|c| c.forward().as_dvec3());
                t.populate_budget = Some(traffic::POPULATE_BUDGET);
                t.populate_seen(w, r, scene, center, view);
                *self.profile.entry("traffic.populate").or_default() +=
                    __t5.elapsed().as_secs_f64();
                let split = t.populate_split;
                for (k, v) in [
                    ("traffic.populate.despawn", split.despawn),
                    ("traffic.populate.wake", split.wake),
                    ("traffic.populate.fill", split.fill),
                    ("traffic.populate.spawn", split.spawn),
                    ("traffic.populate.parked", split.parked),
                ] {
                    *self.profile.entry(k).or_default() += v;
                }
                // the rest of the cars a moment later
                if split.cut {
                    self.populate_t = self.populate_t.min(0.1);
                }
                if omsi_cfg::flags::PROFILE.is_set() && __t5.elapsed().as_secs_f64() > 0.01 {
                    log::info!(
                        "populate: {:.1} ms (despawn {:.1}, wake {:.1}, fill {:.1}, spawn {:.1} of which {:.1} making {} cars, {} places tried, parked {:.1}){}",
                        __t5.elapsed().as_secs_f64() * 1000.0,
                        split.despawn * 1000.0,
                        split.wake * 1000.0,
                        split.fill * 1000.0,
                        split.spawn * 1000.0,
                        split.create * 1000.0,
                        split.created,
                        split.tried,
                        split.parked * 1000.0,
                        if split.cut { ", cut at its budget" } else { "" }
                    );
                }
                t.keep_clear = self
                    .player
                    .as_ref()
                    .map(|p| traffic::vehicle_bodies(&p.vehicle))
                    .unwrap_or_default();
                if let Some(s) = self.session.schedule.as_mut() {
                    let window = if self.first_populate {
                        20.0 * 60.0
                    } else {
                        2.5
                    };
                    let __t6 = Instant::now();
                    s.tick(w, t, r, scene, t.day_time, window);
                    *self.profile.entry("traffic.schedule").or_default() +=
                        __t6.elapsed().as_secs_f64();
                }
                self.first_populate = false;
            }
            // the AI's lights (and a bus's saloon lamps, which its scripts switch with
            // them): by the time of day, and by day in fog, rain, snow or under a
            // closed cloud cover as drivers do
            let gloomy = self.weather.as_ref().map(session::gloomy).unwrap_or(false);
            let daylight = omsi_sim::Daylight::compute(&self.clock, self.envir.as_ref());
            session::traffic_lights(t, daylight, gloomy);
            let __t2 = Instant::now();
            session::traffic_others(t, self.player.as_ref(), &self.placed);
            if !self.paused {
                let rail = self
                    .player
                    .as_ref()
                    .and_then(|p| p.rail.as_ref())
                    .map(|r| (r.lane, r.along));
                session::traffic_step(t, w, self.player.as_ref(), dt, rail);
            }
            *self.profile.entry("traffic.tick").or_default() += __t2.elapsed().as_secs_f64();
            for (k, v) in ["traffic.tick.lanes", "traffic.tick.plan", "traffic.tick.ai"]
                .into_iter()
                .zip(t.tick_split)
            {
                *self.profile.entry(k).or_default() += v;
            }
            if let Some(p) = self.player.as_mut() {
                // the options' [no_collision_vehToVeh]: the bus drives through the traffic
                p.vehicle.dynamic_boxes = if self.settings.collision_vehicles {
                    t.boxes(p.vehicle.position, 80.0)
                } else {
                    Vec::new()
                };
                // (OMSI Classic: what it touched leaves its route, and runs into it)
                t.touched_by_player(
                    p.vehicle.touching_keys().collect(),
                    self.settings
                        .collision_vehicles
                        .then(|| crate::gameplay::traffic_link::player_obb(&p.vehicle))
                        .flatten(),
                );
            }
            let __t3 = Instant::now();
            if let Some(a) = self.audio.as_ref() {
                let street = self
                    .weather
                    .as_ref()
                    .map(|w| street_condition(w, self.precip, self.wetness))
                    .unwrap_or(0.0);
                let muffled = self.in_cab;
                // heard round the camera (the ear), not round the player's bus: a
                // free camera following an AI bus lost its sound 250 m from the bus
                let ear = self.camera.as_ref().map(|c| c.position).unwrap_or(center);
                t.update_audio(a, ear, street, muffled);
            }
            *self.profile.entry("traffic.audio").or_default() += __t3.elapsed().as_secs_f64();
            let __t4 = Instant::now();
            t.camera = self.camera.as_ref().map(|c| c.position);
            t.sync(w, r, scene);
            *self.profile.entry("traffic.sync").or_default() += __t4.elapsed().as_secs_f64();
        }
        *self.profile.entry("traffic").or_default() += __t.elapsed().as_secs_f64();
    }
}
