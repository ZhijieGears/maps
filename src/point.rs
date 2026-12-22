//! Positions on the earth, and what can be computed from them alone.

use crate::error::Error;

/// The long half axis of the earth in metres, as GPS has it.
const EQUATOR: f64 = 6_378_137.0;
/// How flat it is.
const FLAT: f64 = 1.0 / 298.257_223_563;
/// Its mean radius in metres.
const MEAN: f64 = 6_371_008.8;

/// A position in degrees as GPS gives it (WGS 84). North and east are positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Degrees north of the equator: -90 to 90.
    pub lat: f64,
    /// Degrees east of Greenwich: -180 to 180.
    pub lon: f64,
}

impl Point {
    /// One that can be. `BadField("point")` for what is not on the earth.
    pub fn new(lat: f64, lon: f64) -> Result<Self, Error> {
        let point = Self { lat, lon };
        if point.is_real() {
            Ok(point)
        } else {
            Err(Error::BadField("point"))
        }
    }

    /// Whether it is on the earth.
    pub fn is_real(&self) -> bool {
        self.lat.abs() <= 90.0 && self.lon.abs() <= 180.0
    }

    /// Metres to another one, straight over the ground; NaN if one of them is not real.
    ///
    /// Right to a few metres in a thousand kilometres (by Andoyer and Lambert); for two points nearly opposite each other on the globe to half a percent.
    pub fn metres_to(&self, other: Point) -> f64 {
        if !self.is_real() || !other.is_real() {
            return f64::NAN;
        }
        let half = sine_of_half(*self, other);
        let angle = 2.0 * half.sqrt().min(1.0).asin();
        if angle < 1e-12 {
            return 0.0;
        }
        // The formula breaks down near the opposite side of the globe.
        if angle > 3.1 {
            return MEAN * angle;
        }
        let reduced = |lat: f64| ((1.0 - FLAT) * lat.to_radians().tan()).atan();
        let (one, two) = (reduced(self.lat), reduced(other.lat));
        let wide = (other.lon - self.lon).to_radians();
        let half =
            ((two - one) / 2.0).sin().powi(2) + one.cos() * two.cos() * (wide / 2.0).sin().powi(2);
        let angle = 2.0 * half.sqrt().min(1.0).asin();
        if angle < 1e-12 {
            return 0.0;
        }
        let (sum, apart) = (f64::midpoint(one, two), (two - one) / 2.0);
        let x =
            (angle - angle.sin()) * (sum.sin() * apart.cos()).powi(2) / (angle / 2.0).cos().powi(2);
        let y =
            (angle + angle.sin()) * (sum.cos() * apart.sin()).powi(2) / (angle / 2.0).sin().powi(2);
        EQUATOR * (angle - FLAT / 2.0 * (x + y))
    }

    /// The direction to another one, in degrees from north over east: 0 to 360. 0 for the same point.
    pub fn bearing_to(&self, other: Point) -> f64 {
        let (one, two) = (self.lat.to_radians(), other.lat.to_radians());
        let wide = (other.lon - self.lon).to_radians();
        let east = wide.sin() * two.cos();
        let north = one.cos() * two.sin() - one.sin() * two.cos() * wide.cos();
        let degrees = east.atan2(north).to_degrees();
        if degrees < 0.0 {
            // -0.0…01 would otherwise become 360.
            (degrees + 360.0) % 360.0
        } else {
            degrees
        }
    }

    /// Which of `others` are nearest, nearest first: their numbers and metres. No more than `most`, none farther than `within`.
    pub fn nearest(&self, others: &[Point], most: usize, within: f64) -> Vec<(usize, f64)> {
        let mut all: Vec<(usize, f64)> = others
            .iter()
            .enumerate()
            .map(|(i, p)| (i, self.metres_to(*p)))
            .filter(|(_, metres)| *metres <= within)
            .collect();
        let order = |a: &(usize, f64), b: &(usize, f64)| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0));
        if most < all.len() {
            all.select_nth_unstable_by(most, order);
            all.truncate(most);
        }
        all.sort_unstable_by(order);
        all
    }
}

/// The square of the sine of half the angle between two points.
fn sine_of_half(a: Point, b: Point) -> f64 {
    let (one, two) = (a.lat.to_radians(), b.lat.to_radians());
    let wide = (b.lon - a.lon).to_radians();
    ((two - one) / 2.0).sin().powi(2) + one.cos() * two.cos() * (wide / 2.0).sin().powi(2)
}

/// A piece of the earth between two latitudes and two longitudes: to look up what is near in a table of your own before computing distances.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    /// Its southern edge.
    pub south: f64,
    /// Its western edge.
    pub west: f64,
    /// Its northern edge.
    pub north: f64,
    /// Its eastern edge: smaller than `west` if the area goes over the 180th degree.
    pub east: f64,
}

impl Area {
    /// The smallest one that holds everything within `metres` of a point.
    pub fn around(point: Point, metres: f64) -> Result<Self, Error> {
        if !point.is_real() {
            return Err(Error::BadField("point"));
        }
        if !(0.0..=20_100_000.0).contains(&metres) {
            return Err(Error::BadField("metres"));
        }
        // The earth is curved most tightly, from south to north, at the equator: 6335 km. Taking that everywhere makes the area half a percent too large, never too small.
        let high = (metres / 6_335_439.0).to_degrees();
        let (south, north) = (point.lat - high, point.lat + high);
        let all_round = Self {
            south: south.max(-90.0),
            west: -180.0,
            north: north.min(90.0),
            east: 180.0,
        };
        if south <= -90.0 || north >= 90.0 {
            return Ok(all_round);
        }
        let sine = high.to_radians().sin() / point.lat.to_radians().cos();
        if high >= 90.0 || sine >= 1.0 {
            return Ok(all_round);
        }
        let wide = sine.asin().to_degrees();
        let turn = |lon: f64| {
            if lon < -180.0 {
                lon + 360.0
            } else if lon > 180.0 {
                lon - 360.0
            } else {
                lon
            }
        };
        Ok(Self {
            south,
            west: turn(point.lon - wide),
            north,
            east: turn(point.lon + wide),
        })
    }

    /// Whether a point is in it; the edges belong to it.
    pub fn holds(&self, point: Point) -> bool {
        let wide = if self.west <= self.east {
            (self.west..=self.east).contains(&point.lon)
        } else {
            point.lon >= self.west || point.lon <= self.east
        };
        wide && (self.south..=self.north).contains(&point.lat)
    }
}
