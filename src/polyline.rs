//! A way over the ground as a short text, as Google invented it and most others took over.

use crate::error::Error;
use crate::point::Point;

/// How many points a way may have.
const MOST: usize = 1_000_000;

/// Puts a way into a text. `digits` behind the point: 5 as Google has it (about a metre), 6 as `polyline6` of OSRM.
pub fn to_polyline(way: &[Point], digits: u8) -> Result<String, Error> {
    let scale = scale(digits)?;
    if way.len() > MOST {
        return Err(Error::TooLarge("points"));
    }
    let mut out = String::with_capacity(way.len() * 6);
    let mut last = (0_i64, 0_i64);
    for point in way {
        if !point.is_real() {
            return Err(Error::BadField("point"));
        }
        // At most 1.8e9: fits.
        let now = (
            (point.lat * scale).round() as i64,
            (point.lon * scale).round() as i64,
        );
        put(now.0 - last.0, &mut out);
        put(now.1 - last.1, &mut out);
        last = now;
    }
    Ok(out)
}

/// The way in such a text. The same `digits` must be given it was made with: nothing in the text says it.
pub fn from_polyline(text: &str, digits: u8) -> Result<Vec<Point>, Error> {
    let scale = scale(digits)?;
    if text.len() > MOST * 12 {
        return Err(Error::TooLarge("points"));
    }
    let mut out = Vec::with_capacity((text.len() / 4).min(MOST));
    let mut bytes = text.bytes();
    let (mut lat, mut lon) = (0_i64, 0_i64);
    while let Some(first) = bytes.next() {
        lat += take(Some(first), &mut bytes)?;
        let next = bytes.next();
        lon += take(next, &mut bytes)?;
        let point = Point {
            lat: lat as f64 / scale,
            lon: lon as f64 / scale,
        };
        if !point.is_real() {
            return Err(Error::Damaged);
        }
        if out.len() == MOST {
            return Err(Error::TooLarge("points"));
        }
        out.push(point);
    }
    Ok(out)
}

fn scale(digits: u8) -> Result<f64, Error> {
    if !(1..=7).contains(&digits) {
        return Err(Error::BadField("digits"));
    }
    Ok(10_f64.powi(i32::from(digits)))
}

fn put(value: i64, out: &mut String) {
    let mut rest = (value << 1) ^ (value >> 63);
    loop {
        // Five bits and one that says whether more comes: 63 to 126, all of them printable.
        let five = (rest & 31) as u8;
        rest >>= 5;
        let more = if rest > 0 { 32 } else { 0 };
        out.push(char::from(five + more + 63));
        if rest == 0 {
            return;
        }
    }
}

fn take(first: Option<u8>, bytes: &mut std::str::Bytes<'_>) -> Result<i64, Error> {
    let mut value = 0_i64;
    let mut byte = first;
    for shift in (0..40).step_by(5) {
        let five = byte
            .and_then(|b| b.checked_sub(63))
            .filter(|b| *b < 64)
            .ok_or(Error::Damaged)?;
        value |= i64::from(five & 31) << shift;
        if five < 32 {
            return Ok((value >> 1) ^ -(value & 1));
        }
        byte = bytes.next();
    }
    Err(Error::Damaged)
}
