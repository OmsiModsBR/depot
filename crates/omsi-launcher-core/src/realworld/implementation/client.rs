//! The question to OpenWeather. The key travels in the address (the service takes it no other
//! way), so the address is never logged and every error that leaves here has the key cut out.
//!
//! Which service answers depends on the key: a free account's key may be released only for
//! "One Call" (a separate subscription, 1,000 questions a day free), another only for
//! "Current weather". So the services are tried in turn (One Call 4.0, One Call 3.0, Current
//! weather 2.5) and the one that worked is asked first from then on. Every One Call question
//! is counted against the day's budget (`budget`), and none goes out once it is spent.

use super::super::domain::place::Place;
use super::super::domain::reading::{parse_current, parse_one_call, ParseError, Reading};
use super::super::domain::throttle::Outcome;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// What a question brought: how it went, the reading when there is one, and a short reason
/// for the log (never the address, never the key).
#[derive(Debug, Clone)]
pub struct Fetched {
    pub outcome: Outcome,
    pub reading: Option<Reading>,
    pub why: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Service {
    OneCall4,
    OneCall3,
    Current25,
}

const SERVICES: [Service; 3] = [Service::OneCall4, Service::OneCall3, Service::Current25];

/// The index in `SERVICES` that answered last (asked first next time).
static PREFERRED: AtomicUsize = AtomicUsize::new(0);

impl Service {
    fn counted(self) -> bool {
        self != Service::Current25
    }

    fn url(self, key: &str, lat: f64, lon: f64) -> String {
        match self {
            Service::OneCall4 => format!(
                "https://api.openweathermap.org/data/4.0/onecall/current?lat={lat:.2}&lon={lon:.2}&units=metric&appid={key}"
            ),
            Service::OneCall3 => format!(
                "https://api.openweathermap.org/data/3.0/onecall?lat={lat:.2}&lon={lon:.2}&exclude=minutely,hourly,daily,alerts&units=metric&appid={key}"
            ),
            Service::Current25 => format!(
                "https://api.openweathermap.org/data/2.5/weather?lat={lat:.2}&lon={lon:.2}&units=metric&appid={key}"
            ),
        }
    }

    fn parse(self, body: &str) -> Result<Reading, ParseError> {
        match self {
            Service::Current25 => parse_current(body),
            _ => parse_one_call(body),
        }
    }
}

fn cut(text: &str, key: &str) -> String {
    let t: String = text.chars().take(160).collect();
    if key.is_empty() {
        t
    } else {
        t.replace(key, "***")
    }
}

/// How one service answered.
enum Try {
    Got(Reading),
    /// This key is not released for this service (401, 403, 404, or such an error answer):
    /// the next one is tried.
    NotForThisKey(String),
    /// The answer to give as it is (too many, no network...).
    Final(Outcome, String),
}

fn ask(agent: &ureq::Agent, service: Service, key: &str, place: &Place) -> Try {
    let (lat, lon) = place.rounded();
    let not_for_key = |s: &str| Try::NotForThisKey(s.to_string());
    match agent.get(&service.url(key, lat, lon)).call() {
        Ok(resp) => {
            let mut body = String::new();
            use std::io::Read;
            if resp
                .into_reader()
                .take(64 * 1024)
                .read_to_string(&mut body)
                .is_err()
            {
                return Try::Final(Outcome::Failed, "the answer could not be read".into());
            }
            match service.parse(&body) {
                Ok(r) => Try::Got(r),
                Err(ParseError::Api {
                    cod: 401 | 403 | 404,
                    ..
                }) => not_for_key("refused"),
                Err(ParseError::Api { cod: 429, .. }) => {
                    Try::Final(Outcome::TooMany, "too many questions".into())
                }
                Err(e) => Try::Final(Outcome::Failed, cut(&format!("{e:?}"), key)),
            }
        }
        Err(ureq::Error::Status(401 | 403 | 404, _)) => not_for_key("refused"),
        Err(ureq::Error::Status(429, _)) => {
            Try::Final(Outcome::TooMany, "too many questions".into())
        }
        Err(ureq::Error::Status(code, _)) => {
            Try::Final(Outcome::Failed, format!("the service answered {code}"))
        }
        // (a transport error names the address it failed on: only its kind goes on)
        Err(ureq::Error::Transport(t)) => {
            Try::Final(Outcome::Failed, cut(&format!("{}", t.kind()), key))
        }
    }
}

/// The weather at `place` now (blocking, a few seconds at most: call it off the frame).
pub fn fetch_current(key: &str, place: &Place) -> Fetched {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(8))
        .user_agent(super::search::USER_AGENT)
        .build();
    let fail = |outcome, why: String| Fetched {
        outcome,
        reading: None,
        why,
    };
    let first = PREFERRED.load(Ordering::Relaxed).min(SERVICES.len() - 1);
    let mut spent_out = false;
    let mut refused = Vec::new();
    for i in (first..SERVICES.len()).chain(0..first) {
        let service = SERVICES[i];
        if service.counted() && !super::usage::spend() {
            spent_out = true;
            continue;
        }
        match ask(&agent, service, key, place) {
            Try::Got(r) => {
                PREFERRED.store(i, Ordering::Relaxed);
                return Fetched {
                    outcome: Outcome::Ok,
                    reading: Some(r),
                    why: String::new(),
                };
            }
            Try::NotForThisKey(w) => refused.push(format!("{service:?} {w}")),
            Try::Final(outcome, why) => return fail(outcome, why),
        }
    }
    if spent_out {
        return fail(
            Outcome::DayLimit,
            "today's budget of One Call questions is spent".into(),
        );
    }
    fail(
        Outcome::Unauthorized,
        format!("the key was refused ({})", refused.join(", ")),
    )
}
