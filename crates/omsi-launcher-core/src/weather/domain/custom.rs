//! A weather typed by hand on the Drive page (`custom:` choice), its fields and its text.

use super::super::interface::output::{absolute_humidity, relative_humidity, Weather};

pub const CUSTOM_CLOUDS: [&str; 5] = [
    "No clouds",
    "Cumulus 1",
    "Cumulus 2",
    "Cumulus 3",
    "Overcast 1",
];
pub const CUSTOM_PRECIP: [&str; 3] = ["None", "Rain", "Snow"];

#[derive(Debug, Clone, PartialEq)]
pub struct CustomWeather {
    pub visibility_m: f32,
    pub brightness: f32,
    pub wind_dir: f32,
    pub wind_speed: f32,
    pub temp_c: f32,
    pub humidity: f32,
    pub pressure: f32,
    pub cloud: usize,
    pub cloud_base_m: f32,
    pub precip: i32,
    pub precip_intensity: f32,
    pub road_wetness: f32,
    pub snow_cover: bool,
    pub snow_on_road: bool,
}
impl Default for CustomWeather {
    fn default() -> Self {
        Self {
            visibility_m: 50_000.0,
            brightness: 1.0,
            wind_dir: 0.0,
            wind_speed: 0.0,
            temp_c: 15.0,
            humidity: 51.0,
            pressure: 1013.0,
            cloud: 0,
            cloud_base_m: 50.0,
            precip: 0,
            precip_intensity: 32.0,
            road_wetness: 0.0,
            snow_cover: false,
            snow_on_road: false,
        }
    }
}
/// The settings of a custom weather as a form lists them, in this order (the Alt bar's window
/// steps them one at a time): see [`CustomWeather::field_label`].
pub const CUSTOM_FIELDS: usize = 13;

impl CustomWeather {
    /// The name of setting `i` of the form (English; the interface translates it).
    pub fn field_label(i: usize) -> &'static str {
        [
            "Visibility",
            "Brightness",
            "Wind direction",
            "Wind speed",
            "Temperature",
            "Humidity",
            "Cloud type",
            "Cloud base",
            "Precipitation",
            "Precipitation intensity",
            "Road wetness",
            "Snow cover",
            "Snow on road",
        ]
        .get(i)
        .copied()
        .unwrap_or("")
    }

    /// Whether setting `i` is a switch (the last two) and not a value to step.
    pub fn field_is_switch(i: usize) -> bool {
        i >= 11
    }

    /// The value of switch `i` (false for the others).
    pub fn field_on(&self, i: usize) -> bool {
        match i {
            11 => self.snow_cover,
            12 => self.snow_on_road,
            _ => false,
        }
    }

    /// Whether setting `i` means something now: there is no cloud base without clouds, nor an
    /// intensity without rain or snow.
    pub fn field_enabled(&self, i: usize) -> bool {
        match i {
            7 => self.cloud > 0,
            9 => self.precip > 0,
            _ => true,
        }
    }

    /// Setting `i` as text (the launcher's sliders show the same).
    pub fn field_value(&self, i: usize) -> String {
        match i {
            0 if self.visibility_m >= 1000.0 => format!("{:.1} km", self.visibility_m / 1000.0),
            0 => format!("{:.0} m", self.visibility_m),
            1 => format!("{:.0} %", self.brightness * 100.0),
            2 => format!("{:.0}°", self.wind_dir),
            3 => format!("{:.1} m/s", self.wind_speed),
            4 => format!("{:.0} °C", self.temp_c),
            5 => format!("{:.0} %", self.humidity),
            6 => CUSTOM_CLOUDS[self.cloud.min(CUSTOM_CLOUDS.len() - 1)].to_string(),
            7 => format!("{:.0} m", self.cloud_base_m),
            8 => CUSTOM_PRECIP[self.precip.clamp(0, 2) as usize].to_string(),
            9 => format!("{:.0} / 255", self.precip_intensity),
            10 => format!("{:.0} %", self.road_wetness * 100.0),
            _ => String::new(),
        }
    }

    /// Step setting `i` down (`by` -1) or up (1); a switch flips. The steps are the
    /// launcher's sliders': a tenth of the range or so, coarser as the value grows where it
    /// spans orders of magnitude (visibility, cloud base).
    pub fn field_step(&mut self, i: usize, by: i32) {
        let by = by.signum() as f32;
        match i {
            0 => {
                let v = self.visibility_m;
                let next = if by > 0.0 { v * 1.25 } else { v / 1.25 };
                let unit = if next < 1000.0 {
                    10.0
                } else if next < 10_000.0 {
                    100.0
                } else {
                    500.0
                };
                self.visibility_m = (next / unit).round() * unit;
            }
            1 => self.brightness += 0.05 * by,
            2 => self.wind_dir += 5.0 * by,
            3 => self.wind_speed += 0.5 * by,
            4 => self.temp_c += by,
            5 => self.humidity += 5.0 * by,
            6 => {
                self.cloud = (self.cloud as i32 + by as i32)
                    .clamp(0, CUSTOM_CLOUDS.len() as i32 - 1) as usize
            }
            7 => {
                let unit = if self.cloud_base_m + by * 50.0 > 1000.0 {
                    250.0
                } else {
                    50.0
                };
                self.cloud_base_m = ((self.cloud_base_m / unit).round() + by) * unit;
            }
            8 => self.precip = (self.precip + by as i32).clamp(0, 2),
            9 => self.precip_intensity += 5.0 * by,
            10 => self.road_wetness += 0.05 * by,
            11 => self.snow_cover = !self.snow_cover,
            12 => self.snow_on_road = !self.snow_on_road,
            _ => {}
        }
        self.normalize();
    }

    pub fn normalize(&mut self) {
        self.visibility_m = self.visibility_m.clamp(50.0, 50_000.0);
        self.brightness = self.brightness.clamp(0.0, 1.5);
        self.wind_dir = self.wind_dir.rem_euclid(360.0);
        self.wind_speed = self.wind_speed.clamp(0.0, 50.0);
        self.temp_c = self.temp_c.clamp(-40.0, 50.0);
        self.humidity = self.humidity.clamp(0.0, 100.0);
        self.pressure = self.pressure.clamp(900.0, 1100.0);
        self.cloud = self.cloud.min(CUSTOM_CLOUDS.len() - 1);
        self.cloud_base_m = self.cloud_base_m.clamp(50.0, 5000.0);
        self.precip = self.precip.clamp(0, 2);
        self.precip_intensity = self.precip_intensity.clamp(0.0, 255.0);
        self.road_wetness = self.road_wetness.clamp(0.0, 1.0);
    }
    pub fn parse(text: &str) -> Option<Self> {
        let body = text
            .strip_prefix("custom:")
            .or_else(|| text.strip_prefix("CUSTOM:"))?;
        let mut c = Self::default();
        for part in body.split(';') {
            let Some((key, value)) = part.split_once('=') else {
                continue;
            };
            let n = value.trim().parse::<f32>().ok();
            match key.trim().to_ascii_lowercase().as_str() {
                "vis" => {
                    if let Some(v) = n {
                        c.visibility_m = v
                    }
                }
                "br" => {
                    if let Some(v) = n {
                        c.brightness = v
                    }
                }
                "wd" => {
                    if let Some(v) = n {
                        c.wind_dir = v
                    }
                }
                "ws" => {
                    if let Some(v) = n {
                        c.wind_speed = v
                    }
                }
                "t" => {
                    if let Some(v) = n {
                        c.temp_c = v
                    }
                }
                "rh" => {
                    if let Some(v) = n {
                        c.humidity = v
                    }
                }
                "p" => {
                    if let Some(v) = n {
                        c.pressure = v
                    }
                }
                "c" => {
                    if let Some(v) = n {
                        c.cloud = v.round().max(0.0) as usize
                    }
                }
                "cb" => {
                    if let Some(v) = n {
                        c.cloud_base_m = v
                    }
                }
                "pt" => {
                    if let Some(v) = n {
                        c.precip = v.round() as i32
                    }
                }
                "pi" => {
                    if let Some(v) = n {
                        c.precip_intensity = v
                    }
                }
                "wet" => {
                    if let Some(v) = n {
                        c.road_wetness = v
                    }
                }
                "snow" => {
                    if let Some(v) = n {
                        c.snow_cover = v >= 0.5
                    }
                }
                "snowroad" => {
                    if let Some(v) = n {
                        c.snow_on_road = v >= 0.5
                    }
                }
                _ => {}
            }
        }
        c.normalize();
        Some(c)
    }
    pub fn encode(&self) -> String {
        let mut c = self.clone();
        c.normalize();
        format!("custom:vis={:.0};br={:.2};wd={:.0};ws={:.1};t={:.1};rh={:.0};p={:.0};c={};cb={:.0};pt={};pi={:.0};wet={:.2};snow={};snowroad={}",
            c.visibility_m,c.brightness,c.wind_dir,c.wind_speed,c.temp_c,c.humidity,c.pressure,c.cloud,c.cloud_base_m,
            c.precip,c.precip_intensity,c.road_wetness,c.snow_cover as u8,c.snow_on_road as u8)
    }
    pub fn from_weather(w: &Weather, brightness: f32, wetness: f32) -> Self {
        let kind = w.clouds.0.trim().to_ascii_lowercase();
        let cloud = if kind.starts_with("cumulus 1") {
            1
        } else if kind.starts_with("cumulus 2") {
            2
        } else if kind.starts_with("cumulus 3") {
            3
        } else if kind.starts_with("overcast") {
            4
        } else {
            0
        };
        let mut c = Self {
            visibility_m: w.fog.0,
            brightness,
            wind_dir: w.wind.0,
            wind_speed: w.wind.1,
            temp_c: w.temp.0,
            humidity: relative_humidity(w.temp.0, w.temp.1),
            pressure: if w.pressure > 0.0 { w.pressure } else { 1013.0 },
            cloud,
            cloud_base_m: w.clouds.1.max(50.0),
            precip: w.precip.first().copied().unwrap_or(0.0).round() as i32,
            precip_intensity: w.precip.get(1).copied().unwrap_or(32.0),
            road_wetness: wetness,
            snow_cover: w.snow,
            snow_on_road: w.snow_on_road,
        };
        c.normalize();
        c
    }
    pub fn to_weather(&self) -> Weather {
        let mut c = self.clone();
        c.normalize();
        let cloud = match c.cloud {
            1 => "Cumulus 1",
            2 => "Cumulus 2",
            3 => "Cumulus 3",
            4 => "Overcast 1",
            _ => "-1",
        };
        Weather {
            path: std::path::PathBuf::from(c.encode()),
            name: "Custom weather".into(),
            description: "User-defined weather".into(),
            fog: (c.visibility_m, 1.0),
            wind: (c.wind_dir, c.wind_speed),
            temp: (c.temp_c, absolute_humidity(c.temp_c, c.humidity)),
            pressure: c.pressure,
            clouds: (cloud.into(), c.cloud_base_m),
            precip: vec![c.precip as f32, c.precip_intensity, 0.0, 0.0, 0.0],
            ground_wet: [c.road_wetness * 255.0, 0.0, 0.0],
            snow: c.snow_cover,
            snow_on_road: c.snow_on_road,
        }
    }
}
pub fn custom_weather(text: Option<&str>) -> Option<CustomWeather> {
    text.and_then(CustomWeather::parse)
}

/// Whether a weather choice means the game's own physical model: `natural`, or none at all.
pub fn is_natural(choice: Option<&str>) -> bool {
    choice.is_none_or(|w| w.trim().eq_ignore_ascii_case("natural"))
}
