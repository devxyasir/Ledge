//! World clock cities and stopwatch maths. Pure, so it is tested without Windows.
//! A city is stored as `Name|UTC+04:00` (fixed offset; the user can edit it
//! when a place changes its clocks, and presets carry the common offsets).
use crate::date::{clock, minutes, Date};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct City {
    pub name: String,
    /// Minutes east of UTC.
    pub offset: i64,
}

pub const PRESETS: &[(&str, i64)] = &[
    ("Dubai", 240),
    ("Karachi", 300),
    ("Lahore", 300),
    ("London", 0),
    ("Warsaw", 60),
    ("Berlin", 60),
    ("Istanbul", 180),
    ("Mumbai", 330),
    ("Singapore", 480),
    ("Tokyo", 540),
    ("Sydney", 600),
    ("New York", -300),
    ("Chicago", -360),
    ("Los Angeles", -480),
    ("Toronto", -300),
    ("Riyadh", 180),
    ("Doha", 180),
    ("Kabul", 270),
    ("Dhaka", 360),
    ("Beijing", 480),
];

/// How many extra time zones the calendar card shows. The parser
/// accepts more, so a hand-written list loses nothing; the card and
/// the settings copy both stop at two.
pub const MAX_SHOWN: usize = 2;

pub fn preset(name: &str) -> Option<City> {
    PRESETS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name.trim())).map(|(n, o)| City { name: n.to_string(), offset: *o })
}

/// `Dubai|UTC+04:00`, `Dubai +4`, `Dubai` (preset), `Home|-05:30`.
pub fn parse_city(s: &str) -> Option<City> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(c) = preset(s) {
        return Some(c);
    }
    let (name, off) = s.rsplit_once(['|', ' '])?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let off = off.trim().trim_start_matches("UTC").trim_start_matches("utc");
    let (sign, rest) = match off.strip_prefix('-') {
        Some(r) => (-1i64, r),
        None => (1i64, off.strip_prefix('+').unwrap_or(off)),
    };
    let (h, m) = match rest.split_once(':') {
        Some((h, m)) => (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?),
        None => (rest.parse::<i64>().ok()?, 0),
    };
    if !(0..=14).contains(&h) || !(0..60).contains(&m) {
        return None;
    }
    Some(City { name: name.to_string(), offset: sign * (h * 60 + m) })
}

pub fn format_city(c: &City) -> String {
    let (sign, a) = if c.offset < 0 { ('-', -c.offset) } else { ('+', c.offset) };
    format!("{}|UTC{sign}{:02}:{:02}", c.name, a / 60, a % 60)
}

pub fn parse_cities(list: &[String]) -> Vec<City> {
    let mut out: Vec<City> = Vec::new();
    for s in list {
        for part in s.split([',', ';']) {
            if let Some(c) = parse_city(part) {
                if !out.iter().any(|x| x.name.eq_ignore_ascii_case(&c.name)) {
                    out.push(c);
                }
            }
        }
    }
    out.truncate(8);
    out
}

/// Time in `city` when it is `utc_secs` in UTC. Returns (date, "13:05").
pub fn city_time(utc_secs: i64, c: &City, h24: bool) -> (Date, String) {
    let local = utc_secs + c.offset * 60;
    (Date::of(local), clock(minutes(local), h24))
}

/// `0:07.3`, `12:34.5`, `1:02:03.4` for the stopwatch.
pub fn stopwatch(elapsed_ms: u128) -> String {
    let tenth = (elapsed_ms / 100) as u64;
    let (s, t) = (tenth / 10, tenth % 10);
    if s >= 3600 {
        format!("{}:{:02}:{:02}.{t}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}.{t}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cities_parse_every_written_form() {
        assert_eq!(parse_city("Dubai").unwrap().offset, 240);
        assert_eq!(parse_city("dubai|UTC+04:00").unwrap().offset, 240);
        assert_eq!(parse_city("Home +4").unwrap().offset, 240);
        assert_eq!(parse_city("Mumbai|UTC+05:30").unwrap().offset, 330);
        assert_eq!(parse_city("New York|-05:00").unwrap().offset, -300);
        assert!(parse_city("Nowhere|UTC+99:00").is_none());
        assert!(parse_city("").is_none());
        assert_eq!(format_city(&parse_city("Karachi").unwrap()), "Karachi|UTC+05:00");
        let v = parse_cities(&["Dubai, London".into(), "Dubai".into(), "Tokyo".into()]);
        assert_eq!(v.len(), 3);
    }
    #[test]
    fn more_zones_parse_than_the_card_shows() {
        let v = parse_cities(&["Dubai, London, Tokyo, Karachi".into()]);
        assert_eq!(v.len(), 4, "the parser keeps them all");
        assert_eq!(v.iter().take(MAX_SHOWN).count(), 2, "the card shows two");
    }
    #[test]
    fn city_time_crosses_midnight() {
        // 2026-12-26 22:30 UTC is already 27 Dec in Dubai, still 26th in New York.
        let utc = Date::new(2026, 12, 26).at(22 * 60 + 30);
        assert_eq!(city_time(utc, &preset("Dubai").unwrap(), true), (Date::new(2026, 12, 27), "2:30".into()));
        assert_eq!(city_time(utc, &preset("New York").unwrap(), false), (Date::new(2026, 12, 26), "5:30 PM".into()));
    }
    #[test]
    fn stopwatch_formats() {
        assert_eq!(stopwatch(7_340), "0:07.3");
        assert_eq!(stopwatch(754_500), "12:34.5");
        assert_eq!(stopwatch(3_723_400), "1:02:03.4");
    }
}
