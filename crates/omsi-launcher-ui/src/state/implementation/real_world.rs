//! The real world (OpenWeather) of the start: the place it follows, and what the duty takes.

use super::super::domain::state::*;
use super::super::interface::output::core;
use core::realworld::{Origin, Place};

impl State {
    /// The place a start on the chosen map follows, and where it came from (looked up at
    /// most every two seconds: the page asks every frame).
    pub fn real_place(&mut self) -> Option<(Place, Origin)> {
        let map = self.choice.map.clone();
        let session = self.choice.real_place.clone();
        let fresh = self.real_place.as_ref().is_some_and(|(m, s, _, t)| {
            *m == map && *s == session && t.elapsed().as_secs_f32() < 2.0
        });
        if !fresh {
            let found = core::realworld::start_place(&self.config.root, &map, session.clone());
            self.real_place = Some((map, session, found, std::time::Instant::now()));
        }
        self.real_place.as_ref().and_then(|x| x.2.clone())
    }

    /// Look the place up again at once (a place was chosen or saved).
    pub fn real_place_changed(&mut self) {
        self.real_place = None;
        self.real_key = None;
    }

    /// What the start follows of the real world: (the weather, the time). Nothing in OMSI 2
    /// mode, or without an OpenWeather key (the choice stays for when one is saved).
    pub fn real_world_on(&mut self) -> (bool, bool) {
        if self.omsi2_engine() || !(self.choice.real_weather || self.choice.real_time) {
            return (false, false);
        }
        let fresh = self
            .real_key
            .is_some_and(|(_, t)| t.elapsed().as_secs_f32() < 2.0);
        if !fresh {
            self.real_key = Some((core::realworld::key_present(), std::time::Instant::now()));
        }
        if self.real_key.is_some_and(|(k, _)| k) {
            (self.choice.real_weather, self.choice.real_time)
        } else {
            (false, false)
        }
    }

    /// The duty's real world: the place the start follows and its offset when known
    /// (nothing when neither the weather nor the time follows it, in OMSI 2 mode, or without a
    /// key).
    pub fn real_world_duty(&self, d: &mut core::Duty) {
        let on = (self.choice.real_weather || self.choice.real_time)
            && !self.omsi2_engine()
            && core::realworld::key_present();
        d.real_weather = on && self.choice.real_weather;
        d.real_time = on && self.choice.real_time;
        d.real_place = None;
        d.real_place_offset = None;
        if !on {
            return;
        }
        let session = self.choice.real_place.clone();
        if let Some((p, _)) =
            core::realworld::start_place(&self.config.root, &self.choice.map, session)
        {
            d.real_place_offset = core::realworld::RealWorldFile::load().offset_of(&p);
            d.real_place = Some(p);
        }
    }

    /// The place's date today (`2026-12-11`) when the start follows its real time and its
    /// offset from UTC is known; None otherwise (the date chosen stays).
    pub fn real_date(&self) -> Option<String> {
        let on = self.choice.real_time && !self.omsi2_engine() && core::realworld::key_present();
        if !on {
            return None;
        }
        let (p, _) = core::realworld::start_place(
            &self.config.root,
            &self.choice.map,
            self.choice.real_place.clone(),
        )?;
        let off = core::realworld::RealWorldFile::load().offset_of(&p)?;
        let utc = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs_f64();
        let l = core::realworld::local_now(utc, off)?;
        Some(format!("{:04}-{:02}-{:02}", l.year, l.month, l.day))
    }
}
