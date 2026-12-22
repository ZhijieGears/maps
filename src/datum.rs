//! The positions Chinese maps use, which are moved against those of GPS by up to some hundred metres.
//!
//! The formula of GCJ-02 was never published officially; this is the one everybody uses. It agrees with maps within a metre or so.

use std::f64::consts::PI;

use crate::point::Point;

/// The long half axis and the flatness this formula was made with.
const AXIS: f64 = 6_378_245.0;
const FLAT: f64 = 0.006_693_421_622_965_943;

/// Where positions are moved: south, west, north, east. Roughly China without Taiwan.
const IN: [[f64; 4]; 6] = [
    [42.8899, 79.4462, 49.2204, 96.3300],
    [39.3742, 109.6872, 54.1415, 135.0002],
    [29.5297, 73.1246, 42.8899, 124.143_255],
    [26.7186, 82.9684, 29.5297, 97.0352],
    [20.414_096, 97.0253, 29.5297, 124.367_395],
    [17.871_542, 107.975_793, 20.414_096, 111.744_104],
];
const OUT: [[f64; 4]; 6] = [
    [21.785_006, 119.921_265, 25.398_623, 122.497_559],
    [20.0988, 101.8652, 22.2840, 106.6650],
    [20.4878, 106.4525, 21.5422, 108.0510],
    [50.3257, 109.0323, 55.8175, 119.1270],
    [49.5574, 127.4568, 55.8175, 137.0227],
    [42.5692, 131.2662, 44.8922, 137.0227],
];

fn is_moved(point: Point) -> bool {
    let holds = |[south, west, north, east]: &[f64; 4]| {
        (*south..=*north).contains(&point.lat) && (*west..=*east).contains(&point.lon)
    };
    IN.iter().any(holds) && !OUT.iter().any(holds)
}

fn moved(point: Point) -> Point {
    let (x, y) = (point.lon - 105.0, point.lat - 35.0);
    let waves = |a: f64, b: f64, c: f64, d: f64, v: f64| {
        let sum = a * (v * PI).sin()
            + b * (v / 3.0 * PI).sin()
            + c * (v / 12.0 * PI).sin()
            + d * (v / 30.0 * PI).sin();
        sum * 2.0 / 3.0
    };
    let common = (20.0 * (6.0 * x * PI).sin() + 20.0 * (2.0 * x * PI).sin()) * 2.0 / 3.0;
    let root = x.abs().sqrt();
    let lat = -100.0
        + 2.0 * x
        + 3.0 * y
        + 0.2 * y * y
        + 0.1 * x * y
        + 0.2 * root
        + common
        + waves(20.0, 40.0, 160.0, 320.0, y);
    let lon = 300.0
        + x
        + 2.0 * y
        + 0.1 * x * x
        + 0.1 * x * y
        + 0.1 * root
        + common
        + waves(20.0, 40.0, 150.0, 300.0, x);
    let north = point.lat.to_radians();
    let magic = 1.0 - FLAT * north.sin().powi(2);
    let root = magic.sqrt();
    Point {
        lat: point.lat + lat * 180.0 / ((AXIS * (1.0 - FLAT)) / (magic * root) * PI),
        lon: point.lon + lon * 180.0 / (AXIS / root * north.cos() * PI),
    }
}

/// GPS → GCJ-02, as Amap, Tencent and Google have it in mainland China. Outside of China the point stays as it is.
pub fn to_gcj02(point: Point) -> Point {
    if is_moved(point) { moved(point) } else { point }
}

/// GCJ-02 → GPS, right to a centimetre against [`to_gcj02`].
pub fn from_gcj02(point: Point) -> Point {
    if !is_moved(point) {
        return point;
    }
    let mut out = point;
    for _ in 0..6 {
        let there = moved(out);
        out = Point {
            lat: out.lat + point.lat - there.lat,
            lon: out.lon + point.lon - there.lon,
        };
    }
    out
}

/// GPS → BD-09, as Baidu has it.
pub fn to_bd09(point: Point) -> Point {
    let point = to_gcj02(point);
    let far = point.lon.hypot(point.lat) + 0.000_02 * (point.lat * PI * 3000.0 / 180.0).sin();
    let angle = point.lat.atan2(point.lon) + 0.000_003 * (point.lon * PI * 3000.0 / 180.0).cos();
    Point {
        lat: far * angle.sin() + 0.006,
        lon: far * angle.cos() + 0.0065,
    }
}

/// BD-09 → GPS, right to a metre against [`to_bd09`].
pub fn from_bd09(point: Point) -> Point {
    let (x, y) = (point.lon - 0.0065, point.lat - 0.006);
    let far = x.hypot(y) - 0.000_02 * (y * PI * 3000.0 / 180.0).sin();
    let angle = y.atan2(x) - 0.000_003 * (x * PI * 3000.0 / 180.0).cos();
    from_gcj02(Point {
        lat: far * angle.sin(),
        lon: far * angle.cos(),
    })
}
