//! Requests put together, answers taken apart, and checks of what callers give us.

use http::{HeaderValue, Method, Request, Response};
use serde_json::Value;

use crate::error::Error;
use crate::online::{Answer, Avoid, By, Pairs, Place, Route, Said, Way};
use crate::point::Point;
use crate::table::{LONGEST, Leg, PAIRS};

/// What we call ourselves.
pub(crate) const AGENT: &str = concat!("maps/", env!("CARGO_PKG_VERSION"));

/// How long an answer may be. The longest ways with all their points have a few megabytes; once read it takes up to 25 times as much memory.
const ANSWER: usize = 16 * 1024 * 1024;

/// How many stops a way may have.
const STOPS: usize = 500;

/// A request; what stands in a header with a key is not shown by `Debug`.
pub(crate) fn request(
    method: Method,
    address: &str,
    headers: &[(&'static str, &str)],
    body: Vec<u8>,
) -> Result<Request<Vec<u8>>, Error> {
    let mut out = Request::builder()
        .method(method)
        .uri(address)
        .header("accept", "application/json");
    for (name, value) in headers {
        let mut value = HeaderValue::from_str(value).map_err(|_| Error::BadKey("key"))?;
        value.set_sensitive(name.ends_with("-key"));
        out = out.header(*name, value);
    }
    out.body(body).map_err(|_| Error::TooLarge("text"))
}

/// Joined as a form is sent: `a=1&b=2`, everything but letters, digits and `-._~` as `%20`.
pub(crate) fn form(fields: &[(&str, String)]) -> String {
    let mut out = String::new();
    for (name, value) in fields {
        if !out.is_empty() {
            out.push('&');
        }
        escape(name, &mut out);
        out.push('=');
        escape(value, &mut out);
    }
    out
}

pub(crate) fn escape(text: &str, out: &mut String) {
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let digit = |n: u8| char::from_digit(u32::from(n), 16).unwrap_or('0');
            out.push('%');
            out.push(digit(byte >> 4).to_ascii_uppercase());
            out.push(digit(byte & 15).to_ascii_uppercase());
        }
    }
}

/// The JSON in an answer.
pub(crate) fn json(answer: &Response<Vec<u8>>) -> Answer<Value> {
    if answer.body().len() > ANSWER {
        return unclear(answer, "too_large");
    }
    match serde_json::from_slice(answer.body()) {
        Ok(value) => Answer::Done(value),
        Err(_) => unclear(answer, "damaged"),
    }
}

/// An answer that was not understood.
pub(crate) fn unclear<T>(answer: &Response<Vec<u8>>, code: &str) -> Answer<T> {
    Answer::Unknown(Said {
        code: code.to_owned(),
        text: format!("status {}", answer.status().as_u16()),
    })
}

/// An answer that says less than it has to.
pub(crate) fn lacking<T>(what: &str) -> Answer<T> {
    Answer::Unknown(Said {
        code: "damaged".to_owned(),
        text: what.to_owned(),
    })
}

/// A text in a JSON value, by names with `/` between; empty if there is none. Numbers count, too.
pub(crate) fn text(value: &Value, path: &str) -> String {
    match find(value, path) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

pub(crate) fn find<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('/')
        .try_fold(value, |value, name| value.get(name))
}

/// The places in a list. One without a position is left out, as nobody could go there; if none has any, the answer cannot be read.
pub(crate) fn all(found: &[Value], read: impl Fn(&Value) -> Option<Place>) -> Answer<Vec<Place>> {
    let places: Vec<Place> = found.iter().filter_map(read).collect();
    if places.is_empty() && !found.is_empty() {
        return lacking("location");
    }
    Answer::Done(places)
}

/// What is in a list; nothing if there is none.
pub(crate) fn list<'a>(value: &'a Value, path: &str) -> &'a [Value] {
    find(value, path)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// A number that is not negative, whether it is written as a number or as a text.
pub(crate) fn number(value: &Value, path: &str) -> Option<f64> {
    let number = match find(value, path)? {
        Value::Number(number) => number.as_f64()?,
        Value::String(text) => text.trim().parse().ok()?,
        _ => return None,
    };
    (number.is_finite() && number >= 0.0).then_some(number)
}

/// A way that can be: not longer than twice round the earth, and not a year.
pub(crate) fn leg(metres: f64, seconds: f64) -> Option<Leg> {
    let fits = metres <= f64::from(LONGEST.metres) && seconds <= f64::from(LONGEST.seconds);
    fits.then(|| Leg {
        metres: metres.round() as u32,
        seconds: seconds.round() as u32,
    })
}

/// A degree as providers take it: six digits, a hand's breadth.
pub(crate) fn degree(value: f64) -> String {
    format!("{value:.6}")
}

/// Checks a text that is searched for.
pub(crate) fn words(text: &str, most: usize, field: &'static str) -> Result<(), Error> {
    let seen = |c: char| {
        !c.is_whitespace() && !matches!(c, '\u{200B}'..='\u{200F}' | '\u{2060}' | '\u{FEFF}')
    };
    if !text.contains(seen) || text.chars().any(char::is_control) {
        return Err(Error::BadField(field));
    }
    if text.chars().count() > most {
        return Err(Error::TooLarge(field));
    }
    Ok(())
}

/// Checks a word of letters, digits, `-` and `_`; it may be empty.
pub(crate) fn token(text: &str, most: usize, field: &'static str) -> Result<(), Error> {
    let fine = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    if text.len() > most || !text.bytes().all(fine) {
        return Err(Error::BadField(field));
    }
    Ok(())
}

/// Checks a country, which may be empty.
pub(crate) fn country(text: &str) -> Result<(), Error> {
    if text.is_empty() || (text.len() == 2 && text.bytes().all(|b| b.is_ascii_uppercase())) {
        Ok(())
    } else {
        Err(Error::BadField("country"))
    }
}

/// Leaves out what is known to be in another country.
pub(crate) fn within_country(places: &mut Vec<Place>, country: &str) {
    if !country.is_empty() {
        let same = |p: &Place| p.parts.country_code.is_empty() || p.parts.country_code == country;
        places.retain(same);
    }
}

/// Checks where to search; gives the point if there is one.
pub(crate) fn around(near: Option<Point>, within: u32) -> Result<Option<Point>, Error> {
    match near {
        Some(point) if !point.is_real() => Err(Error::BadField("near")),
        Some(_) if !(1..=50_000).contains(&within) => Err(Error::BadField("within")),
        None if within != 0 => Err(Error::BadField("within")),
        near => Ok(near),
    }
}

/// Writes down how far places are from a point, leaves out those that are too far, and puts the nearest first.
pub(crate) fn sort(places: &mut Vec<Place>, near: Option<Point>, within: u32) {
    if let Some(near) = near {
        for place in places.iter_mut() {
            place.metres = Some(near.metres_to(place.point));
        }
        let far = |p: &Place| p.metres.unwrap_or(f64::MAX);
        places.retain(|p| far(p) <= f64::from(within));
        places.sort_by(|a, b| far(a).total_cmp(&far(b)));
    }
}

/// Checks a way that is asked for.
pub(crate) fn way(ask: &Way) -> Result<(), Error> {
    if ask.stops.len() < 2 || ask.stops.iter().any(|p| !p.is_real()) {
        return Err(Error::BadField("stops"));
    }
    if ask.stops.len() > STOPS {
        return Err(Error::TooLarge("stops"));
    }
    if ask.others && ask.stops.len() > 2 {
        return Err(Error::BadField("others"));
    }
    shuns(ask.by, ask.avoid)
}

/// Checks pairs that are asked for.
pub(crate) fn pairs(ask: &Pairs) -> Result<(), Error> {
    if ask.from.is_empty() || ask.from.iter().any(|p| !p.is_real()) {
        return Err(Error::BadField("from"));
    }
    if ask.to.iter().any(|p| !p.is_real()) {
        return Err(Error::BadField("to"));
    }
    let all = ask.from.len().checked_mul(ask.columns().len());
    if all.is_none_or(|all| all > PAIRS) {
        return Err(Error::TooLarge("table"));
    }
    shuns(ask.by, ask.avoid)
}

/// Only who drives can keep away from roads that are made for driving.
fn shuns(by: By, avoid: Avoid) -> Result<(), Error> {
    if matches!(by, By::Cycle | By::Walk) && avoid != Avoid::default() {
        return Err(Error::NotOffered("avoid"));
    }
    Ok(())
}

/// Puts the ways from stop to stop, each found by itself, behind each other. No way if there is none for one of them.
pub(crate) fn joined(parts: Vec<Vec<Route>>) -> Vec<Route> {
    if parts.len() == 1 {
        return parts.into_iter().next().unwrap_or_default();
    }
    let mut whole: Option<Route> = None;
    for part in parts {
        let Some(part) = part.into_iter().next() else {
            return Vec::new();
        };
        match &mut whole {
            None => whole = Some(part),
            Some(whole) => {
                whole.metres = whole.metres.saturating_add(part.metres);
                whole.seconds = whole.seconds.saturating_add(part.seconds);
                whole.legs.extend(part.legs);
                for point in part.path {
                    along(&mut whole.path, point);
                }
                whole.toll = crate::money::both(std::mem::take(&mut whole.toll), part.toll);
            }
        }
    }
    whole.into_iter().collect()
}

/// Adds a point to a way, if it is not already there.
pub(crate) fn along(path: &mut Vec<Point>, point: Point) {
    if path.last() != Some(&point) {
        path.push(point);
    }
}

/// The answers one after the other, each understood by itself: the first that is not `Done` is the answer to all.
pub(crate) fn each<T>(
    answers: &[Response<Vec<u8>>],
    wanted: usize,
    mut read: impl FnMut(usize, &Response<Vec<u8>>) -> Answer<T>,
) -> Answer<Vec<T>> {
    if answers.len() != wanted {
        return Answer::Unknown(Said {
            code: "damaged".to_owned(),
            text: format!("{} answers to {wanted} requests", answers.len()),
        });
    }
    let mut out = Vec::with_capacity(wanted);
    for (at, answer) in answers.iter().enumerate() {
        match read(at, answer) {
            Answer::Done(value) => out.push(value),
            Answer::Refused(why, said) => return Answer::Refused(why, said),
            Answer::Unknown(said) => return Answer::Unknown(said),
        }
    }
    Answer::Done(out)
}
