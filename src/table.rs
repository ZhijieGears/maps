//! How far it is and how long it takes between many points.

use crate::error::Error;
use crate::point::Point;

/// How many pairs a table may have: 50 MB. Enough for 2000 stops and 500 cars that all start elsewhere.
pub(crate) const PAIRS: usize = 6_250_000;

/// A way from one point to another, without the points in between.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Leg {
    /// How long it is.
    pub metres: u32,
    /// How long it takes.
    pub seconds: u32,
}

/// What stands where there is no way.
const NONE: Leg = Leg {
    metres: u32::MAX,
    seconds: u32::MAX,
};

impl Leg {
    /// Whether there is a way at all.
    pub(crate) fn is_there(&self) -> bool {
        self.metres != u32::MAX
    }
}

/// The longest one: twice round the earth, and a year.
pub(crate) const LONGEST: Leg = Leg {
    metres: 80_000_000,
    seconds: 31_536_000,
};

/// The ways from each of some points (rows) to each of some points (columns).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    rows: usize,
    columns: usize,
    legs: Vec<Leg>,
    unsure: Vec<(usize, usize)>,
}

impl Table {
    /// From what you know: `leg(row, column)` is asked for each pair; `None` is no way.
    ///
    /// `TooLarge("table")` for more than 6,250,000 pairs, `BadField("leg")` for one longer than 80,000 km or a year.
    pub fn new(
        rows: usize,
        columns: usize,
        mut leg: impl FnMut(usize, usize) -> Option<Leg>,
    ) -> Result<Self, Error> {
        let mut table = Self::empty(rows, columns)?;
        for (at, place) in table.legs.iter_mut().enumerate() {
            if let Some(leg) = leg(at / columns, at % columns) {
                if leg.metres > LONGEST.metres || leg.seconds > LONGEST.seconds {
                    return Err(Error::BadField("leg"));
                }
                *place = leg;
            }
        }
        Ok(table)
    }

    /// A guess without a provider, between each two of some points: straight over the ground, times `detour` (roads are about 1.3 times as long as the straight way), at `speed` in kilometres an hour.
    pub fn guess(points: &[Point], detour: f64, speed: f64) -> Result<Self, Error> {
        if points.iter().any(|p| !p.is_real()) {
            return Err(Error::BadField("point"));
        }
        if !(1.0..=10.0).contains(&detour) {
            return Err(Error::BadField("detour"));
        }
        if !(1.0..=1000.0).contains(&speed) {
            return Err(Error::BadField("speed"));
        }
        let all = points.len();
        let mut table = Self::empty(all, all)?;
        for (row, one) in points.iter().enumerate() {
            for (column, two) in points.iter().enumerate().skip(row) {
                // At most 200,000 km at 1 km/h: a year is not enough for that, so it is cut.
                let metres = (one.metres_to(*two) * detour).min(f64::from(LONGEST.metres));
                let seconds = (metres * 3.6 / speed).min(f64::from(LONGEST.seconds));
                let leg = Leg {
                    metres: metres.round() as u32,
                    seconds: seconds.round() as u32,
                };
                table.set(row, column, leg);
                table.set(column, row, leg);
            }
        }
        Ok(table)
    }

    /// One without any way in it.
    pub(crate) fn empty(rows: usize, columns: usize) -> Result<Self, Error> {
        let pairs = rows.checked_mul(columns).filter(|n| *n <= PAIRS);
        Ok(Self {
            rows,
            columns,
            legs: vec![NONE; pairs.ok_or(Error::TooLarge("table"))?],
            unsure: Vec::new(),
        })
    }

    pub(crate) fn set(&mut self, row: usize, column: usize, leg: Leg) {
        if let Some(place) = self.legs.get_mut(row * self.columns + column) {
            *place = Leg {
                metres: leg.metres.min(LONGEST.metres),
                seconds: leg.seconds.min(LONGEST.seconds),
            };
        }
    }

    #[cfg(feature = "online")]
    pub(crate) fn doubt(&mut self, row: usize, column: usize) {
        self.unsure.push((row, column));
    }

    /// The same with rows and columns changed.
    pub(crate) fn turned(&self) -> Self {
        let mut legs = Vec::with_capacity(self.legs.len());
        for column in 0..self.columns {
            legs.extend(self.legs.iter().skip(column).step_by(self.columns.max(1)));
        }
        Self {
            rows: self.columns,
            columns: self.rows,
            legs,
            unsure: Vec::new(),
        }
    }

    /// From how many points.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// To how many points.
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// The way from one to another. `None` if there is none, if nobody knows ([`Table::unsure`]), and for a row or column that is not there.
    pub fn get(&self, row: usize, column: usize) -> Option<Leg> {
        if row >= self.rows || column >= self.columns {
            return None;
        }
        let leg = self.legs.get(row * self.columns + column)?;
        leg.is_there().then_some(*leg)
    }

    /// All ways from one point; where there is none stands one that `is_there` says no to.
    pub(crate) fn row(&self, row: usize) -> &[Leg] {
        let from = row.saturating_mul(self.columns);
        let to = from.saturating_add(self.columns);
        self.legs.get(from..to).unwrap_or(&[])
    }

    /// The pairs for which the provider failed to say anything, as (row, column): there may be a way. Ask for them again.
    pub fn unsure(&self) -> &[(usize, usize)] {
        &self.unsure
    }
}
