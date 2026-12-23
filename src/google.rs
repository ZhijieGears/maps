//! Google Maps: the Geocoding API v4, the Places API (New) and the Routes API.

use http::{Method, Request, Response, StatusCode};
use serde_json::{Value, json};

use crate::error::Error;
use crate::money::money;
use crate::online::{
    Address, Answer, By, Closed, Fit, Hint, Leave, Page, Pairs, Parts, Place, Provider, Route,
    Said, Search, Toll, Typed, Way, Why,
};
use crate::point::{Area, Point};
use crate::polyline::from_polyline;
use crate::table::{Leg, Table};
use crate::wire::{
    AGENT, all, along, around, country, degree, each, escape, find, form, joined, json as read,
    lacking, leg, list, number, pairs, request, sort, text, token, unclear, way, within_country,
    words,
};

/// How many stops one request can have: 25 between the first and the last.
const STOPS: usize = 27;
/// How many points on each side: 25 times 25 are the 625 pairs it allows.
const SIDE: usize = 25;
/// How many kinds of places it takes at once.
const KINDS: usize = 50;

/// What Google knows you by.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct GoogleKeys {
    /// The API key: for the Geocoding API, the Places API (New) and the Routes API.
    pub key: String,
}

impl std::fmt::Debug for GoogleKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleKeys").finish_non_exhaustive()
    }
}

/// Google Maps: worldwide.
#[derive(Clone)]
pub struct Google(GoogleKeys);

impl std::fmt::Debug for Google {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Google")
    }
}

impl Google {
    /// With your key.
    pub fn new(keys: &GoogleKeys) -> Result<Self, Error> {
        token(&keys.key, 200, "key").map_err(|_| Error::BadKey("key"))?;
        if keys.key.is_empty() {
            return Err(Error::BadKey("key"));
        }
        Ok(Self(keys.clone()))
    }

    /// `mask` is what it shall say: some of it costs more.
    fn get(
        &self,
        address: &str,
        fields: Vec<(&str, String)>,
        mask: &str,
    ) -> Result<Request<Vec<u8>>, Error> {
        let fields: Vec<_> = fields.into_iter().filter(|(_, v)| !v.is_empty()).collect();
        let mark = if fields.is_empty() { "" } else { "?" };
        let address = format!("{address}{mark}{}", form(&fields));
        let headers = [
            ("user-agent", AGENT),
            ("x-goog-api-key", self.0.key.as_str()),
            ("x-goog-fieldmask", mask),
        ];
        request(Method::GET, &address, &headers, Vec::new())
    }

    fn post(&self, address: &str, body: &Value, mask: &str) -> Result<Request<Vec<u8>>, Error> {
        let headers = [
            ("user-agent", AGENT),
            ("content-type", "application/json"),
            ("x-goog-api-key", self.0.key.as_str()),
            ("x-goog-fieldmask", mask),
        ];
        request(
            Method::POST,
            address,
            &headers,
            body.to_string().into_bytes(),
        )
    }
}

/// What is asked of an address.
const ADDRESS: &str = "results.placeId,results.location,results.granularity,results.formattedAddress,results.addressComponents,results.types";

/// What is asked of a place, with `places.` before each in a search.
const PLACE: [&str; 8] = [
    "id",
    "displayName",
    "formattedAddress",
    "addressComponents",
    "location",
    "types",
    "primaryType",
    "businessStatus",
];
const PHONE: &str = "internationalPhoneNumber";

fn mask(before: &str, phone: bool) -> String {
    let phone = phone.then_some(PHONE);
    let names: Vec<String> = PLACE
        .iter()
        .copied()
        .chain(phone)
        .map(|name| format!("{before}{name}"))
        .collect();
    names.join(",")
}

impl Provider for Google {
    fn name(&self) -> &'static str {
        "google"
    }

    fn locate(&self, ask: &Address) -> Result<Request<Vec<u8>>, Error> {
        words(&ask.text, 1000, "text")?;
        common(&ask.country, &ask.city, &ask.language)?;
        let mut address = String::from("https://geocode.googleapis.com/v4/geocode/address/");
        escape(&ask.text, &mut address);
        let fields = vec![
            ("languageCode", ask.language.clone()),
            ("regionCode", ask.country.clone()),
        ];
        self.get(&address, fields, ADDRESS)
    }

    fn located(&self, ask: &Address, answer: &Response<Vec<u8>>) -> Answer<Vec<Place>> {
        open(answer).and_then(|value| {
            some(&value, "results")
                .and_then(|found| all(found, address))
                .map(|mut places| {
                    within_country(&mut places, &ask.country);
                    places
                })
        })
    }

    fn describe(&self, point: Point, language: &str) -> Result<Request<Vec<u8>>, Error> {
        token(language, 20, "language")?;
        real(point, "point")?;
        let address = format!(
            "https://geocode.googleapis.com/v4/geocode/location/{},{}",
            degree(point.lat),
            degree(point.lon)
        );
        let fields = vec![("languageCode", language.to_owned())];
        self.get(&address, fields, ADDRESS)
    }

    fn described(&self, asked: Point, answer: &Response<Vec<u8>>) -> Answer<Option<Place>> {
        open(answer).and_then(|value| {
            // The most exact comes first; those behind it are the street, the town, the country.
            let found = some(&value, "results");
            let first = found.map(|found| found.get(..1).unwrap_or(found));
            first.and_then(|first| all(first, address)).map(|places| {
                places.into_iter().next().map(|mut place| {
                    place.metres = Some(asked.metres_to(place.point));
                    place
                })
            })
        })
    }

    fn search(&self, ask: &Search) -> Result<Request<Vec<u8>>, Error> {
        common(&ask.country, &ask.city, &ask.language)?;
        let near = around(ask.near, ask.within)?;
        if ask.kinds.len() > KINDS {
            return Err(Error::TooLarge("kinds"));
        }
        for kind in &ask.kinds {
            token(kind, 60, "kinds")?;
            words(kind, 60, "kinds")?;
        }
        let mask = mask("places.", ask.phone);
        let within = f64::from(ask.within);
        let mut body = json!({});
        if ask.text.is_empty() {
            // Only what is near can be found by its kind alone.
            let near = near.ok_or(Error::BadField(if ask.kinds.is_empty() {
                "text"
            } else {
                "near"
            }))?;
            if ask.kinds.is_empty() {
                return Err(Error::BadField("text"));
            }
            if !ask.page.is_empty() {
                return Err(Error::BadField("page"));
            }
            put(&mut body, "includedTypes", json!(ask.kinds));
            put(&mut body, "maxResultCount", json!(20));
            put(&mut body, "rankPreference", json!("DISTANCE"));
            let circle = json!({"circle": {"center": place(near), "radius": within}});
            put(&mut body, "locationRestriction", circle);
            tongue(&mut body, &ask.country, &ask.language);
            let address = "https://places.googleapis.com/v1/places:searchNearby";
            return self.post(address, &body, &mask);
        }
        words(&ask.text, 1000, "text")?;
        if ask.page.len() > 4000 || !ask.page.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::BadField("page"));
        }
        put(&mut body, "textQuery", json!(ask.text));
        put(&mut body, "pageSize", json!(20));
        match ask.kinds.as_slice() {
            [] => {}
            [kind] => {
                put(&mut body, "includedType", json!(kind));
                put(&mut body, "strictTypeFiltering", json!(true));
            }
            _ => return Err(Error::NotOffered("kinds")),
        }
        if !ask.page.is_empty() {
            put(&mut body, "pageToken", json!(ask.page));
        }
        if let Some(near) = near {
            let area = Area::around(near, within)?;
            let low = Point {
                lat: area.south,
                lon: area.west,
            };
            let high = Point {
                lat: area.north,
                lon: area.east,
            };
            let square = json!({"rectangle": {"low": place(low), "high": place(high)}});
            put(&mut body, "locationRestriction", square);
            put(&mut body, "rankPreference", json!("DISTANCE"));
        }
        tongue(&mut body, &ask.country, &ask.language);
        let address = "https://places.googleapis.com/v1/places:searchText";
        self.post(address, &body, &(mask + ",nextPageToken"))
    }

    fn searched(&self, ask: &Search, answer: &Response<Vec<u8>>) -> Answer<Page> {
        open(answer).and_then(|value| {
            some(&value, "places")
                .and_then(|places| all(places, found))
                .map(|mut places| {
                    within_country(&mut places, &ask.country);
                    sort(&mut places, ask.near, ask.within);
                    Page {
                        places,
                        next: text(&value, "nextPageToken"),
                    }
                })
        })
    }

    fn suggest(&self, ask: &Typed) -> Result<Request<Vec<u8>>, Error> {
        words(&ask.text, 1000, "text")?;
        common(&ask.country, &ask.city, &ask.language)?;
        token(&ask.session, 36, "session")?;
        let mut body = json!({"input": ask.text});
        if !ask.session.is_empty() {
            put(&mut body, "sessionToken", json!(ask.session));
        }
        if let Some(near) = ask.near {
            real(near, "near")?;
            let circle = json!({"circle": {"center": place(near), "radius": 50_000.0}});
            put(&mut body, "locationBias", circle);
        }
        if !ask.country.is_empty() {
            put(&mut body, "includedRegionCodes", json!([ask.country]));
        }
        tongue(&mut body, "", &ask.language);
        self.post(
            "https://places.googleapis.com/v1/places:autocomplete",
            &body,
            "suggestions.placePrediction.placeId,suggestions.placePrediction.structuredFormat,suggestions.placePrediction.text.text",
        )
    }

    fn suggested(&self, _: &Typed, answer: &Response<Vec<u8>>) -> Answer<Vec<Hint>> {
        open(answer).and_then(|value| {
            let hint = |one: &Value| {
                let one = find(one, "placePrediction")?;
                let mut name = text(one, "structuredFormat/mainText/text");
                if name.is_empty() {
                    name = text(one, "text/text");
                }
                (!name.is_empty()).then(|| Hint {
                    id: text(one, "placeId"),
                    name,
                    note: text(one, "structuredFormat/secondaryText/text"),
                    point: None,
                })
            };
            some(&value, "suggestions").map(|found| found.iter().filter_map(hint).collect())
        })
    }

    fn look(&self, id: &str, language: &str, session: &str) -> Result<Request<Vec<u8>>, Error> {
        token(language, 20, "language")?;
        token(session, 36, "session")?;
        token(id, 1000, "id")?;
        if id.is_empty() {
            return Err(Error::BadField("id"));
        }
        let address = format!("https://places.googleapis.com/v1/places/{id}");
        let fields = vec![
            ("languageCode", language.to_owned()),
            ("sessionToken", session.to_owned()),
        ];
        self.get(&address, fields, &mask("", false))
    }

    fn looked(&self, answer: &Response<Vec<u8>>) -> Answer<Place> {
        open(answer)
            .and_then(|value| found(&value).map_or_else(|| lacking("location"), Answer::Done))
    }

    fn route(&self, ask: &Way) -> Result<Vec<Request<Vec<u8>>>, Error> {
        way(ask)?;
        if ask.stops.len() > STOPS && matches!(ask.leave, Leave::At(_)) {
            // When the second part begins is only known when the first is.
            return Err(Error::NotOffered("leave"));
        }
        let mut mask = String::from(
            "routes.distanceMeters,routes.duration,routes.legs.distanceMeters,routes.legs.duration",
        );
        if ask.path {
            mask.push_str(",routes.polyline.encodedPolyline");
        }
        if ask.toll {
            mask.push_str(",routes.travelAdvisory.tollInfo");
        }
        parts(&ask.stops)
            .map(|stops| {
                let (Some((first, rest)), true) = (stops.split_first(), stops.len() > 1) else {
                    return Err(Error::BadField("stops"));
                };
                let (last, between) = rest.split_last().ok_or(Error::BadField("stops"))?;
                let mut body = json!({"origin": stop(*first), "destination": stop(*last)});
                if !between.is_empty() {
                    let between: Vec<Value> = between.iter().map(|p| stop(*p)).collect();
                    put(&mut body, "intermediates", json!(between));
                }
                how(&mut body, ask.by, ask.leave);
                if let Some(avoid) = avoid(ask.avoid) {
                    put(&mut body, "routeModifiers", avoid);
                }
                if ask.others {
                    put(&mut body, "computeAlternativeRoutes", json!(true));
                }
                if ask.toll {
                    put(&mut body, "extraComputations", json!(["TOLLS"]));
                }
                let address = "https://routes.googleapis.com/directions/v2:computeRoutes";
                self.post(address, &body, &mask)
            })
            .collect()
    }

    fn routed(&self, ask: &Way, answers: &[Response<Vec<u8>>]) -> Answer<Vec<Route>> {
        let parts: Vec<&[Point]> = parts(&ask.stops).collect();
        each(answers, parts.len(), |at, answer| {
            let legs = parts.get(at).map_or(0, |p| p.len().saturating_sub(1));
            open(answer).and_then(|value| {
                some(&value, "routes").and_then(|routes| {
                    let routes = routes.iter().map(|r| route(r, ask, legs));
                    let routes: Option<Vec<Route>> = routes.collect();
                    routes.map_or_else(|| lacking("routes"), Answer::Done)
                })
            })
        })
        .map(joined)
    }

    fn table(&self, ask: &Pairs) -> Result<Vec<Request<Vec<u8>>>, Error> {
        pairs(ask)?;
        squares(ask)
            .map(|(_, from, _, to)| {
                let avoid = avoid(ask.avoid);
                let from: Vec<Value> = from
                    .iter()
                    .map(|point| {
                        let mut one = json!({"waypoint": stop(*point)});
                        if let Some(avoid) = &avoid {
                            put(&mut one, "routeModifiers", avoid.clone());
                        }
                        one
                    })
                    .collect();
                let to: Vec<Value> = to.iter().map(|p| json!({"waypoint": stop(*p)})).collect();
                let mut body = json!({"origins": from, "destinations": to});
                how(&mut body, ask.by, ask.leave);
                self.post(
                    "https://routes.googleapis.com/distanceMatrix/v2:computeRouteMatrix",
                    &body,
                    "originIndex,destinationIndex,status,condition,distanceMeters,duration",
                )
            })
            .collect()
    }

    fn tabled(&self, ask: &Pairs, answers: &[Response<Vec<u8>>]) -> Answer<Table> {
        let mut table =
            match pairs(ask).and_then(|()| Table::empty(ask.from.len(), ask.columns().len())) {
                Ok(table) => table,
                Err(error) => return lacking(error.code()),
            };
        let squares: Vec<_> = squares(ask).collect();
        let done = each(answers, squares.len(), |at, answer| {
            open(answer).map(|value| {
                let Some((top, from, left, to)) = squares.get(at) else {
                    return;
                };
                let mut seen = vec![false; from.len() * to.len()];
                for cell in value.as_array().map_or(&[][..], Vec::as_slice) {
                    // What is 0 may be left out.
                    let index = |name: &str| match find(cell, name) {
                        None | Some(Value::Null) => Some(0),
                        Some(index) => index.as_u64().and_then(|i| usize::try_from(i).ok()),
                    };
                    let (Some(row), Some(column)) = (
                        index("originIndex").filter(|i| *i < from.len()),
                        index("destinationIndex").filter(|i| *i < to.len()),
                    ) else {
                        continue;
                    };
                    let fine = number(cell, "status/code").unwrap_or(0.0) == 0.0;
                    let known = match text(cell, "condition").as_str() {
                        "ROUTE_EXISTS" if fine => match length(cell) {
                            Some(leg) => {
                                table.set(top + row, left + column, leg);
                                true
                            }
                            None => false,
                        },
                        "ROUTE_NOT_FOUND" if fine => true,
                        _ => false,
                    };
                    if let Some(seen) = seen.get_mut(row * to.len() + column) {
                        *seen |= known;
                    }
                }
                for (row, one) in from.iter().enumerate() {
                    for (column, two) in to.iter().enumerate() {
                        if one == two {
                            table.set(top + row, left + column, Leg::default());
                        } else if !seen.get(row * to.len() + column).is_some_and(|s| *s) {
                            table.doubt(top + row, left + column);
                        }
                    }
                }
            })
        });
        done.map(|_| table)
    }
}

/// Up to 27 stops each; the last of one is the first of the next.
fn parts(stops: &[Point]) -> impl Iterator<Item = &[Point]> {
    (0..stops.len().saturating_sub(1))
        .step_by(STOPS - 1)
        .filter_map(move |from| stops.get(from..(from + STOPS).min(stops.len())))
}

/// Up to 25 times 25 pairs each: from which row, the rows, from which column, the columns.
fn squares(ask: &Pairs) -> impl Iterator<Item = (usize, &[Point], usize, &[Point])> {
    ask.from
        .chunks(SIDE)
        .enumerate()
        .flat_map(move |(down, from)| {
            let columns = ask.columns().chunks(SIDE).enumerate();
            columns.map(move |(across, to)| (down * SIDE, from, across * SIDE, to))
        })
}

/// The JSON in an answer, if it says that all went well.
fn open(answer: &Response<Vec<u8>>) -> Answer<Value> {
    let status = answer.status();
    json_of(answer).and_then(|value| {
        // The table is a list, and its error is in a list, too.
        let error = find(&value, "error").or_else(|| find(value.get(0)?, "error"));
        let Some(error) = error else {
            if status == StatusCode::OK {
                return Answer::Done(value);
            }
            return unclear(answer, status.as_str());
        };
        let said = Said {
            code: text(error, "status"),
            text: text(error, "message"),
        };
        let key = list(error, "details").iter().any(|detail| {
            let reason = text(detail, "reason");
            reason.starts_with("API_KEY")
                || reason == "SERVICE_DISABLED"
                || reason == "BILLING_DISABLED"
        });
        let why = match said.code.as_str() {
            _ if key => Why::Rights,
            "UNAUTHENTICATED" | "PERMISSION_DENIED" => Why::Rights,
            "INVALID_ARGUMENT" | "FAILED_PRECONDITION" | "OUT_OF_RANGE" => Why::Invalid,
            "NOT_FOUND" => Why::NotFound,
            "UNIMPLEMENTED" => Why::Other,
            _ => return Answer::Unknown(said),
        };
        Answer::Refused(why, said)
    })
}

/// An answer without anything in it says nothing: all fields were empty.
fn json_of(answer: &Response<Vec<u8>>) -> Answer<Value> {
    match read(answer) {
        Answer::Unknown(_) if answer.status() != StatusCode::OK => {
            unclear(answer, answer.status().as_str())
        }
        other => other,
    }
}

/// What is in a list. If there is nothing Google sends `{}`; anything else without the list is no answer of Google.
fn some<'a>(value: &'a Value, name: &str) -> Answer<&'a [Value]> {
    match (find(value, name), value.as_object()) {
        (Some(Value::Array(found)), _) => Answer::Done(found),
        (None, Some(fields)) if fields.keys().all(|k| k == "nextPageToken") => Answer::Done(&[]),
        _ => lacking(name),
    }
}

/// A result of the geocoder.
fn address(one: &Value) -> Option<Place> {
    let kinds = kinds(one);
    let is = |wanted: &[&str]| kinds.iter().any(|k| wanted.contains(&k.as_str()));
    let fit = match text(one, "granularity").as_str() {
        "ROOFTOP" => Fit::House,
        "RANGE_INTERPOLATED" => Fit::Between,
        "GEOMETRIC_CENTER" if is(&["route", "intersection"]) => Fit::Street,
        "GEOMETRIC_CENTER"
            if is(&[
                "premise",
                "subpremise",
                "establishment",
                "point_of_interest",
            ]) =>
        {
            Fit::House
        }
        "GEOMETRIC_CENTER" | "APPROXIMATE" => Fit::Area,
        _ => Fit::Unsaid,
    };
    Some(Place {
        id: text(one, "placeId"),
        address: text(one, "formattedAddress"),
        parts: components(one),
        point: position(one)?,
        fit,
        kind: kinds.into_iter().next().unwrap_or_default(),
        ..Place::default()
    })
}

/// A place of the Places API.
fn found(one: &Value) -> Option<Place> {
    let kinds = kinds(one);
    let is = |wanted: &[&str]| kinds.iter().any(|k| wanted.contains(&k.as_str()));
    let fit = if is(&["route", "intersection"]) {
        Fit::Street
    } else if is(&["political", "postal_code", "plus_code"]) {
        Fit::Area
    } else {
        Fit::House
    };
    let first = text(one, "primaryType");
    Some(Place {
        id: text(one, "id"),
        name: text(one, "displayName/text"),
        address: text(one, "formattedAddress"),
        parts: components(one),
        point: position(one)?,
        fit,
        kind: if first.is_empty() {
            kinds.into_iter().next().unwrap_or_default()
        } else {
            first
        },
        phone: text(one, PHONE),
        closed: match text(one, "businessStatus").as_str() {
            "CLOSED_PERMANENTLY" => Closed::ForGood,
            "CLOSED_TEMPORARILY" => Closed::ForNow,
            _ => Closed::No,
        },
        ..Place::default()
    })
}

fn kinds(one: &Value) -> Vec<String> {
    let kinds = list(one, "types").iter();
    kinds.filter_map(Value::as_str).map(str::to_owned).collect()
}

fn position(one: &Value) -> Option<Point> {
    let at = find(one, "location")?;
    // What is 0 may be left out, but not both.
    let degree = |name: &str| match find(at, name) {
        None => Some(0.0),
        Some(value) => value.as_f64(),
    };
    if find(at, "latitude").is_none() && find(at, "longitude").is_none() {
        return None;
    }
    Point::new(degree("latitude")?, degree("longitude")?).ok()
}

fn components(one: &Value) -> Parts {
    let all = list(one, "addressComponents");
    let named = |name: &str, field: &str| {
        let has = |c: &&Value| list(c, "types").iter().any(|t| t.as_str() == Some(name));
        all.iter()
            .find(has)
            .map_or_else(String::new, |c| text(c, field))
    };
    let first = |names: &[&str]| {
        let found = names.iter().map(|name| named(name, "longText"));
        found
            .into_iter()
            .find(|t| !t.is_empty())
            .unwrap_or_default()
    };
    Parts {
        country: first(&["country"]),
        country_code: named("country", "shortText"),
        state: first(&["administrative_area_level_1"]),
        city: first(&[
            "locality",
            "postal_town",
            "administrative_area_level_3",
            "administrative_area_level_2",
        ]),
        district: first(&["sublocality_level_1", "sublocality"]),
        quarter: first(&["neighborhood", "sublocality_level_2"]),
        street: first(&["route"]),
        number: first(&["street_number"]),
        postcode: first(&["postal_code"]),
        area: String::new(),
    }
}

fn route(value: &Value, ask: &Way, wanted: usize) -> Option<Route> {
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
        for point in from_polyline(&text(value, "polyline/encodedPolyline"), 5).ok()? {
            along(&mut path, point);
        }
    }
    let toll = match find(value, "travelAdvisory/tollInfo") {
        _ if !ask.toll => Toll::Unsaid,
        None => Toll::Free,
        Some(info) => {
            let sums = list(info, "estimatedPrice").iter().map(|sum| {
                // Whole ones come as a text.
                let units = text(sum, "units");
                let units = if units.is_empty() {
                    0
                } else {
                    units.parse().ok()?
                };
                let nanos = find(sum, "nanos").map_or(Some(0), Value::as_i64)?;
                money(units, nanos, &text(sum, "currencyCode"))
            });
            Toll::Costs(sums.collect::<Option<_>>().unwrap_or_default())
        }
    };
    Some(Route {
        metres: whole.metres,
        seconds: whole.seconds,
        legs,
        path,
        toll,
    })
}

/// `{"distanceMeters": 772, "duration": "165s"}`; what is 0 may be left out, but not both.
fn length(value: &Value) -> Option<Leg> {
    let seconds = match find(value, "duration") {
        Some(Value::String(text)) => Some(text.strip_suffix('s')?.parse::<f64>().ok()?),
        Some(_) => return None,
        None => None,
    };
    let metres = match find(value, "distanceMeters") {
        Some(_) => Some(number(value, "distanceMeters")?),
        None => None,
    };
    if seconds.is_none() && metres.is_none() {
        return None;
    }
    let seconds = seconds.unwrap_or(0.0);
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    leg(metres.unwrap_or(0.0), seconds)
}

fn put(body: &mut Value, name: &str, value: Value) {
    if let Some(body) = body.as_object_mut() {
        body.insert(name.to_owned(), value);
    }
}

fn place(point: Point) -> Value {
    json!({"latitude": point.lat, "longitude": point.lon})
}

fn stop(point: Point) -> Value {
    json!({"location": {"latLng": place(point)}})
}

fn how(body: &mut Value, by: By, leave: Leave) {
    let mode = match by {
        By::Drive => "DRIVE",
        By::Scooter => "TWO_WHEELER",
        By::Cycle => "BICYCLE",
        By::Walk => "WALK",
    };
    put(body, "travelMode", json!(mode));
    // For those who cycle or walk traffic does not matter, and it refuses to be told of it.
    if matches!(by, By::Drive | By::Scooter) {
        let traffic = if leave == Leave::Any {
            "TRAFFIC_UNAWARE"
        } else {
            "TRAFFIC_AWARE"
        };
        put(body, "routingPreference", json!(traffic));
        if let Leave::At(time) = leave {
            put(body, "departureTime", json!(time.to_string()));
        }
    }
}

fn avoid(avoid: crate::online::Avoid) -> Option<Value> {
    (avoid != crate::online::Avoid::default()).then(|| {
        json!({"avoidTolls": avoid.tolls, "avoidHighways": avoid.motorways, "avoidFerries": avoid.ferries})
    })
}

fn tongue(body: &mut Value, country: &str, language: &str) {
    if !country.is_empty() {
        put(body, "regionCode", json!(country));
    }
    if !language.is_empty() {
        put(body, "languageCode", json!(language));
    }
}

fn common(of: &str, city: &str, language: &str) -> Result<(), Error> {
    country(of)?;
    if !city.is_empty() {
        return Err(Error::NotOffered("city"));
    }
    token(language, 20, "language")
}

fn real(point: Point, field: &'static str) -> Result<(), Error> {
    if point.is_real() {
        Ok(())
    } else {
        Err(Error::BadField(field))
    }
}
