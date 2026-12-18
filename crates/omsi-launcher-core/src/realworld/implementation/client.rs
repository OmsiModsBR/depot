//! The question to OpenWeather. The key travels in the address (the service takes it no other
//! way), so the address is never logged and every error that leaves here has the key cut out.

use super::super::domain::forecast::parse_forecast;
use super::super::domain::place::Place;
use super::super::domain::reading::{parse_current, ParseError, Reading};
use super::super::domain::throttle::Outcome;
use std::time::Duration;

/// What a question brought: how it went, the reading when there is one, and a short reason
/// for the log (never the address, never the key).
#[derive(Debug, Clone)]
pub struct Fetched {
    pub outcome: Outcome,
    pub reading: Option<Reading>,
    pub why: String,
}

fn cut(text: &str, key: &str) -> String {
    let t: String = text.chars().take(160).collect();
    if key.is_empty() {
        t
    } else {
        t.replace(key, "***")
    }
}

/// The address of the question: "Current weather" (`/data/2.5/weather`), the service every
/// free key can use (One Call needs a separate subscription and answers 401 to a free key).
pub fn current_url(key: &str, place: &Place) -> String {
    let (lat, lon) = place.rounded();
    format!(
        "https://api.openweathermap.org/data/2.5/weather?lat={lat:.2}&lon={lon:.2}&units=metric&appid={key}"
    )
}

/// The address of the forecast question (`/data/2.5/forecast`, steps three hours apart; a free
/// key can use it).
pub fn forecast_url(key: &str, place: &Place) -> String {
    let (lat, lon) = place.rounded();
    format!(
        "https://api.openweathermap.org/data/2.5/forecast?lat={lat:.2}&lon={lon:.2}&units=metric&appid={key}"
    )
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(8))
        .user_agent(super::search::USER_AGENT)
        .build()
}

/// How a question went, or its body.
fn get_body(url: &str, key: &str) -> Result<String, (Outcome, String)> {
    match agent().get(url).call() {
        Ok(resp) => {
            let mut body = String::new();
            use std::io::Read;
            // (a forecast answer is some 20 KB: room for it, and no more)
            if resp
                .into_reader()
                .take(256 * 1024)
                .read_to_string(&mut body)
                .is_err()
            {
                return Err((Outcome::Failed, "the answer could not be read".into()));
            }
            Ok(body)
        }
        Err(ureq::Error::Status(401, _)) => {
            Err((Outcome::Unauthorized, "the key was refused".into()))
        }
        Err(ureq::Error::Status(429, _)) => Err((Outcome::TooMany, "too many questions".into())),
        Err(ureq::Error::Status(code, _)) => {
            Err((Outcome::Failed, format!("the service answered {code}")))
        }
        // (a transport error names the address it failed on: only its kind goes on)
        Err(ureq::Error::Transport(t)) => {
            Err((Outcome::Failed, cut(&format!("{}", t.kind()), key)))
        }
    }
}

/// What the forecast question brought.
#[derive(Debug, Clone)]
pub struct FetchedForecast {
    pub outcome: Outcome,
    /// The steps, oldest first; empty when there are none.
    pub steps: Vec<Reading>,
    pub why: String,
}

/// The forecast at `place` (blocking, a few seconds at most: call it off the frame).
pub fn fetch_forecast(key: &str, place: &Place) -> FetchedForecast {
    let fail = |outcome, why: String| FetchedForecast {
        outcome,
        steps: Vec::new(),
        why,
    };
    let body = match get_body(&forecast_url(key, place), key) {
        Ok(b) => b,
        Err((o, why)) => return fail(o, why),
    };
    match parse_forecast(&body) {
        Ok(steps) => FetchedForecast {
            outcome: Outcome::Ok,
            steps,
            why: String::new(),
        },
        Err(ParseError::Api { cod: 401, .. }) => {
            fail(Outcome::Unauthorized, "the key was refused".into())
        }
        Err(ParseError::Api { cod: 429, .. }) => {
            fail(Outcome::TooMany, "too many questions".into())
        }
        Err(e) => fail(Outcome::Failed, cut(&format!("{e:?}"), key)),
    }
}

/// The weather at `place` now (blocking, a few seconds at most: call it off the frame).
pub fn fetch_current(key: &str, place: &Place) -> Fetched {
    let fail = |outcome, why: String| Fetched {
        outcome,
        reading: None,
        why,
    };
    let body = match get_body(&current_url(key, place), key) {
        Ok(b) => b,
        Err((o, why)) => return fail(o, why),
    };
    match parse_current(&body) {
        Ok(r) => Fetched {
            outcome: Outcome::Ok,
            reading: Some(r),
            why: String::new(),
        },
        Err(ParseError::Api { cod: 401, .. }) => {
            fail(Outcome::Unauthorized, "the key was refused".into())
        }
        Err(ParseError::Api { cod: 429, .. }) => {
            fail(Outcome::TooMany, "too many questions".into())
        }
        Err(e) => fail(Outcome::Failed, cut(&format!("{e:?}"), key)),
    }
}
