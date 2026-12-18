//! The real world (OpenWeather, opt-in): the weather and/or the local time of a real place.
//!
//! The launcher chooses the place and what follows it (`--real-weather`, `--real-time`,
//! `--real-place`). The player's key is read here from its own file in `~/.depot`; it never
//! travels on the command line and is never logged. Each of the two can be switched off in
//! the game's options, and the weather and the clock can be changed again by hand; switched
//! on again, they go back to the real ones.

use super::super::domain::real_world::RealWorld;
use super::super::domain::real_world::{FORECAST_EVERY_S, FORECAST_KEEP_S, FORECAST_RETRY_S};
use crate::core::app::App;
use crate::weather::real_world_rules as rules;
use omsi_launcher_lib::realworld::{
    self as rw, Fetched, FetchedForecast, Outcome, Place, Throttle,
};

impl RealWorld {
    /// The real world of a session started with `args` (nothing when it asks for neither, or
    /// gives no place).
    pub(crate) fn from_args(args: &crate::core::cli::Args) -> RealWorld {
        let mut r = RealWorld::default();
        if !args.real_weather && !args.real_time {
            return r;
        }
        let place = args
            .real_place
            .as_deref()
            .and_then(Place::parse_lat_lon)
            .and_then(|(lat, lon)| {
                Place::new(args.real_place_name.as_deref().unwrap_or(""), lat, lon)
            });
        let Some(place) = place else {
            log::warn!("real world: no place given, it stays off");
            return r;
        };
        let file = rw::RealWorldFile::load();
        r.offset_s = args
            .real_place_offset
            .filter(|o| (-12 * 3600..=14 * 3600).contains(o))
            .or_else(|| file.offset_of(&place));
        r.throttle = Throttle::new(file.interval_s());
        r.smooth = file.smooth();
        r.key = rw::load_key();
        if r.key.is_none() {
            log::warn!("real world: no OpenWeather key on this PC, only the time can follow");
            r.problem = Some("No OpenWeather key on this PC");
        }
        r.weather_offered = args.real_weather && r.key.is_some();
        r.time_offered = args.real_time;
        r.weather_on = r.weather_offered;
        r.time_on = r.time_offered;
        log::info!(
            "real world: place {} ({}), weather {}, time {}, offset {:?}",
            place.name,
            place.key(),
            r.weather_on,
            r.time_on,
            r.offset_s
        );
        r.place = Some(place);
        r
    }

    /// The place's name for the player.
    pub(crate) fn place_name(&self) -> String {
        match self.place.as_ref() {
            Some(p) if !p.name.is_empty() => p.name.clone(),
            Some(p) => p.key(),
            None => String::new(),
        }
    }

    /// While the clock follows the place: the sun is there too (the map's own place is kept
    /// to go back to; a world loaded later sets the map's again, so this is checked often).
    fn place_sun(&mut self) {
        let (Some(p), Some(off)) = (self.place.as_ref(), self.offset_s) else {
            return;
        };
        let want = rules::sun_place(p.lat, p.lon, off);
        let cur = omsi_sim::daylight::place();
        if cur.latitude != want.latitude
            || cur.longitude != want.longitude
            || cur.timezone != want.timezone
            || !cur.dst.is_empty()
        {
            // (a new offset moves the sun from the place's own: the map's stays as kept)
            self.map_sun =
                rules::map_sun_to_keep(&cur, self.placed_sun.as_ref(), self.map_sun.take());
            self.placed_sun = Some(want.clone());
            omsi_sim::daylight::set_place(want);
        }
    }

    fn wants_readings(&self) -> bool {
        // (the time too: its offset changes with summer time, and a saved one can be old)
        self.key.is_some() && (self.weather_on || self.time_on)
    }
}

impl App {
    /// The weather follows the real world and cannot be changed by hand.
    pub(crate) fn real_weather_locked(&self) -> bool {
        self.real_world.weather_on && !self.is_lan_client()
    }

    /// The weather cannot be changed by hand: a sync (METAR or the real world) holds it.
    pub(crate) fn weather_locked(&self) -> bool {
        self.metar_locked() || self.real_weather_locked()
    }

    /// What the player is told when a change of weather is refused.
    pub(crate) fn weather_lock_message(&self) -> String {
        if self.real_weather_locked() {
            "The weather cannot be changed while the real weather is on".into()
        } else {
            "The weather cannot be changed while the METAR sync is on".into()
        }
    }

    /// A session starts: the clock goes to the place's time (when it follows it) and the
    /// first question goes out.
    pub(crate) fn start_real_world(&mut self) {
        if self.real_world.time_on {
            self.follow_place_time(true);
        }
        if self.real_world.weather_on {
            // (one sync for the weather: the real world's; the physical model rests)
            self.settings.metar_sync = false;
            self.weather_cycle = None;
            crate::weather::weather_model::stop();
        }
    }

    /// The clock follows the place's local time (`on`), or this device's settings again.
    fn follow_place_time(&mut self, on: bool) {
        let rw = &mut self.real_world;
        match (on, rw.offset_s) {
            (true, Some(off)) => {
                crate::core::real_time::set_place_time(Some(off));
                rw.place_sun();
            }
            _ => {
                crate::core::real_time::set_place_time(None);
                rw.placed_sun = None;
                if let Some(sun) = rw.map_sun.take() {
                    omsi_sim::daylight::set_place(sun);
                }
            }
        }
        self.sync_real_time();
    }

    /// The options' switch of the real weather: off, the weather stays as it is and can be
    /// changed by hand; on, it goes back to the real one.
    pub(crate) fn set_real_weather(&mut self, on: bool) {
        if !self.real_world.weather_offered {
            return;
        }
        self.real_world.weather_on = on;
        self.real_world.queue.clear();
        // (off: the weather stays as it is now - a change under way stops where it is)
        self.weather_blend = None;
        if on {
            self.settings.metar_sync = false;
            self.metar_rx = None;
            self.weather_cycle = None;
            self.weather_blend = None;
            // (asked again at once - unless OpenWeather asked to wait, or an error is being
            // backed off: switching does not get around that)
            if self.real_world.throttle.failures() == 0 && !self.real_world.throttle.stopped() {
                let now = self.real_world.clock_s;
                self.real_world.throttle.now(now);
            }
        }
    }

    /// The options' switch of the real time: off, the clock can be set again; on, it goes
    /// back to the place's time.
    pub(crate) fn set_real_time(&mut self, on: bool) {
        if !self.real_world.time_offered {
            return;
        }
        self.real_world.time_on = on;
        self.follow_place_time(on);
    }

    /// The real world this frame (`dt` real seconds): the answer of a question under way, the
    /// next question when due, the next step of a change of weather.
    pub(crate) fn tick_real_world(&mut self, dt: f32) {
        if self.real_world.place.is_none() {
            return;
        }
        self.real_world.clock_s += dt as f64;
        let now = self.real_world.clock_s;
        if self.real_world.time_on && !self.is_lan_client() {
            self.real_world.place_sun();
        }
        // (the world's load starts the physical model of the natural weather again after
        // the session's start: the real weather is the only one, every frame it is on)
        if self.real_world.weather_on && !self.is_lan_client() {
            crate::weather::weather_model::stop();
        }
        if let Some(rx) = self.real_world.rx.as_ref() {
            match rx.try_recv() {
                Ok(f) => {
                    self.real_world.rx = None;
                    self.take_reading(now, f);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.real_world.rx = None;
                    self.real_world.throttle.record(now, Outcome::Failed);
                }
            }
        }
        if let Some(rx) = self.real_world.forecast_rx.as_ref() {
            match rx.try_recv() {
                Ok(f) => {
                    self.real_world.forecast_rx = None;
                    self.take_forecast(now, f);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.real_world.forecast_rx = None;
                }
            }
        }
        let rw = &mut self.real_world;
        if rw.rx.is_none() && rw.wants_readings() && rw.throttle.due(now) {
            if let (Some(key), Some(place)) = (rw.key.clone(), rw.place.clone()) {
                // (the question answers within seconds, or its thread ends: see above)
                let (tx, rx) = std::sync::mpsc::channel();
                rw.rx = Some(rx);
                // (the forecast goes after the reading, on a channel of its own: a forecast
                // that is slow or fails never holds the reading back)
                let forecast_due = rw.smooth
                    && rw.weather_on
                    && rw.forecast_rx.is_none()
                    && now >= rw.forecast_next_at;
                let forecast_tx = forecast_due.then(|| {
                    rw.forecast_next_at = now + FORECAST_RETRY_S;
                    let (ftx, frx) = std::sync::mpsc::channel();
                    rw.forecast_rx = Some(frx);
                    ftx
                });
                std::thread::spawn(move || {
                    let current = rw::fetch_current(&key, &place);
                    let ok = current.outcome == Outcome::Ok;
                    let _ = tx.send(current);
                    if let Some(ftx) = forecast_tx {
                        let _ = ftx.send(if ok {
                            rw::fetch_forecast(&key, &place)
                        } else {
                            // (no reading: nothing asked, asked again with the next)
                            FetchedForecast {
                                outcome: Outcome::Failed,
                                steps: Vec::new(),
                                why: "the reading failed".into(),
                            }
                        });
                    }
                });
            }
        }
        // the next step of the change of weather, once the last one is in
        if self.real_weather_locked() && self.weather_blend.is_none() {
            if let Some(to) = self.real_world.queue.pop_front() {
                let from = self.weather.clone().unwrap_or_default();
                let from = rules::from_for_blend(&from, &to);
                crate::world::scene::SNOW_WEATHER
                    .store(to.snow, std::sync::atomic::Ordering::Relaxed);
                omsi_sim::host::set_ambient_weather(to.temp.0, to.temp.1);
                self.args.weather = Some(to.path.to_string_lossy().to_string());
                let secs = self.real_world.step_secs;
                self.weather_blend =
                    Some(crate::weather::weather_cycle::Blend::new(from, to, secs));
            }
        }
    }

    /// A forecast came (or failed): kept when it did. A failure changes nothing else - the
    /// readings go on alone, and the forecast is asked again later.
    fn take_forecast(&mut self, now: f64, f: FetchedForecast) {
        let rw = &mut self.real_world;
        if f.outcome == Outcome::Ok && !f.steps.is_empty() {
            log::info!("real world: forecast of {} steps", f.steps.len());
            rw.forecast = f.steps;
            rw.forecast_at = now;
            rw.forecast_next_at = now + FORECAST_EVERY_S;
        } else {
            log::warn!(
                "real world: no forecast ({}), using the readings alone",
                f.why
            );
        }
    }

    fn take_reading(&mut self, now: f64, f: Fetched) {
        let rw = &mut self.real_world;
        rw.throttle.record(now, f.outcome);
        let Some(r) = f.reading else {
            rw.problem = Some(match f.outcome {
                Outcome::Unauthorized => {
                    "OpenWeather refused the key (a new key can take up to two hours)"
                }
                Outcome::TooMany => "Too many requests to OpenWeather: trying again in an hour",
                _ => "OpenWeather could not be reached: trying again",
            });
            log::warn!("real world: no reading ({})", f.why);
            return;
        };
        rw.problem = None;
        if let Some(off) = r.utc_offset_s.filter(|o| Some(*o) != rw.offset_s) {
            rw.offset_s = Some(off);
            if let Some(p) = rw.place.as_ref() {
                let mut file = rw::RealWorldFile::load();
                file.offsets.insert(p.key(), off);
                file.save();
            }
            if rw.time_on {
                self.follow_place_time(true);
            }
        }
        let rw = &mut self.real_world;
        let first = rw.last.is_none();
        let name = rw.place_name();
        log::info!(
            "real world: {name}: {:.1} °C, {:.0} % clouds, {:.1} mm/h rain, {:.1} mm/h snow, wind {:.0}° {:.1} m/s",
            r.temp_c,
            r.clouds_pct,
            r.rain_mm_h,
            r.snow_mm_h,
            r.wind_dir,
            r.wind_ms
        );
        // where the weather is heading when the next reading is due, when a forecast is held
        // (smooth transitions): the change goes there, and the next reading finds it arrived
        let aim = if rw.smooth {
            let at = r.dt + rw.throttle.interval() as i64;
            // (a forecast that could not be renewed for long is not used: the readings alone)
            let held = now - rw.forecast_at <= FORECAST_KEEP_S;
            held.then(|| rw::ahead(&r, &rw.forecast, at)).flatten()
        } else {
            None
        };
        if let Some(a) = aim.as_ref() {
            log::info!(
                "real world: aiming at {:.1} °C, {:.0} % clouds, {:.1} mm/h rain, {:.1} mm/h snow (forecast)",
                a.temp_c,
                a.clouds_pct,
                a.rain_mm_h,
                a.snow_mm_h
            );
        }
        let to = rw::weather_of(aim.as_ref().unwrap_or(&r), &name);
        rw.last = Some(r);
        if !self.real_weather_locked() {
            return;
        }
        // the change takes about as long as the next reading is away (the first, a moment)
        let from = self.weather.clone().unwrap_or_default();
        let steps = rules::steps(&from, &to);
        let total = if first {
            5.0
        } else {
            self.real_world.throttle.interval() as f32
        };
        self.real_world.step_secs = (total / steps.len() as f32).max(1.0);
        self.real_world.queue = steps.into();
        // (a change still going over to the reading before goes on from where it is)
        self.weather_blend = None;
    }
}
