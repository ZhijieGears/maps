//! Which car goes where, and in which order.
//!
//! Slack induction by string removals (Christiaens and Vanden Berghe, 2020): again and again some neighbouring stops are taken out of the tours and put back where they cost least, and now and then a worse plan is accepted, ever more rarely. It is among the best methods known for this and needs no other parts.

use crate::error::Error;
use crate::table::{Leg, Table};

/// How many stops, cars and pairs of them a plan may have.
const STOPS: usize = 2_000;
const CARS: usize = 500;
/// How many kinds of load.
const KINDS: usize = 4;
/// How many windows a stop may have.
const WINDOWS: usize = 20;
/// Of how many neighbours we know who they are.
const NEAR: usize = 200;

/// A time between two times.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Window {
    /// From then on.
    pub from: u32,
    /// Until then.
    pub to: u32,
}

/// Somewhere to go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stop {
    /// Its row and column in the table.
    pub at: usize,
    /// How many seconds it takes there.
    pub stay: u32,
    /// When the work there may **begin**; a car that is too early waits. At most 20. Empty is always.
    pub open: Vec<Window>,
    /// How much of each kind of load it takes from the car (or gives to it: one of the two for the whole plan). At most 4 kinds, such as grams and litres.
    pub load: Vec<u32>,
    /// Which cars may go there, by their place in the list. `None` is all; an empty list is none.
    pub cars: Option<Vec<usize>>,
    /// How much it matters, if not all can be served: two of 1 are as much as one of 2. 1 by default.
    pub weight: u32,
}

impl Default for Stop {
    fn default() -> Self {
        Self {
            at: 0,
            stay: 0,
            open: Vec::new(),
            load: Vec::new(),
            cars: None,
            weight: 1,
        }
    }
}

/// Somebody who goes. Without anything set: a car without limits that starts at the first stop it serves and ends at the last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Car {
    /// Where it starts, as row in the table; `None` is wherever its first stop is.
    pub start: Option<usize>,
    /// Where it ends, as column in the table; `None` is wherever its last stop is.
    pub end: Option<usize>,
    /// It does not leave before `from` and is done at `to`.
    pub hours: Window,
    /// How much of each kind of load it can take, in the order of [`Stop::load`]. A kind not given has no limit.
    pub room: Vec<u32>,
    /// How many stops it may make.
    pub stops: usize,
    /// How far it may go.
    pub metres: u32,
    /// What it costs to use it at all.
    pub price: u32,
    /// What a kilometre costs.
    pub per_km: u32,
    /// What an hour on the road costs. Waiting and working at stops is not counted.
    pub per_hour: u32,
}

impl Default for Car {
    fn default() -> Self {
        Self {
            start: None,
            end: None,
            hours: Window {
                from: 0,
                to: u32::MAX,
            },
            room: Vec::new(),
            stops: usize::MAX,
            metres: u32::MAX,
            price: 0,
            per_km: 1,
            per_hour: 0,
        }
    }
}

/// Who goes where.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// The tours of the cars that are used, in the order of the cars.
    pub tours: Vec<Tour>,
    /// Stops nobody goes to.
    pub left: Vec<Left>,
    /// What it costs together, in what prices are given in.
    pub cost: f64,
}

/// What one car does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tour {
    /// Which car, by its place in the list.
    pub car: usize,
    /// When it leaves its start: as late as it can without coming home later.
    pub leave: u32,
    /// Where it goes, in this order.
    pub visits: Vec<Visit>,
    /// When it is at its end; without an end, when it is done at the last stop.
    pub done: u32,
    /// How far it goes.
    pub metres: u64,
    /// How many seconds it is on the road.
    pub seconds: u32,
}

/// A stop on a tour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Visit {
    /// Which stop, by its place in the list.
    pub stop: usize,
    /// When the car is there.
    pub arrive: u32,
    /// When the work begins: later than `arrive` if it has to wait.
    pub begin: u32,
    /// When it goes on.
    pub leave: u32,
}

/// A stop nobody goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Left {
    /// Which stop, by its place in the list.
    pub stop: usize,
    /// Why.
    pub why: Unserved,
}

/// Why nobody goes to a stop. Said for the car that comes closest to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Unserved {
    /// None of the cars may go there.
    Cars,
    /// There is no way there from where the cars start, or none from there to where they end.
    NoWay,
    /// Even an empty car has not enough room, or may make no stop.
    Room,
    /// Even a car that goes only there goes too far.
    TooFar,
    /// Even a car that goes only there is too late, or not home in time.
    TooLate,
    /// A car could go there, but then not to others that matter as much or more.
    Busy,
}

/// Finds a good plan: first as many stops as possible, by their weight, then as cheap as possible.
///
/// `tries` is how long to look: 0 for a number that suits the size. The same input gives the same plan.
///
/// `BadStop` and `BadCar` for what cannot be so, `TooLarge` for more than 2000 stops or 500 cars.
pub fn plan(table: &Table, stops: &[Stop], cars: &[Car], tries: u32) -> Result<Plan, Error> {
    check(table, stops, cars)?;
    let mut work = Work::new(table, stops, cars);
    work.run(tries);
    Ok(work.plan())
}

fn check(table: &Table, stops: &[Stop], cars: &[Car]) -> Result<(), Error> {
    if stops.len() > STOPS {
        return Err(Error::TooLarge("stops"));
    }
    if cars.len() > CARS {
        return Err(Error::TooLarge("cars"));
    }
    if table.rows() != table.columns() {
        return Err(Error::BadField("table"));
    }
    let known = |at: &usize| *at < table.rows();
    for (which, stop) in stops.iter().enumerate() {
        let open = |w: &Window| w.from <= w.to;
        let checks = [
            (known(&stop.at), "at"),
            (stop.load.len() <= KINDS, "load"),
            ((1..=1_000_000).contains(&stop.weight), "weight"),
            (
                stop.cars.iter().flatten().all(|car| *car < cars.len()),
                "cars",
            ),
            (
                stop.open.len() <= WINDOWS && stop.open.iter().all(open),
                "open",
            ),
        ];
        if let Some((_, field)) = checks.iter().find(|(fine, _)| !fine) {
            return Err(Error::BadStop(which, field));
        }
    }
    for (which, car) in cars.iter().enumerate() {
        let checks = [
            (car.start.iter().all(known), "start"),
            (car.end.iter().all(known), "end"),
            (car.hours.from <= car.hours.to, "hours"),
            (car.room.len() <= KINDS, "room"),
        ];
        if let Some((_, field)) = checks.iter().find(|(fine, _)| !fine) {
            return Err(Error::BadCar(which, field));
        }
    }
    Ok(())
}

/// A stop, ready to compute with. Times are `i64`: sums of them cannot overflow.
struct Goal {
    at: usize,
    stay: i64,
    /// Sorted by their beginning, without any overlap.
    open: Vec<(i64, i64)>,
    load: [u64; KINDS],
    weight: u64,
    /// How far it is from where the first car starts.
    far: f64,
    /// For how long it is open.
    wide: f64,
}

impl Goal {
    /// The first time work can begin for somebody there at `time`.
    fn first(&self, time: i64) -> Option<i64> {
        if self.open.is_empty() {
            return Some(time);
        }
        let (from, _) = self.open.iter().find(|(_, to)| *to >= time)?;
        Some(time.max(*from))
    }

    /// The last time work can begin that is not after `time`.
    fn last(&self, time: i64) -> Option<i64> {
        if self.open.is_empty() {
            return Some(time);
        }
        let (_, to) = self.open.iter().rev().find(|(from, _)| *from <= time)?;
        Some(time.min(*to))
    }
}

/// A car, ready to compute with.
struct Wagon {
    start: Option<usize>,
    end: Option<usize>,
    from: i64,
    to: i64,
    room: [u64; KINDS],
    stops: usize,
    metres: u64,
    price: f64,
    per_metre: f64,
    per_second: f64,
    /// Cars with the same number are all alike.
    kind: usize,
}

impl Wagon {
    fn cost(&self, leg: Leg) -> f64 {
        f64::from(leg.metres) * self.per_metre + f64::from(leg.seconds) * self.per_second
    }
}

/// The tour of a car while we are looking.
#[derive(Clone, Default)]
struct Trip {
    calls: Vec<Call>,
    /// The way from the last one to the end.
    home: Leg,
    load: [u64; KINDS],
    metres: u64,
    cost: f64,
}

/// A stop on a trip.
#[derive(Clone, Copy)]
struct Call {
    /// Which stop.
    stop: u32,
    /// Its row and column in the table.
    at: usize,
    /// The way there from the one before.
    leg: Leg,
    /// When the car goes on at the earliest.
    free: i64,
    /// When work must begin, so that the rest still works.
    latest: i64,
}

struct Work<'a> {
    table: &'a Table,
    /// The same with rows and columns changed: the ways to a point lie together.
    back: Table,
    goals: Vec<Goal>,
    wagons: Vec<Wagon>,
    /// Whether an empty car of each kind was looked at.
    seen: Vec<bool>,
    /// Whether there are stops that are not always open.
    timed: bool,
    /// Whether some stops matter more than others.
    weighed: bool,
    /// Whether a car may go to a stop, by stop and then car; empty if all may.
    allowed: Vec<bool>,
    /// The nearest other stops of each, nearest first.
    near: Vec<Vec<u32>>,
    /// Cars that must not be used for now.
    parked: Vec<bool>,
    /// Which part of its price a car of each kind costs when we look where to put a stop: 1 but while tours are made anew.
    share: Vec<f64>,
    now: State,
    best: State,
    random: Random,
    /// After how many more places one is not seen.
    unseen: u32,
}

/// A plan while we are looking.
#[derive(Clone, Default)]
struct State {
    trips: Vec<Trip>,
    /// On which trip a stop is; `NOBODY` for none.
    who: Vec<u32>,
    left: Vec<u32>,
    missing: u64,
    cost: f64,
}

const NOBODY: u32 = u32::MAX;

/// Where to put a stop.
#[derive(Clone, Copy)]
struct Spot {
    car: usize,
    place: usize,
    cost: f64,
}

impl<'a> Work<'a> {
    fn new(table: &'a Table, stops: &[Stop], cars: &[Car]) -> Self {
        let mut goals: Vec<Goal> = stops.iter().map(goal).collect();
        let allowed = if stops.iter().any(|s| s.cars.is_some()) {
            let mut allowed = Vec::with_capacity(stops.len() * cars.len());
            for stop in stops {
                allowed.extend(
                    (0..cars.len()).map(|c| stop.cars.as_ref().is_none_or(|all| all.contains(&c))),
                );
            }
            allowed
        } else {
            Vec::new()
        };
        let mut wagons: Vec<Wagon> = Vec::with_capacity(cars.len());
        let mut kinds: Vec<usize> = Vec::new();
        for (this, car) in cars.iter().enumerate() {
            let alike = |other: &usize| {
                cars.get(*other) == Some(car)
                    && (0..stops.len()).all(|s| {
                        allowed.get(s * cars.len() + this) == allowed.get(s * cars.len() + other)
                    })
            };
            let kind = kinds.iter().position(alike).unwrap_or_else(|| {
                kinds.push(this);
                kinds.len() - 1
            });
            wagons.push(wagon(car, kind));
        }
        if let Some(first) = wagons.first() {
            for goal in &mut goals {
                let leg = way(table, first.start, Some(goal.at));
                goal.far = leg.map_or(f64::MAX, |leg| first.cost(leg));
            }
        }
        let near = near(table, &goals, wagons.first());
        let start = State {
            trips: vec![Trip::default(); wagons.len()],
            who: vec![NOBODY; goals.len()],
            left: (0..goals.len()).map(|s| s as u32).collect(),
            missing: goals.iter().map(|g| g.weight).sum(),
            cost: 0.0,
        };
        Self {
            table,
            back: table.turned(),
            unseen: 0,
            parked: vec![false; wagons.len()],
            wagons,
            seen: vec![false; kinds.len()],
            share: vec![1.0; kinds.len()],
            timed: goals.iter().any(|g| !g.open.is_empty()),
            weighed: goals
                .windows(2)
                .any(|w| matches!(w, [a, b] if a.weight != b.weight)),
            goals,
            allowed,
            near,
            best: start.clone(),
            now: start,
            random: Random(0x5EED_0FA1_1701_2026),
        }
    }

    fn may(&self, stop: usize, car: usize) -> bool {
        self.allowed.is_empty()
            || self
                .allowed
                .get(stop * self.wagons.len() + car)
                .is_some_and(|a| *a)
    }
}

fn goal(stop: &Stop) -> Goal {
    let mut open: Vec<(i64, i64)> = Vec::with_capacity(stop.open.len());
    let mut windows = stop.open.clone();
    windows.sort_unstable_by_key(|w| w.from);
    for window in windows {
        let (from, to) = (i64::from(window.from), i64::from(window.to));
        match open.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => open.push((from, to)),
        }
    }
    Goal {
        at: stop.at,
        stay: i64::from(stop.stay),
        load: kinds(&stop.load, 0),
        weight: u64::from(stop.weight),
        far: 0.0,
        wide: if open.is_empty() {
            f64::MAX
        } else {
            open.iter().map(|w| (w.1 - w.0) as f64).sum()
        },
        open,
    }
}

fn wagon(car: &Car, kind: usize) -> Wagon {
    Wagon {
        start: car.start,
        end: car.end,
        from: i64::from(car.hours.from),
        to: i64::from(car.hours.to),
        room: kinds(&car.room, u64::MAX),
        stops: car.stops,
        metres: if car.metres == u32::MAX {
            u64::MAX
        } else {
            u64::from(car.metres)
        },
        price: f64::from(car.price),
        per_metre: f64::from(car.per_km) / 1000.0,
        per_second: f64::from(car.per_hour) / 3600.0,
        kind,
    }
}

fn kinds(given: &[u32], other: u64) -> [u64; KINDS] {
    let mut out = [other; KINDS];
    for (place, given) in out.iter_mut().zip(given) {
        *place = u64::from(*given);
    }
    out
}

/// For each stop the others by how far they are, there and back.
fn near(table: &Table, goals: &[Goal], wagon: Option<&Wagon>) -> Vec<Vec<u32>> {
    let far = |a: &Goal, b: &Goal| match (table.get(a.at, b.at), wagon) {
        (Some(leg), Some(wagon)) => {
            // Something for each second too: cars that cost nothing must not make all stops neighbours.
            wagon.cost(leg) + f64::from(leg.seconds) * 1e-9 + f64::from(leg.metres) * 1e-9
        }
        _ => f64::INFINITY,
    };
    goals
        .iter()
        .enumerate()
        .map(|(this, goal)| {
            let mut all: Vec<(f64, u32)> = goals
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != this)
                .map(|(other, to)| (far(goal, to).min(far(to, goal)), other as u32))
                .collect();
            let order = |a: &(f64, u32), b: &(f64, u32)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
            if all.len() > NEAR {
                all.select_nth_unstable_by(NEAR, order);
                all.truncate(NEAR);
            }
            all.sort_unstable_by(order);
            all.into_iter().map(|(_, other)| other).collect()
        })
        .collect()
}

/// Numbers that look random and are the same each time (SplitMix64).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// One of 0 to `end`, without `end`; 0 if `end` is 0.
    fn below(&mut self, end: usize) -> usize {
        ((u128::from(self.next()) * end as u128) >> 64) as usize
    }

    /// How many places are seen until one is not.
    fn blink(&mut self) -> u32 {
        (self.part().max(1e-300).ln() / (1.0 - BLINK).ln()) as u32
    }

    /// Between 0 and 1.
    fn part(&mut self) -> f64 {
        (self.next() >> 11) as f64 / 9_007_199_254_740_992.0
    }
}

/// How many stops are taken out at a time on average, and how many from one tour at most.
const OUT: f64 = 10.0;
const STRING: f64 = 10.0;
/// How often a good place is not seen, so that not always the same plan comes out.
const BLINK: f64 = 0.01;

impl Work<'_> {
    fn run(&mut self, tries: u32) {
        let count = self.goals.len();
        if count == 0 || self.wagons.is_empty() {
            return;
        }
        let tries = if tries == 0 {
            20_000 + 200 * count
        } else {
            tries as usize
        };
        self.put_back();
        self.best = self.now.clone();
        if self.wagons.iter().any(|w| w.price > 0.0) {
            self.fewer(tries / 4);
        }
        self.cheaper(tries);
    }

    /// Tries to do with fewer cars.
    fn fewer(&mut self, tries: usize) {
        let mut left = tries;
        let mut tried = vec![false; self.wagons.len()];
        while left > 0 && self.best.left.is_empty() {
            // The one whose loss would save most and hurt least.
            let used = self.best.trips.iter().enumerate();
            let Some((car, _)) = used
                .filter(|(car, trip)| {
                    !trip.calls.is_empty() && !tried.get(*car).is_some_and(|t| *t)
                })
                .map(|(car, trip)| {
                    let price = self.wagons.get(car).map_or(0.0, |w| w.price);
                    (car, price / (1.0 + trip.calls.len() as f64))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            else {
                break;
            };
            self.now = self.best.clone();
            for (parked, trip) in self.parked.iter_mut().zip(&self.now.trips) {
                *parked = trip.calls.is_empty();
            }
            if let Some(parked) = self.parked.get_mut(car) {
                *parked = true;
            }
            self.empty(car);
            let spent = self.search(left.min(tries / 2 + 1), true);
            left = left.saturating_sub(spent);
            if self.now.left.is_empty() && self.now.cost < self.best.cost {
                self.best = self.now.clone();
            } else if let Some(tried) = tried.get_mut(car) {
                *tried = true;
            }
        }
        self.parked.iter_mut().for_each(|p| *p = false);
        self.now = self.best.clone();
    }

    fn cheaper(&mut self, tries: usize) {
        self.now = self.best.clone();
        self.search(tries, false);
    }

    /// Changes the plan again and again. With `complete` it ends as soon as no stop is left; else the best plan is kept in `best`. Says how many times.
    fn search(&mut self, tries: usize, complete: bool) -> usize {
        let used = self
            .now
            .trips
            .iter()
            .filter(|t| !t.calls.is_empty())
            .count();
        let ways = self.goals.len() + used;
        let prices: f64 = self
            .now
            .trips
            .iter()
            .zip(&self.wagons)
            .filter(|(trip, _)| !trip.calls.is_empty())
            .map(|(_, wagon)| wagon.price)
            .sum();
        // What going from one stop to the next costs, more or less.
        let one = ((self.now.cost - prices) / ways.max(1) as f64).max(1e-9);
        let (hot, cold) = (one * HOT, one * COLD);
        let cooling = (cold / hot).powf(1.0 / tries.max(1) as f64);
        let mut heat = hot;
        // How often a stop was left over: those are hard to place.
        let mut hard = vec![0_u64; self.goals.len()];
        let sum = |left: &[u32], hard: &[u64]| -> u64 {
            left.iter().filter_map(|s| hard.get(*s as usize)).sum()
        };
        let mut before = Undo::default();
        for done in 0..tries {
            if complete && self.now.left.is_empty() {
                return done;
            }
            before.trips.clear();
            before.left.clone_from(&self.now.left);
            (before.missing, before.cost) = (self.now.missing, self.now.cost);
            if self.share.len() > 1 && self.random.below(ANEW) == 0 {
                self.anew(&mut before);
            } else {
                self.take_out(&mut before);
                self.put_back_noting(&mut before);
            }
            let (now, was) = (&self.now, &before);
            let better = now.missing < was.missing
                || (now.missing == was.missing
                    && now.cost < was.cost - heat * self.random.part().max(1e-300).ln())
                || (!was.left.is_empty() && sum(&now.left, &hard) < sum(&was.left, &hard));
            for stop in &now.left {
                if let Some(hard) = hard.get_mut(*stop as usize) {
                    *hard += self.goals.get(*stop as usize).map_or(1, |g| g.weight);
                }
            }
            if !better {
                self.undo(&mut before);
            } else if !complete
                && (self.now.missing, self.now.cost) != (self.best.missing, self.best.cost)
                && (self.now.missing < self.best.missing
                    || (self.now.missing == self.best.missing
                        && self.now.cost < self.best.cost - 1e-9))
            {
                self.best.clone_from(&self.now);
            }
            heat *= cooling;
        }
        tries
    }
}

/// How hot it is at the beginning and in the end, against the cost of one way.
const HOT: f64 = 5.0;
const COLD: f64 = 0.05;

/// If cars differ: one of how many times whole tours are made anew.
const ANEW: usize = 10;

/// How things were.
#[derive(Default)]
struct Undo {
    trips: Vec<(usize, Trip)>,
    left: Vec<u32>,
    missing: u64,
    cost: f64,
}

/// Where an end is that does not matter.
const NOWHERE: usize = usize::MAX;

const HERE: Leg = Leg {
    metres: 0,
    seconds: 0,
};

impl Work<'_> {
    fn goal(&self, stop: u32) -> Option<&Goal> {
        self.goals.get(stop as usize)
    }

    /// Takes some neighbouring stops out of their tours.
    fn take_out(&mut self, before: &mut Undo) {
        let used = self
            .now
            .trips
            .iter()
            .filter(|t| !t.calls.is_empty())
            .count();
        let served = self.goals.len() - self.now.left.len();
        if used == 0 || served == 0 {
            return;
        }
        let longest = STRING.min(served as f64 / used as f64);
        let most = (4.0 * OUT / (1.0 + longest) - 1.0).max(1.0);
        let strings = (1.0 + self.random.part() * most) as usize;
        let seed = self.random.below(self.goals.len());
        let near = self.near.get_mut(seed).map(std::mem::take);
        let near = near.unwrap_or_default();
        let mut done = 0;
        for stop in std::iter::once(seed as u32).chain(near.iter().copied()) {
            if done == strings {
                break;
            }
            let car = self.now.who.get(stop as usize).copied().unwrap_or(NOBODY);
            if car == NOBODY || before.trips.iter().any(|(c, _)| *c == car as usize) {
                continue;
            }
            self.cut(car as usize, stop, longest, before);
            done += 1;
        }
        if let Some(place) = self.near.get_mut(seed) {
            *place = near;
        }
    }

    /// Makes some neighbouring tours anew, with cars that seem cheaper than they are, each kind by another part of its price. If cars differ it needs this to come from two small ones to a large one, or to another kind: taking out some stops at a time, each step on the way would cost more.
    fn anew(&mut self, before: &mut Undo) {
        let seed = self.random.below(self.goals.len());
        let most = 1 + self.random.below(3);
        let mut cars: Vec<usize> = Vec::with_capacity(most);
        let near = self.near.get(seed).map_or(&[][..], Vec::as_slice);
        for stop in std::iter::once(seed as u32).chain(near.iter().copied()) {
            let car = self.now.who.get(stop as usize).copied().unwrap_or(NOBODY);
            if car != NOBODY && !cars.contains(&(car as usize)) {
                cars.push(car as usize);
            }
            if cars.len() == most {
                break;
            }
        }
        for car in cars {
            if let Some(trip) = self.now.trips.get(car) {
                before.trips.push((car, trip.clone()));
            }
            self.empty(car);
        }
        for share in &mut self.share {
            *share = self.random.part();
        }
        self.put_back_noting(before);
        self.share.iter_mut().for_each(|s| *s = 1.0);
    }

    /// Takes a row of stops with `stop` among them out of a tour, sometimes with a piece in the middle left in.
    fn cut(&mut self, car: usize, stop: u32, longest: f64, before: &mut Undo) {
        let Some(trip) = self.now.trips.get_mut(car) else {
            return;
        };
        before.trips.push((car, trip.clone()));
        let all = trip.calls.len();
        let place = trip.calls.iter().position(|c| c.stop == stop).unwrap_or(0);
        let most = longest.min(all as f64);
        let long = ((1.0 + self.random.part() * most) as usize).clamp(1, all);
        // What is left in.
        let mut kept = 0;
        if long > 1 && self.random.next().is_multiple_of(2) {
            kept = 1;
            while long + kept < all && self.random.part() > 0.01 {
                kept += 1;
            }
            kept = kept.min(all - long);
        }
        let whole = long + kept;
        let first = (place + 1).saturating_sub(whole);
        let last = place.min(all - whole);
        let from = first + self.random.below(last - first + 1);
        let hole = from + self.random.below(long + 1);
        let mut at = 0;
        let (who, left) = (&mut self.now.who, &mut self.now.left);
        trip.calls.retain(|call| {
            let out = (from..from + whole).contains(&at) && !(hole..hole + kept).contains(&at);
            at += 1;
            if out {
                left.push(call.stop);
                if let Some(who) = who.get_mut(call.stop as usize) {
                    *who = NOBODY;
                }
            }
            !out
        });
        // Without what was between them, two stops may have no way from one to the other, or a longer one.
        if !self.refresh(car) {
            self.empty(car);
        }
    }

    /// Takes all stops out of a tour.
    fn empty(&mut self, car: usize) {
        if let Some(trip) = self.now.trips.get_mut(car) {
            for call in trip.calls.drain(..) {
                if let Some(who) = self.now.who.get_mut(call.stop as usize) {
                    *who = NOBODY;
                }
                self.now.left.push(call.stop);
            }
        }
        self.refresh(car);
        self.add_up();
    }

    fn put_back(&mut self) {
        self.put_back_noting(&mut Undo::default());
    }

    /// Puts all stops that are left where they cost least, one after the other; writes down how tours were before.
    fn put_back_noting(&mut self, before: &mut Undo) {
        let mut left = std::mem::take(&mut self.now.left);
        self.sort(&mut left);
        left.retain(|stop| {
            let Some(spot) = self.spot(*stop) else {
                return true;
            };
            if let Some(trip) = self.now.trips.get_mut(spot.car) {
                if !before.trips.iter().any(|(c, _)| *c == spot.car) {
                    before.trips.push((spot.car, trip.clone()));
                }
                // The rest of it is computed below.
                let call = Call {
                    stop: *stop,
                    at: self.goals.get(*stop as usize).map_or(0, |g| g.at),
                    leg: HERE,
                    free: 0,
                    latest: 0,
                };
                trip.calls.insert(spot.place.min(trip.calls.len()), call);
            }
            if let Some(who) = self.now.who.get_mut(*stop as usize) {
                *who = spot.car as u32;
            }
            self.refresh(spot.car);
            false
        });
        self.now.left = left;
        self.add_up();
    }

    /// Brings stops in an order in which to put them back: the hard ones first, by one of several measures.
    fn sort(&mut self, left: &mut [u32]) {
        // First of all in any order: it decides between equals.
        for last in (1..left.len()).rev() {
            left.swap(last, self.random.below(last + 1));
        }
        let measures = if self.timed { 17 } else { 11 };
        let measure = self.random.below(measures);
        let goals = &self.goals;
        let by = |key: &dyn Fn(&Goal) -> f64, left: &mut [u32]| {
            left.sort_by(|a, b| {
                let key = |s: &u32| goals.get(*s as usize).map_or(0.0, key);
                key(a).total_cmp(&key(b))
            });
        };
        match measure {
            0..=3 => {}
            4..=7 => by(&|g| -(g.load.iter().map(|l| *l as f64).sum::<f64>()), left),
            8..=9 => by(&|g| -g.far, left),
            10 => by(&|g| g.far, left),
            11..=12 => by(&|g| g.wide, left),
            13..=14 => by(&|g| g.open.first().map_or(0.0, |w| w.0 as f64), left),
            _ => by(&|g| -g.open.last().map_or(f64::MAX, |w| w.1 as f64), left),
        }
        if self.weighed && self.random.next().is_multiple_of(2) {
            by(&|g| -(g.weight as f64), left);
        }
    }

    /// Where a stop costs least.
    fn spot(&mut self, stop: u32) -> Option<Spot> {
        let mut best: Option<Spot> = None;
        let mut seen = std::mem::take(&mut self.seen);
        seen.iter_mut().for_each(|s| *s = false);
        for car in 0..self.wagons.len() {
            let empty = self.now.trips.get(car).is_none_or(|t| t.calls.is_empty());
            if self.parked.get(car).is_some_and(|p| *p) || !self.may(stop as usize, car) {
                continue;
            }
            if empty {
                // One of several cars that are all alike is enough.
                let kind = self.wagons.get(car).and_then(|w| seen.get_mut(w.kind));
                if kind.is_none_or(|seen| std::mem::replace(seen, true)) {
                    continue;
                }
            }
            self.spot_on(stop, car, &mut best);
        }
        self.seen = seen;
        best
    }

    fn spot_on(&mut self, stop: u32, car: usize, best: &mut Option<Spot>) {
        let (Some(goal), Some(wagon), Some(trip)) = (
            self.goals.get(stop as usize),
            self.wagons.get(car),
            self.now.trips.get(car),
        ) else {
            return;
        };
        let full = |((has, more), room): ((&u64, &u64), &u64)| has + more > *room;
        if trip.calls.len() >= wagon.stops
            || trip.load.iter().zip(&goal.load).zip(&wagon.room).any(full)
        {
            return;
        }
        let empty = trip.calls.is_empty();
        let price = if empty {
            wagon.price * self.share.get(wagon.kind).copied().unwrap_or(1.0)
        } else {
            0.0
        };
        let closing = goal.open.last().map_or(i64::MAX, |w| w.1);
        let onward = self.table.row(goal.at);
        let hither = self.back.row(goal.at);
        let (mut from, mut free) = (wagon.start.unwrap_or(NOWHERE), wagon.from);
        let last = Call {
            stop: NOBODY,
            at: wagon.end.unwrap_or(NOWHERE),
            leg: trip.home,
            free: 0,
            latest: wagon.to,
        };
        for (place, next) in trip.calls.iter().chain(std::iter::once(&last)).enumerate() {
            // From here on it is always too late.
            if free > closing {
                return;
            }
            let there = if from == NOWHERE {
                Some(HERE)
            } else {
                hither.get(from).copied().filter(Leg::is_there)
            };
            let on = if next.at == NOWHERE {
                Some(HERE)
            } else {
                onward.get(next.at).copied().filter(Leg::is_there)
            };
            if self.unseen == 0 {
                self.unseen = self.random.blink();
            } else if let (Some(there), Some(on)) = (there, on) {
                self.unseen -= 1;
                let was = if empty { HERE } else { next.leg };
                let cost = price + wagon.cost(there) + wagon.cost(on) - wagon.cost(was);
                if best.is_none_or(|b| cost < b.cost)
                    && let Some(begin) = goal.first(free + i64::from(there.seconds))
                    && begin + goal.stay + i64::from(on.seconds) <= next.latest
                    && trip.metres + u64::from(there.metres) + u64::from(on.metres)
                        <= wagon.metres.saturating_add(u64::from(was.metres))
                {
                    *best = Some(Spot { car, place, cost });
                }
            }
            (from, free) = (next.at, next.free);
        }
    }

    /// Computes everything about a tour again. Says whether it can be done.
    fn refresh(&mut self, car: usize) -> bool {
        let (Some(trip), Some(wagon)) = (self.now.trips.get_mut(car), self.wagons.get(car)) else {
            return false;
        };
        let goals = &self.goals;
        trip.home = HERE;
        trip.load = [0; KINDS];
        trip.metres = 0;
        trip.cost = 0.0;
        if trip.calls.is_empty() {
            return true;
        }
        let mut works = true;
        let (mut from, mut time) = (wagon.start, wagon.from);
        let (mut metres, mut cost) = (0, wagon.price);
        let mut add = |leg: Leg| {
            metres += u64::from(leg.metres);
            cost += wagon.cost(leg);
        };
        for call in &mut trip.calls {
            let Some(goal) = goals.get(call.stop as usize) else {
                continue;
            };
            let leg = way(self.table, from, Some(goal.at));
            works &= leg.is_some();
            let leg = leg.unwrap_or(HERE);
            add(leg);
            time += i64::from(leg.seconds);
            let begin = goal.first(time);
            works &= begin.is_some();
            time = begin.unwrap_or(time);
            time += goal.stay;
            (call.leg, call.free) = (leg, time);
            from = Some(goal.at);
            for (sum, load) in trip.load.iter_mut().zip(&goal.load) {
                *sum += load;
            }
        }
        let home = way(self.table, from, wagon.end);
        works &= home.is_some();
        let home = home.unwrap_or(HERE);
        add(home);
        trip.home = home;
        (trip.metres, trip.cost) = (metres, cost);
        latest(goals, trip, wagon.to);
        works && time + i64::from(home.seconds) <= wagon.to && metres <= wagon.metres
    }

    /// Adds up what the plan costs and misses.
    fn add_up(&mut self) {
        let now = &mut self.now;
        now.cost = now.trips.iter().map(|t| t.cost).sum();
        let weight = |s: &u32| self.goals.get(*s as usize).map_or(0, |g| g.weight);
        now.missing = now.left.iter().map(weight).sum();
    }

    fn undo(&mut self, before: &mut Undo) {
        let now = &mut self.now;
        for (car, was) in before.trips.drain(..) {
            for call in &was.calls {
                if let Some(who) = now.who.get_mut(call.stop as usize) {
                    *who = car as u32;
                }
            }
            if let Some(trip) = now.trips.get_mut(car) {
                *trip = was;
            }
        }
        for stop in &before.left {
            if let Some(who) = now.who.get_mut(*stop as usize) {
                *who = NOBODY;
            }
        }
        now.left.clone_from(&before.left);
        (now.missing, now.cost) = (before.missing, before.cost);
    }

    /// The best plan, as it is told to others.
    fn plan(&self) -> Plan {
        let mut left: Vec<Left> = self
            .best
            .left
            .iter()
            .map(|stop| Left {
                stop: *stop as usize,
                why: (0..self.wagons.len())
                    .map(|car| self.alone(*stop, car))
                    .max()
                    .unwrap_or(Unserved::Cars),
            })
            .collect();
        left.sort_unstable_by_key(|l| l.stop);
        let used = self.best.trips.iter().zip(&self.wagons).enumerate();
        let tours: Vec<Tour> = used
            .filter(|(_, (trip, _))| !trip.calls.is_empty())
            .map(|(car, (trip, wagon))| self.tour(car, trip, wagon))
            .collect();
        Plan {
            tours,
            left,
            cost: self.best.cost,
        }
    }

    fn tour(&self, car: usize, trip: &Trip, wagon: &Wagon) -> Tour {
        let home = trip.home;
        let free = trip.calls.last().map_or(wagon.from, |c| c.free);
        let done = free + i64::from(home.seconds);
        // Everything as late as it can be with this end; from there on again as early as it can be.
        let mut late = trip.clone();
        latest(&self.goals, &mut late, done);
        let first = late.calls.first();
        let leave = first.map_or(wagon.from, |c| c.latest - i64::from(c.leg.seconds));
        let clock = |time: i64| u32::try_from(time).unwrap_or(u32::MAX);
        let (mut from, mut time) = (wagon.start, leave);
        let mut seconds = u64::from(home.seconds);
        let mut visits = Vec::with_capacity(trip.calls.len());
        for Call { stop, .. } in &trip.calls {
            let Some(goal) = self.goal(*stop) else {
                continue;
            };
            let leg = way(self.table, from, Some(goal.at)).unwrap_or(HERE);
            seconds += u64::from(leg.seconds);
            let arrive = time + i64::from(leg.seconds);
            let begin = goal.first(arrive).unwrap_or(arrive);
            time = begin + goal.stay;
            visits.push(Visit {
                stop: *stop as usize,
                arrive: clock(arrive),
                begin: clock(begin),
                leave: clock(time),
            });
            from = Some(goal.at);
        }
        Tour {
            car,
            leave: clock(leave),
            visits,
            done: clock(time + i64::from(home.seconds)),
            metres: trip.metres,
            seconds: u32::try_from(seconds).unwrap_or(u32::MAX),
        }
    }

    /// What is in the way if a car goes only to this stop.
    fn alone(&self, stop: u32, car: usize) -> Unserved {
        let (Some(goal), Some(wagon)) = (self.goal(stop), self.wagons.get(car)) else {
            return Unserved::Cars;
        };
        if !self.may(stop as usize, car) {
            return Unserved::Cars;
        }
        let (Some(there), Some(home)) = (
            way(self.table, wagon.start, Some(goal.at)),
            way(self.table, Some(goal.at), wagon.end),
        ) else {
            return Unserved::NoWay;
        };
        if wagon.stops == 0 || goal.load.iter().zip(&wagon.room).any(|(l, r)| l > r) {
            return Unserved::Room;
        }
        if u64::from(there.metres) + u64::from(home.metres) > wagon.metres {
            return Unserved::TooFar;
        }
        let begin = goal.first(wagon.from + i64::from(there.seconds));
        match begin {
            Some(begin) if begin + goal.stay + i64::from(home.seconds) <= wagon.to => {
                Unserved::Busy
            }
            _ => Unserved::TooLate,
        }
    }
}

/// The way between two places; nothing if one of them does not matter.
fn way(table: &Table, from: Option<usize>, to: Option<usize>) -> Option<Leg> {
    match (from, to) {
        (Some(from), Some(to)) => table.get(from, to),
        _ => Some(HERE),
    }
}

/// Computes when work must begin at each stop at the latest, so that all is done at `done`.
fn latest(goals: &[Goal], trip: &mut Trip, done: i64) {
    let mut time = done - i64::from(trip.home.seconds);
    for call in trip.calls.iter_mut().rev() {
        if let Some(goal) = goals.get(call.stop as usize) {
            time -= goal.stay;
            time = goal.last(time).unwrap_or(time);
            call.latest = time;
            time -= i64::from(call.leg.seconds);
        }
    }
}
