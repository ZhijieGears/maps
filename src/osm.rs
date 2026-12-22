//! Your own servers with the data of OpenStreetMap: Nominatim for addresses, OSRM for ways.

use http::{Method, Request, Response, StatusCode};
use serde_json::Value;

use crate::error::Error;
use crate::online::{
    Address, Answer, Avoid, By, Fit, Hint, Leave, Page, Pairs, Parts, Place, Provider, Route, Said,
    Search, Typed, Way, Why,
};
use crate::point::{Area, Point};
use crate::polyline::from_polyline;
use crate::table::{Leg, Table};
use crate::wire::{
    AGENT, all, along, around, country, degree, each, find, form, joined, json, lacking, leg, list,
    number, pairs, request, sort, text, token, unclear, way, within_country, words,
};

/// How many points one request to OSRM has: what it allows if nobody has set it otherwise.
const POINTS: usize = 100;
/// How many places are asked for at once: the most Nominatim gives.
const PLACES: usize = 40;
/// How long the list of places already seen may be: servers refuse addresses over 8 KB.
const SEEN: usize = 6000;

/// Where your servers are. What you do not have stays empty: asking for it is `NotOffered`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OsmServers {
    /// Nominatim, such as `http://nominatim.internal:8080`.
    pub nominatim: String,
    /// OSRM with the data for cars.
    pub drive: String,
    /// OSRM with the data for motor scooters.
    pub scooter: String,
    /// OSRM with the data for bicycles.
    pub cycle: String,
    /// OSRM with the data for those who walk.
    pub walk: String,
    /// How many metres a point may be from the nearest road: farther ones have no way. OSRM itself goes to the nearest road however far it is, even from the middle of the sea. 0 is its own way.
    pub reach: u32,
    /// What your program is called, for the header `user-agent`; empty is `maps/0.1.0`.
    pub agent: String,
}

/// Your own servers with the data of OpenStreetMap.
#[derive(Clone, Debug)]
pub struct Osm(OsmServers);

impl Osm {
    /// With the addresses of your servers.
    pub fn new(servers: &OsmServers) -> Result<Self, Error> {
        let mut servers = servers.clone();
        for (address, name) in [
            (&mut servers.nominatim, "nominatim"),
            (&mut servers.drive, "drive"),
            (&mut servers.scooter, "scooter"),
            (&mut servers.cycle, "cycle"),
            (&mut servers.walk, "walk"),
        ] {
            let host = address
                .strip_prefix("https://")
                .or_else(|| address.strip_prefix("http://"))
                .unwrap_or("");
            let fine = |b: u8| b.is_ascii_graphic() && !matches!(b, b'?' | b'#' | b'@' | b'"');
            if !address.is_empty() && (host.is_empty() || !host.bytes().all(fine)) {
                return Err(Error::BadKey(name));
            }
            address.truncate(address.trim_end_matches('/').len());
        }
        if servers.agent.is_empty() {
            AGENT.clone_into(&mut servers.agent);
        }
        if servers.agent.len() > 200 || !servers.agent.bytes().all(|b| (32..127).contains(&b)) {
            return Err(Error::BadKey("agent"));
        }
        Ok(Self(servers))
    }

    fn get(
        &self,
        server: &str,
        path: &str,
        fields: Vec<(&str, String)>,
    ) -> Result<Request<Vec<u8>>, Error> {
        let fields: Vec<_> = fields.into_iter().filter(|(_, v)| !v.is_empty()).collect();
        let address = format!("{server}{path}?{}", form(&fields));
        let headers = [("user-agent", self.0.agent.as_str())];
        request(Method::GET, &address, &headers, Vec::new())
    }

    fn nominatim(
        &self,
        path: &str,
        mut fields: Vec<(&str, String)>,
        language: &str,
    ) -> Result<Request<Vec<u8>>, Error> {
        if self.0.nominatim.is_empty() {
            return Err(Error::NotOffered("nominatim"));
        }
        token(language, 20, "language")?;
        fields.push(("format", "jsonv2".to_owned()));
        fields.push(("addressdetails", "1".to_owned()));
        fields.push(("accept-language", language.to_owned()));
        self.get(&self.0.nominatim, path, fields)
    }

    fn osrm(
        &self,
        by: By,
        leave: Leave,
        service: &str,
        points: &[Point],
        fields: Vec<(&str, String)>,
    ) -> Result<Request<Vec<u8>>, Error> {
        if leave != Leave::Any {
            return Err(Error::NotOffered("leave"));
        }
        let (server, profile) = match by {
            By::Drive => (&self.0.drive, "driving"),
            By::Scooter => (&self.0.scooter, "driving"),
            By::Cycle => (&self.0.cycle, "cycling"),
            By::Walk => (&self.0.walk, "walking"),
        };
        if server.is_empty() {
            return Err(Error::NotOffered("by"));
        }
        let points: Vec<String> = points
            .iter()
            .map(|p| format!("{},{}", degree(p.lon), degree(p.lat)))
            .collect();
        self.get(
            server,
            &format!("/{service}/v1/{profile}/{}", points.join(";")),
            fields,
        )
    }

    /// Whether a point was moved farther to a road than you allow.
    fn is_off(&self, waypoint: Option<&Value>) -> bool {
        let far = waypoint.and_then(|w| number(w, "distance")).unwrap_or(0.0);
        self.0.reach > 0 && far > f64::from(self.0.reach)
    }
}

impl Provider for Osm {
    fn name(&self) -> &'static str {
        "osm"
    }

    fn locate(&self, ask: &Address) -> Result<Request<Vec<u8>>, Error> {
        words(&ask.text, 1000, "text")?;
        no_city(&ask.city)?;
        country(&ask.country)?;
        let fields = vec![
            ("q", ask.text.clone()),
            ("countrycodes", ask.country.to_ascii_lowercase()),
            ("limit", "10".to_owned()),
        ];
        self.nominatim("/search", fields, &ask.language)
    }

    fn located(&self, ask: &Address, answer: &Response<Vec<u8>>) -> Answer<Vec<Place>> {
        open(answer)
            .and_then(|value| places(&value))
            .map(|mut places| {
                within_country(&mut places, &ask.country);
                places
            })
    }

    fn describe(&self, point: Point, language: &str) -> Result<Request<Vec<u8>>, Error> {
        if !point.is_real() {
            return Err(Error::BadField("point"));
        }
        let fields = vec![
            ("lat", degree(point.lat)),
            ("lon", degree(point.lon)),
            // An address, not the parking lot or the bench that lies nearer.
            ("layer", "address".to_owned()),
        ];
        self.nominatim("/reverse", fields, language)
    }

    fn described(&self, asked: Point, answer: &Response<Vec<u8>>) -> Answer<Option<Place>> {
        open(answer).and_then(|value| {
            // "Unable to geocode": there is nothing.
            if find(&value, "error").is_some_and(Value::is_string) {
                return Answer::Done(None);
            }
            match place(&value) {
                Some(mut place) => {
                    place.metres = Some(asked.metres_to(place.point));
                    Answer::Done(Some(place))
                }
                None => lacking("lat"),
            }
        })
    }

    fn search(&self, ask: &Search) -> Result<Request<Vec<u8>>, Error> {
        words(&ask.text, 1000, "text")?;
        no_city(&ask.city)?;
        country(&ask.country)?;
        if !ask.kinds.is_empty() {
            return Err(Error::NotOffered("kinds"));
        }
        let known = |b: u8| b.is_ascii_digit() || b == b',';
        if ask.page.len() > SEEN || !ask.page.bytes().all(known) {
            return Err(Error::BadField("page"));
        }
        let mut fields = vec![
            ("q", ask.text.clone()),
            ("countrycodes", ask.country.to_ascii_lowercase()),
            ("limit", PLACES.to_string()),
            ("exclude_place_ids", ask.page.clone()),
        ];
        if ask.phone {
            fields.push(("extratags", "1".to_owned()));
        }
        if let Some(near) = around(ask.near, ask.within)? {
            let area = Area::around(near, f64::from(ask.within))?;
            // It does not know areas over the 180th degree: those are cut off there.
            let (west, east) = if area.west <= area.east {
                (area.west, area.east)
            } else if near.lon > 0.0 {
                (area.west, 180.0)
            } else {
                (-180.0, area.east)
            };
            let edges = [west, area.south, east, area.north].map(degree);
            fields.push(("viewbox", edges.join(",")));
            fields.push(("bounded", "1".to_owned()));
        }
        self.nominatim("/search", fields, &ask.language)
    }

    fn searched(&self, ask: &Search, answer: &Response<Vec<u8>>) -> Answer<Page> {
        open(answer).and_then(|value| {
            let next = next(&value, &ask.page);
            places(&value).map(|mut places| {
                within_country(&mut places, &ask.country);
                sort(&mut places, ask.near, ask.within);
                Page { places, next }
            })
        })
    }

    fn suggest(&self, _: &Typed) -> Result<Request<Vec<u8>>, Error> {
        Err(Error::NotOffered("suggest"))
    }

    fn suggested(&self, _: &Typed, answer: &Response<Vec<u8>>) -> Answer<Vec<Hint>> {
        unclear(answer, "not_offered")
    }

    fn look(&self, id: &str, language: &str, session: &str) -> Result<Request<Vec<u8>>, Error> {
        token(session, 36, "session")?;
        let number = id.strip_prefix(['N', 'W', 'R']).unwrap_or("");
        if number.is_empty() || number.len() > 19 || !number.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::BadField("id"));
        }
        let fields = vec![("osm_ids", id.to_owned()), ("extratags", "1".to_owned())];
        self.nominatim("/lookup", fields, language)
    }

    fn looked(&self, answer: &Response<Vec<u8>>) -> Answer<Place> {
        let places = open(answer).and_then(|value| places(&value));
        places.and_then(|places| match places.into_iter().next() {
            Some(place) => Answer::Done(place),
            None => Answer::Refused(Why::NotFound, Said::default()),
        })
    }

    fn route(&self, ask: &Way) -> Result<Vec<Request<Vec<u8>>>, Error> {
        way(ask)?;
        parts(&ask.stops)
            .map(|stops| {
                let overview = if ask.path { "simplified" } else { "false" };
                let fields = vec![
                    ("overview", overview.to_owned()),
                    (
                        "alternatives",
                        if ask.others { "true" } else { "false" }.to_owned(),
                    ),
                    ("exclude", exclude(ask.avoid)),
                    // It may turn round at a stop, as it does for a table.
                    ("continue_straight", "false".to_owned()),
                ];
                self.osrm(ask.by, ask.leave, "route", stops, fields)
            })
            .collect()
    }

    fn routed(&self, ask: &Way, answers: &[Response<Vec<u8>>]) -> Answer<Vec<Route>> {
        let parts: Vec<&[Point]> = parts(&ask.stops).collect();
        each(answers, parts.len(), |at, answer| {
            let legs = parts.get(at).map_or(0, |p| p.len().saturating_sub(1));
            let value = match open(answer) {
                Answer::Refused(_, said) if is_no_way(&said) => return Answer::Done(Vec::new()),
                value => value,
            };
            value.and_then(|value| {
                // Even if there is no way it says so.
                if list(&value, "routes").is_empty() {
                    return lacking("routes");
                }
                if list(&value, "waypoints")
                    .iter()
                    .any(|w| self.is_off(Some(w)))
                {
                    return Answer::Done(Vec::new());
                }
                let routes = list(&value, "routes").iter();
                let routes: Option<Vec<Route>> = routes.map(|r| route(r, ask, legs)).collect();
                routes.map_or_else(|| lacking("routes"), Answer::Done)
            })
        })
        .map(joined)
    }

    fn table(&self, ask: &Pairs) -> Result<Vec<Request<Vec<u8>>>, Error> {
        pairs(ask)?;
        squares(ask)
            .iter()
            .map(|square| {
                let mut fields = vec![
                    ("annotations", "duration,distance".to_owned()),
                    ("exclude", exclude(ask.avoid)),
                ];
                // Without them it is each to each.
                if square
                    .from
                    .iter()
                    .map(|(_, p)| p)
                    .ne(square.to.iter().map(|(_, p)| p))
                {
                    fields.push(("sources", numbers(&square.from)));
                    fields.push(("destinations", numbers(&square.to)));
                }
                self.osrm(ask.by, ask.leave, "table", &square.points, fields)
            })
            .collect()
    }

    fn tabled(&self, ask: &Pairs, answers: &[Response<Vec<u8>>]) -> Answer<Table> {
        let mut table =
            match pairs(ask).and_then(|()| Table::empty(ask.from.len(), ask.columns().len())) {
                Ok(table) => table,
                Err(error) => return lacking(error.code()),
            };
        let squares = squares(ask);
        let done = each(answers, squares.len(), |at, answer| {
            let Some(square) = squares.get(at) else {
                return Answer::Done(());
            };
            let value = match open(answer) {
                Answer::Refused(_, said) if is_no_way(&said) => return Answer::Done(()),
                Answer::Refused(why, said) => return Answer::Refused(why, said),
                Answer::Unknown(said) => return Answer::Unknown(said),
                Answer::Done(value) => value,
            };
            let (metres, seconds) = (list(&value, "distances"), list(&value, "durations"));
            if metres.len() != square.from.len() || seconds.len() != square.from.len() {
                return lacking("distances");
            }
            let off = |name: &str, all: usize| -> Vec<bool> {
                let points = list(&value, name);
                (0..all).map(|i| self.is_off(points.get(i))).collect()
            };
            let off_from = off("sources", square.from.len());
            let off_to = off("destinations", square.to.len());
            for (((row, _), off), (metres, seconds)) in square
                .from
                .iter()
                .zip(off_from)
                .zip(metres.iter().zip(seconds))
            {
                let (Some(metres), Some(seconds)) = (metres.as_array(), seconds.as_array()) else {
                    return lacking("distances");
                };
                if metres.len() != square.to.len() || seconds.len() != square.to.len() {
                    return lacking("distances");
                }
                for (((column, _), off_to), pair) in square
                    .to
                    .iter()
                    .zip(&off_to)
                    .zip(metres.iter().zip(seconds))
                {
                    match pair {
                        // No way between them.
                        (Value::Null, _) | (_, Value::Null) => {}
                        _ if off || *off_to => {}
                        (metres, seconds) => {
                            let both = metres.as_f64().zip(seconds.as_f64());
                            let both = both.filter(|(m, s)| *m >= 0.0 && *s >= 0.0);
                            match both.and_then(|(m, s)| leg(m, s)) {
                                Some(leg) => table.set(*row, *column, leg),
                                None => table.doubt(*row, *column),
                            }
                        }
                    }
                }
            }
            Answer::Done(())
        });
        done.map(|_| {
            for (row, one) in ask.from.iter().enumerate() {
                for (column, two) in ask.columns().iter().enumerate() {
                    if one == two {
                        table.set(row, column, Leg::default());
                    }
                }
            }
            table
        })
    }
}

/// Up to a hundred stops each; the last of one is the first of the next.
fn parts(stops: &[Point]) -> impl Iterator<Item = &[Point]> {
    (0..stops.len().saturating_sub(1))
        .step_by(POINTS - 1)
        .filter_map(move |from| stops.get(from..(from + POINTS).min(stops.len())))
}

/// A part of a table that one request asks for: rows and columns, each with its place among the points.
struct Square {
    points: Vec<Point>,
    from: Vec<(usize, usize)>,
    to: Vec<(usize, usize)>,
}

fn squares(ask: &Pairs) -> Vec<Square> {
    let (rows, columns) = (ask.from.len(), ask.columns().len());
    // From each to each of up to a hundred points is one request.
    let same = ask.to.is_empty() || ask.to == ask.from;
    if same && rows <= POINTS {
        let all: Vec<_> = (0..rows).map(|i| (i, i)).collect();
        return vec![Square {
            points: ask.from.clone(),
            from: all.clone(),
            to: all,
        }];
    }
    // As many of the longer side as the shorter leaves room for, but half at least.
    let side = |this: usize, other: usize| {
        if other < POINTS / 2 {
            POINTS - other
        } else {
            POINTS / 2
        }
        .min(this)
        .max(1)
    };
    let (high, wide) = (side(rows, columns), side(columns, rows));
    let mut out = Vec::new();
    for (down, from) in ask.from.chunks(high).enumerate() {
        for (across, to) in ask.columns().chunks(wide).enumerate() {
            out.push(Square {
                points: from.iter().chain(to).copied().collect(),
                from: (0..from.len()).map(|i| (down * high + i, i)).collect(),
                to: (0..to.len())
                    .map(|i| (across * wide + i, from.len() + i))
                    .collect(),
            });
        }
    }
    out
}

fn numbers(all: &[(usize, usize)]) -> String {
    let all: Vec<String> = all.iter().map(|(_, place)| place.to_string()).collect();
    all.join(";")
}

fn exclude(avoid: Avoid) -> String {
    let all = [
        (avoid.tolls, "toll"),
        (avoid.motorways, "motorway"),
        (avoid.ferries, "ferry"),
    ];
    let names: Vec<&str> = all
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| *name)
        .collect();
    names.join(",")
}

fn is_no_way(said: &Said) -> bool {
    matches!(said.code.as_str(), "NoRoute" | "NoTable" | "NoSegment")
}

/// The JSON in an answer, if it says that all went well.
fn open(answer: &Response<Vec<u8>>) -> Answer<Value> {
    let status = answer.status();
    let value = match json(answer) {
        Answer::Done(value) => value,
        _ if status != StatusCode::OK => return failed(status, Said::default()),
        other => return other,
    };
    let code = text(&value, "code");
    if status == StatusCode::OK && matches!(code.as_str(), "" | "Ok") {
        return Answer::Done(value);
    }
    let said = if code.is_empty() {
        // Nominatim.
        Said {
            code: text(&value, "error/code"),
            text: text(&value, "error/message"),
        }
    } else {
        Said {
            code,
            text: text(&value, "message"),
        }
    };
    if status == StatusCode::OK {
        return Answer::Refused(Why::Other, said);
    }
    failed(status, said)
}

fn failed<T>(status: StatusCode, mut said: Said) -> Answer<T> {
    if said.code.is_empty() {
        status.as_str().clone_into(&mut said.code);
    }
    let why = match status.as_u16() {
        400 | 414 | 422 => Why::Invalid,
        401 | 403 => Why::Rights,
        404 => Why::Other,
        _ => return Answer::Unknown(said),
    };
    Answer::Refused(why, said)
}

fn places(value: &Value) -> Answer<Vec<Place>> {
    match value.as_array() {
        Some(found) => all(found, place),
        None => lacking("places"),
    }
}

/// The next page is asked for by the numbers of all places seen so far. Empty if there are no more.
fn next(value: &Value, seen: &str) -> String {
    let found = value.as_array().map_or(&[][..], Vec::as_slice);
    if found.len() < PLACES {
        return String::new();
    }
    let mut out = seen.to_owned();
    for one in found {
        let id = text(one, "place_id");
        if !id.is_empty() {
            if !out.is_empty() {
                out.push(',');
            }
            out.push_str(&id);
        }
    }
    if out.len() > SEEN || out == seen {
        return String::new();
    }
    out
}

fn place(one: &Value) -> Option<Place> {
    let degree = |name: &str| match find(one, name)? {
        Value::String(text) => text.parse::<f64>().ok(),
        other => other.as_f64(),
    };
    let point = Point::new(degree("lat")?, degree("lon")?).ok()?;
    let nothing = Value::Null;
    let parts = find(one, "address").unwrap_or(&nothing);
    let first = |names: &[&str]| {
        let mut found = names.iter().map(|name| text(parts, name));
        found.find(|t| !t.is_empty()).unwrap_or_default()
    };
    let kind = [text(one, "category"), text(one, "type")].join("=");
    let letter = match text(one, "osm_type").as_str() {
        "node" => "N",
        "way" => "W",
        "relation" => "R",
        _ => "",
    };
    // A line along which house numbers are reckoned is a way of this kind.
    let between = letter == "W" && kind == "place=house";
    let fit = match number(one, "place_rank") {
        _ if between => Fit::Between,
        Some(rank) if rank >= 28.0 => Fit::House,
        Some(rank) if rank >= 26.0 => Fit::Street,
        Some(_) => Fit::Area,
        None => Fit::Unsaid,
    };
    let more = |name: &str| text(find(one, "extratags").unwrap_or(&nothing), name);
    let phone = [more("phone"), more("contact:phone")];
    Some(Place {
        id: if letter.is_empty() {
            String::new()
        } else {
            format!("{letter}{}", text(one, "osm_id"))
        },
        name: text(one, "name"),
        address: text(one, "display_name"),
        parts: Parts {
            country: first(&["country"]),
            country_code: first(&["country_code"]).to_ascii_uppercase(),
            state: first(&["state", "province", "region", "state_district"]),
            city: first(&["city", "town", "village", "municipality", "hamlet"]),
            district: first(&["city_district", "borough", "district"]),
            quarter: first(&["suburb", "quarter", "neighbourhood"]),
            street: first(&["road", "pedestrian", "footway", "path", "square"]),
            number: first(&["house_number"]),
            postcode: first(&["postcode"]),
            area: String::new(),
        },
        point,
        fit,
        kind: if kind == "=" { String::new() } else { kind },
        phone: phone
            .into_iter()
            .find(|p| !p.is_empty())
            .unwrap_or_default(),
        ..Place::default()
    })
}

fn route(value: &Value, ask: &Way, wanted: usize) -> Option<Route> {
    let length = |value: &Value| leg(number(value, "distance")?, number(value, "duration")?);
    let whole = length(value)?;
    let legs: Vec<Leg> = list(value, "legs")
        .iter()
        .map(length)
        .collect::<Option<_>>()?;
    if legs.len() != wanted {
        return None;
    }
    let mut path = Vec::new();
    if ask.path {
        for point in from_polyline(&text(value, "geometry"), 5).ok()? {
            along(&mut path, point);
        }
    }
    Some(Route {
        metres: whole.metres,
        seconds: whole.seconds,
        legs,
        path,
        ..Route::default()
    })
}

fn no_city(city: &str) -> Result<(), Error> {
    if city.is_empty() {
        Ok(())
    } else {
        Err(Error::NotOffered("city"))
    }
}
