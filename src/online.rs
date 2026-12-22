//! What is asked of a provider, and what it says.

use http::{Request, Response};
use jiff::Timestamp;

use crate::error::Error;
use crate::point::Point;
use crate::table::{Leg, Table};

/// Somebody who knows the map: Amap, Google, or your own servers.
///
/// For each matter there are two functions: one makes the request, or some of them, the other says what the answer means. All positions, in both directions, are those of GPS (WGS 84), whatever the provider counts in.
pub trait Provider {
    /// What it is called: `amap`, `google`, `osm`.
    fn name(&self) -> &'static str;

    /// Asks where an address is.
    fn locate(&self, ask: &Address) -> Result<Request<Vec<u8>>, Error>;

    /// Where it is: the best first. Look at [`Place::fit`] before you send somebody there. None is an address the provider does not find.
    fn located(&self, ask: &Address, answer: &Response<Vec<u8>>) -> Answer<Vec<Place>>;

    /// Asks which address is at a point.
    fn describe(&self, point: Point, language: &str) -> Result<Request<Vec<u8>>, Error>;

    /// The address nearest to the point; `None` where there is none, as at sea.
    fn described(&self, point: Point, answer: &Response<Vec<u8>>) -> Answer<Option<Place>>;

    /// Asks for places by name or kind, near a point if you like.
    fn search(&self, ask: &Search) -> Result<Request<Vec<u8>>, Error>;

    /// The places found: the nearest first if you gave a point, else as the provider has them.
    fn searched(&self, ask: &Search, answer: &Response<Vec<u8>>) -> Answer<Page>;

    /// Asks what somebody may mean who is still typing.
    fn suggest(&self, ask: &Typed) -> Result<Request<Vec<u8>>, Error>;

    /// What they may mean.
    fn suggested(&self, ask: &Typed, answer: &Response<Vec<u8>>) -> Answer<Vec<Hint>>;

    /// Asks for one place by its number, [`Place::id`] or [`Hint::id`]. `session` is that of the typing which led to it, or empty.
    fn look(&self, id: &str, language: &str, session: &str) -> Result<Request<Vec<u8>>, Error>;

    /// The place. `Refused(Why::NotFound, _)` if there is none with this number any more.
    fn looked(&self, answer: &Response<Vec<u8>>) -> Answer<Place>;

    /// Asks for a way along the roads. There may be several requests: send all, and give the answers in the same order.
    fn route(&self, ask: &Way) -> Result<Vec<Request<Vec<u8>>>, Error>;

    /// The ways found, the best first; none if there is no way.
    fn routed(&self, ask: &Way, answers: &[Response<Vec<u8>>]) -> Answer<Vec<Route>>;

    /// Asks how far it is and how long it takes between many points. There may be several requests: send all, and give the answers in the same order.
    fn table(&self, ask: &Pairs) -> Result<Vec<Request<Vec<u8>>>, Error>;

    /// All that in one table: a row for each point of `from`, a column for each of `to`.
    fn tabled(&self, ask: &Pairs, answers: &[Response<Vec<u8>>]) -> Answer<Table>;
}

/// An address somebody wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Address {
    /// All of it in one line, as it is written on a letter of that country.
    pub text: String,
    /// The country it is in, two capital letters: what is found elsewhere is left out. Empty if you do not know.
    pub country: String,
    /// Amap only: the city, by its name or number (`110000`).
    pub city: String,
    /// In which language to answer, such as `en` or `zh-CN`; empty is that of the provider.
    pub language: String,
}

/// What to search for: `text`, `kinds`, or both.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search {
    /// A name or some words.
    pub text: String,
    /// Kinds of places in the words of the provider: `restaurant` for Google, `050000` for Amap. Google takes one if there is a text.
    pub kinds: Vec<String>,
    /// Around which point.
    pub near: Option<Point>,
    /// No farther from it than so many metres: 1 to 50,000. Only with `near`.
    pub within: u32,
    /// In which country, two capital letters; empty is everywhere.
    pub country: String,
    /// Amap only: in which city, by its name or number.
    pub city: String,
    /// In which language to answer.
    pub language: String,
    /// Which page: empty for the first, then [`Page::next`].
    pub page: String,
    /// Whether you want telephone numbers: Google takes more money then.
    pub phone: bool,
}

/// What somebody has typed so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typed {
    /// The letters.
    pub text: String,
    /// Where they probably are: what is near comes first.
    pub near: Option<Point>,
    /// In which country, two capital letters; empty is everywhere.
    pub country: String,
    /// Amap only: in which city, by its number.
    pub city: String,
    /// In which language to answer.
    pub language: String,
    /// Google only: the same up to 36 letters and digits from the first letter typed to [`Provider::look`], new for the next time. It makes that cost as much as one question.
    pub session: String,
}

/// Something they may mean.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hint {
    /// Its number, for [`Provider::look`]; may be empty.
    pub id: String,
    /// What to show.
    pub name: String,
    /// What to show below it: where that is.
    pub note: String,
    /// Where it is, if the provider says so already.
    pub point: Option<Point>,
}

/// Some of the places found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// The places. Those for which the provider gives no position are left out.
    pub places: Vec<Place>,
    /// Where the next ones are, for [`Search::page`]; empty if there are no more.
    pub next: String,
}

/// A place or an address.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    /// The number the provider knows it by; may be empty.
    pub id: String,
    /// Its name, if it has one.
    pub name: String,
    /// The whole address in one line, as the provider writes it.
    pub address: String,
    /// The same in parts.
    pub parts: Parts,
    /// Where it is.
    pub point: Point,
    /// How exactly that is known.
    pub fit: Fit,
    /// What it is, in the words of the provider.
    pub kind: String,
    /// Its telephone number, if you asked for it.
    pub phone: String,
    /// Whether it has closed. Google only.
    pub closed: Closed,
    /// Where one drives in, if the provider knows it.
    pub entrance: Option<Point>,
    /// How far it is from the point you asked about, in metres.
    pub metres: Option<f64>,
}

/// An address in parts; those the provider does not say are empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// The country by its name.
    pub country: String,
    /// The country, two capital letters.
    pub country_code: String,
    /// State, province or region.
    pub state: String,
    /// Town or village.
    pub city: String,
    /// A part of the town.
    pub district: String,
    /// A part of that.
    pub quarter: String,
    /// The street.
    pub street: String,
    /// The number in the street.
    pub number: String,
    /// The postcode.
    pub postcode: String,
    /// Amap only: the number of the district, six digits (`adcode`).
    pub area: String,
}

/// Whether a place has closed: not its opening hours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Closed {
    /// No, or the provider does not say.
    #[default]
    No,
    /// For now, such as for building work.
    ForNow,
    /// For good.
    ForGood,
}

/// What a position stands for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fit {
    /// This very house or place.
    House,
    /// The house was reckoned from others in the street: some houses off at most.
    Between,
    /// Only the street: somewhere along it.
    Street,
    /// Only the middle of a town, a district, a village, a postcode.
    Area,
    /// The provider does not say.
    #[default]
    Unsaid,
}

/// How to go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum By {
    /// By car.
    #[default]
    Drive,
    /// By motor scooter or electric bicycle.
    Scooter,
    /// By bicycle.
    Cycle,
    /// On foot.
    Walk,
}

/// What to keep away from, if there is another way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Avoid {
    /// Roads that cost money.
    pub tolls: bool,
    /// Motorways.
    pub motorways: bool,
    /// Ferries.
    pub ferries: bool,
}

/// When to go: how much traffic there is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Leave {
    /// No matter: what the provider takes without being asked for more. Amap always takes the traffic of the moment, Google and OSRM none.
    #[default]
    Any,
    /// Now, with the traffic there is. Google takes more money for it.
    Now,
    /// At a time to come. Google only.
    At(Timestamp),
}

/// A way to be found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    /// Where it leads along, in this order, with the start and the end: 2 to 500.
    pub stops: Vec<Point>,
    /// How to go.
    pub by: By,
    /// What to keep away from.
    pub avoid: Avoid,
    /// When to go.
    pub leave: Leave,
    /// Whether you want all points of it, to draw it.
    pub path: bool,
    /// Whether you want to know what the roads cost: Google takes more money for it.
    pub toll: bool,
    /// Whether you want other ways, too. Only for two stops.
    pub others: bool,
}

/// A way found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    /// How long it is.
    pub metres: u32,
    /// How long it takes, without the time at the stops.
    pub seconds: u32,
    /// The same from each stop to the next.
    pub legs: Vec<Leg>,
    /// All points of it, if you asked for them.
    pub path: Vec<Point>,
    /// What its roads cost.
    pub toll: Toll,
}

/// What the roads cost.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Toll {
    /// Not said, or not asked for.
    #[default]
    Unsaid,
    /// Nothing.
    Free,
    /// So much, for a common car: one sum for each currency. Without any it costs something, but the provider does not know how much.
    Costs(Vec<Money>),
}

/// An amount of money.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Money {
    /// In the smallest unit of the currency: 607 are 6.07 EUR.
    pub amount: i64,
    /// Which one: three capital letters.
    pub currency: String,
}

/// From where to where, each to each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pairs {
    /// The rows of the table.
    pub from: Vec<Point>,
    /// The columns of the table; empty is the same as `from`.
    pub to: Vec<Point>,
    /// How to go.
    pub by: By,
    /// What to keep away from.
    pub avoid: Avoid,
    /// When to go.
    pub leave: Leave,
}

impl Pairs {
    /// Where the columns lead.
    pub(crate) fn columns(&self) -> &[Point] {
        if self.to.is_empty() {
            &self.from
        } else {
            &self.to
        }
    }
}

/// What the provider says to a request.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use = "it may have been refused"]
pub enum Answer<T> {
    /// This is it.
    Done(T),
    /// It does not say, and will not if you ask the same again.
    Refused(Why, Said),
    /// It did not say this time: too much to do, too many questions at once, something broken on the way. Ask again a little later.
    Unknown(Said),
}

impl<T> Answer<T> {
    /// The same with something else in it.
    pub fn map<U>(self, change: impl FnOnce(T) -> U) -> Answer<U> {
        self.and_then(|value| Answer::Done(change(value)))
    }

    pub(crate) fn and_then<U>(self, next: impl FnOnce(T) -> Answer<U>) -> Answer<U> {
        match self {
            Self::Done(value) => next(value),
            Self::Refused(why, said) => Answer::Refused(why, said),
            Self::Unknown(said) => Answer::Unknown(said),
        }
    }
}

/// Why a provider refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Why {
    /// There is no such place.
    NotFound,
    /// The provider has no map of where that is, or not for you.
    Elsewhere,
    /// Nothing is left of what you may ask in a day, or of what you paid.
    Limit,
    /// The key or its rights: nothing will work until somebody has put it right.
    Rights,
    /// It does not understand the question.
    Invalid,
    /// Something else: see [`Said`].
    Other,
}

impl Why {
    /// What it is called: never changes once published.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::Elsewhere => "elsewhere",
            Self::Limit => "limit",
            Self::Rights => "rights",
            Self::Invalid => "invalid",
            Self::Other => "other",
        }
    }
}

/// What the provider said in its own words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// Its code; `damaged` and `too_large` are ours, for an answer nobody can read.
    pub code: String,
    /// Its text: for those who look after the system, not for customers.
    pub text: String,
}
