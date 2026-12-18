//! The question to OpenWeather. The key travels in the address (the service takes it no other
//! way), so the address is never logged and every error that leaves here has the key cut out.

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

/// The weather at `place` now (blocking, a few seconds at most: call it off the frame).
pub fn fetch_current(key: &str, place: &Place) -> Fetched {
    let url = current_url(key, place);
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(8))
        .user_agent(super::search::USER_AGENT)
        .build();
    let fail = |outcome, why: String| Fetched {
        outcome,
        reading: None,
        why,
    };
    match agent.get(&url).call() {
        Ok(resp) => {
            let mut body = String::new();
            use std::io::Read;
            if resp
                .into_reader()
                .take(64 * 1024)
                .read_to_string(&mut body)
                .is_err()
            {
                return fail(Outcome::Failed, "the answer could not be read".into());
            }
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
        Err(ureq::Error::Status(401, _)) => {
            fail(Outcome::Unauthorized, "the key was refused".into())
        }
        Err(ureq::Error::Status(429, _)) => fail(Outcome::TooMany, "too many questions".into()),
        Err(ureq::Error::Status(code, _)) => {
            fail(Outcome::Failed, format!("the service answered {code}"))
        }
        // (a transport error names the address it failed on: only its kind goes on)
        Err(ureq::Error::Transport(t)) => fail(Outcome::Failed, cut(&format!("{}", t.kind()), key)),
    }
}
