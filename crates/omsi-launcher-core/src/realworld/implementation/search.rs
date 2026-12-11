//! Finding a place by its name (OpenStreetMap's Nominatim), politely by construction: only
//! when the player presses Search (never while typing), one question a second at most, an
//! identifying User-Agent, and only the text typed is sent.

/// Who asks (Nominatim's rules want an application named, not a library's default).
pub const USER_AGENT: &str = "ProjectDepot (+https://github.com/OmsiModsBR/depot)";

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The question for `query`, None for a text too short (under 3 letters) or too long to be
/// a place.
pub fn search_url(query: &str) -> Option<String> {
    let q = query.trim();
    if q.chars().count() < 3 || q.len() > 200 {
        return None;
    }
    Some(format!(
        "https://nominatim.openstreetmap.org/search?q={}&format=jsonv2&limit=5",
        percent_encode(q)
    ))
}

/// A place found.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub name: String,
    pub kind: String,
    pub lat: f64,
    pub lon: f64,
}

pub(crate) fn parse_search(body: &str) -> Vec<Hit> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
        return Vec::new();
    };
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|o| {
                    Some(Hit {
                        name: o.get("display_name")?.as_str()?.chars().take(160).collect(),
                        kind: o
                            .get("type")
                            .and_then(|t| t.as_str())
                            .unwrap_or("")
                            .to_string(),
                        lat: o.get("lat")?.as_str()?.parse().ok()?,
                        lon: o.get("lon")?.as_str()?.parse().ok()?,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The places named `query` (blocking: call it off the frame). Asks at most once a second,
/// for the whole program; the same text asked again is answered from memory.
#[cfg(not(target_os = "android"))]
pub fn search_places(query: &str) -> Result<Vec<Hit>, String> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    static SEEN: Mutex<Option<HashMap<String, Vec<Hit>>>> = Mutex::new(None);
    let key = query.trim().to_lowercase();
    if let Some(h) = SEEN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(&key))
    {
        return Ok(h.clone());
    }
    let url = search_url(query).ok_or_else(|| "type at least three letters".to_string())?;
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = *last {
            let wait = Duration::from_millis(1100).saturating_sub(t.elapsed());
            std::thread::sleep(wait);
        }
        *last = Some(Instant::now());
    }
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(8))
        .user_agent(USER_AGENT)
        .build();
    let body = agent
        .get(&url)
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(c, _) => format!("the search answered {c}"),
            ureq::Error::Transport(t) => format!("{}", t.kind()),
        })?
        .into_string()
        .map_err(|_| "the answer could not be read".to_string())?;
    let hits = parse_search(&body);
    SEEN.lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(key, hits.clone());
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_reads_as_places_and_junk_as_none() {
        let hits = parse_search(
            r#"[{"display_name":"Santana, São Paulo","type":"suburb","lat":"-23.5030","lon":"-46.6251"},{"display_name":"no coordinates"}]"#,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, "suburb");
        assert!((hits[0].lat + 23.503).abs() < 1e-9);
        assert!(parse_search("<html>").is_empty());
        assert!(parse_search(r#"{"error":"x"}"#).is_empty());
    }
}
