//! Amap (高德地图): <https://lbs.amap.com/api/webservice/summary>.

use http::{Method, Request, Response, StatusCode};
use md5::{Digest, Md5};
use serde_json::Value;

use crate::datum::{from_gcj02, to_gcj02};
use crate::error::Error;
use crate::money::money;
use crate::online::{
    Address, Answer, Avoid, By, Fit, Hint, Leave, Page, Pairs, Parts, Place, Provider, Route, Said,
    Search, Toll, Typed, Way, Why,
};
use crate::point::Point;
use crate::table::{Leg, Table};
use crate::wire::{
    AGENT, along, around, country, degree, each, find, form, joined, json, lacking, leg, list,
    number, pairs, request, sort, text, token, unclear, way, within_country, words,
};

/// How many places a page has.
const PAGE: usize = 25;
/// How many points the distance can be asked from at once.
const FROM: usize = 100;

/// What Amap knows you by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AmapKeys {
    /// The key for its web service (Web服务).
    pub key: String,
    /// The private key, if you have switched on the digital signature; else empty.
    pub secret: String,
}

/// Amap: China.
#[derive(Clone)]
pub struct Amap(AmapKeys);

impl std::fmt::Debug for Amap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Amap")
    }
}

impl Amap {
    /// With your key.
    pub fn new(keys: &AmapKeys) -> Result<Self, Error> {
        let fine = |key: &str| key.len() <= 100 && key.bytes().all(|b| b.is_ascii_alphanumeric());
        if keys.key.is_empty() || !fine(&keys.key) {
            return Err(Error::BadKey("key"));
        }
        if !fine(&keys.secret) {
            return Err(Error::BadKey("secret"));
        }
        Ok(Self(keys.clone()))
    }

    fn ask(
        &self,
        path: &str,
        mut fields: Vec<(&'static str, String)>,
    ) -> Result<Request<Vec<u8>>, Error> {
        fields.retain(|(_, value)| !value.is_empty());
        fields.push(("key", self.0.key.clone()));
        fields.sort_unstable();
        if !self.0.secret.is_empty() {
            let plain: Vec<String> = fields.iter().map(|(n, v)| format!("{n}={v}")).collect();
            let sum = Md5::digest(format!("{}{}", plain.join("&"), self.0.secret));
            let sum: String = sum.iter().map(|b| format!("{b:02x}")).collect();
            fields.push(("sig", sum));
        }
        let address = format!("https://restapi.amap.com{path}?{}", form(&fields));
        request(Method::GET, &address, &[("user-agent", AGENT)], Vec::new())
    }
}

impl Provider for Amap {
    fn name(&self) -> &'static str {
        "amap"
    }

    fn locate(&self, ask: &Address) -> Result<Request<Vec<u8>>, Error> {
        words(&ask.text, 200, "text")?;
        in_china(&ask.country)?;
        in_chinese(&ask.language)?;
        city(&ask.city)?;
        let fields = vec![("address", ask.text.clone()), ("city", ask.city.clone())];
        self.ask("/v3/geocode/geo", fields)
    }

    fn located(&self, ask: &Address, answer: &Response<Vec<u8>>) -> Answer<Vec<Place>> {
        let found = open(answer).and_then(|value| {
            all(list(&value, "geocodes"), |one| {
                let address = text(one, "formatted_address");
                Some(Place {
                    name: String::new(),
                    parts: parts(one, one, "street", "number"),
                    point: point(&text(one, "location"))?,
                    fit: fit(&text(one, "level")),
                    kind: text(one, "level"),
                    address,
                    ..Place::default()
                })
            })
        });
        found.map(|mut places| {
            within_country(&mut places, &ask.country);
            places
        })
    }

    fn describe(&self, point: Point, language: &str) -> Result<Request<Vec<u8>>, Error> {
        in_chinese(language)?;
        let location = written(point, "point")?;
        self.ask("/v3/geocode/regeo", vec![("location", location)])
    }

    fn described(&self, asked: Point, answer: &Response<Vec<u8>>) -> Answer<Option<Place>> {
        open(answer).and_then(|value| {
            let Some(found) = find(&value, "regeocode") else {
                return lacking("regeocode");
            };
            let address = text(found, "formatted_address");
            if address.is_empty() {
                return Answer::Done(None);
            }
            let nothing = Value::Null;
            let parts_of = find(found, "addressComponent").unwrap_or(&nothing);
            let house = find(parts_of, "streetNumber").unwrap_or(&nothing);
            let at = point(&text(house, "location"));
            let parts = parts(parts_of, house, "street", "number");
            Answer::Done(Some(Place {
                name: text(parts_of, "building/name"),
                address,
                fit: match (&at, parts.number.is_empty(), parts.street.is_empty()) {
                    (Some(_), false, _) => Fit::House,
                    (_, _, false) => Fit::Street,
                    _ => Fit::Area,
                },
                parts,
                point: at.unwrap_or(asked),
                metres: at.map(|at| asked.metres_to(at)),
                ..Place::default()
            }))
        })
    }

    fn search(&self, ask: &Search) -> Result<Request<Vec<u8>>, Error> {
        if ask.kinds.is_empty() || !ask.text.is_empty() {
            words(&ask.text, 80, "text")?;
        }
        in_china(&ask.country)?;
        in_chinese(&ask.language)?;
        city(&ask.city)?;
        let digits = |kind: &String| kind.len() == 6 && kind.bytes().all(|b| b.is_ascii_digit());
        if ask.kinds.len() > 50 || !ask.kinds.iter().all(digits) {
            return Err(Error::BadField("kinds"));
        }
        let page = match ask.page.as_str() {
            "" => 1,
            page => page
                .parse()
                .ok()
                .filter(|page| (1_u32..=1000).contains(page))
                .ok_or(Error::BadField("page"))?,
        };
        let near = around(ask.near, ask.within)?;
        let shown = if ask.phone { "business,navi" } else { "navi" };
        let mut fields = vec![
            ("keywords", ask.text.clone()),
            ("types", ask.kinds.join("|")),
            ("region", ask.city.clone()),
            ("page_size", PAGE.to_string()),
            ("page_num", page.to_string()),
            ("show_fields", shown.to_owned()),
        ];
        if !ask.city.is_empty() {
            fields.push(("city_limit", "true".to_owned()));
        }
        if let Some(near) = near {
            fields.push(("location", written(near, "near")?));
            fields.push(("radius", ask.within.to_string()));
            fields.push(("sortrule", "distance".to_owned()));
            return self.ask("/v5/place/around", fields);
        }
        self.ask("/v5/place/text", fields)
    }

    fn searched(&self, ask: &Search, answer: &Response<Vec<u8>>) -> Answer<Page> {
        open(answer).and_then(|value| {
            let found = list(&value, "pois");
            let page: u32 = ask.page.parse().unwrap_or(1);
            let next = if found.len() < PAGE {
                String::new()
            } else {
                (page + 1).to_string()
            };
            all(found, poi).map(|mut places| {
                within_country(&mut places, &ask.country);
                sort(&mut places, ask.near, ask.within);
                Page { places, next }
            })
        })
    }

    fn suggest(&self, ask: &Typed) -> Result<Request<Vec<u8>>, Error> {
        words(&ask.text, 80, "text")?;
        in_china(&ask.country)?;
        in_chinese(&ask.language)?;
        city(&ask.city)?;
        token(&ask.session, 36, "session")?;
        let mut fields = vec![
            ("keywords", ask.text.clone()),
            ("city", ask.city.clone()),
            ("datatype", "poi".to_owned()),
        ];
        if let Some(near) = ask.near {
            fields.push(("location", written(near, "near")?));
        }
        self.ask("/v3/assistant/inputtips", fields)
    }

    fn suggested(&self, _: &Typed, answer: &Response<Vec<u8>>) -> Answer<Vec<Hint>> {
        open(answer).map(|value| {
            list(&value, "tips")
                .iter()
                .map(|tip| Hint {
                    id: text(tip, "id"),
                    name: text(tip, "name"),
                    note: text(tip, "district") + &text(tip, "address"),
                    point: point(&text(tip, "location")),
                })
                .filter(|hint| !hint.name.is_empty())
                .collect()
        })
    }

    fn look(&self, id: &str, language: &str, session: &str) -> Result<Request<Vec<u8>>, Error> {
        in_chinese(language)?;
        token(session, 36, "session")?;
        token(id, 40, "id")?;
        if id.is_empty() {
            return Err(Error::BadField("id"));
        }
        let fields = vec![
            ("id", id.to_owned()),
            ("show_fields", "business,navi".to_owned()),
        ];
        self.ask("/v5/place/detail", fields)
    }

    fn looked(&self, answer: &Response<Vec<u8>>) -> Answer<Place> {
        open(answer).and_then(|value| {
            let found = list(&value, "pois");
            if found.is_empty() {
                return Answer::Refused(Why::NotFound, said(&value));
            }
            all(found, poi).and_then(|places| {
                places
                    .into_iter()
                    .next()
                    .map_or_else(|| lacking("pois"), Answer::Done)
            })
        })
    }

    fn route(&self, ask: &Way) -> Result<Vec<Request<Vec<u8>>>, Error> {
        way(ask)?;
        at_once(ask.leave)?;
        let path = match ask.by {
            By::Drive => "/v5/direction/driving",
            By::Scooter => "/v5/direction/electrobike",
            By::Cycle => "/v5/direction/bicycling",
            By::Walk => "/v5/direction/walking",
        };
        // Amap does not say how long each part of a way over several stops is: so each is asked for by itself.
        ask.stops
            .windows(2)
            .filter_map(|pair| match pair {
                [from, to] => Some((from, to)),
                _ => None,
            })
            .map(|(from, to)| {
                let mut fields = vec![
                    ("origin", written(*from, "stops")?),
                    ("destination", written(*to, "stops")?),
                    (
                        "show_fields",
                        if ask.path { "cost,polyline" } else { "cost" }.to_owned(),
                    ),
                ];
                if ask.by == By::Drive {
                    let Avoid {
                        tolls,
                        motorways,
                        ferries,
                    } = ask.avoid;
                    let strategy = match (tolls, motorways) {
                        (false, false) => "32",
                        (true, false) => "36",
                        (false, true) => "35",
                        (true, true) => "42",
                    };
                    fields.push(("strategy", strategy.to_owned()));
                    fields.push(("ferry", if ferries { "1" } else { "0" }.to_owned()));
                } else if ask.avoid != Avoid::default() {
                    return Err(Error::NotOffered("avoid"));
                }
                self.ask(path, fields)
            })
            .collect()
    }

    fn routed(&self, ask: &Way, answers: &[Response<Vec<u8>>]) -> Answer<Vec<Route>> {
        let parts = each(answers, ask.stops.len().saturating_sub(1), |_, answer| {
            let answer = match open(answer) {
                // There is no way: too far from any road, not connected, too far for one on foot.
                Answer::Refused(_, said)
                    if matches!(said.code.as_str(), "20801" | "20802" | "20803") =>
                {
                    return Answer::Done(Vec::new());
                }
                answer => answer,
            };
            answer.and_then(|value| {
                let paths = list(&value, "route/paths");
                let some = if ask.others { paths.len() } else { 1 };
                let paths = paths.get(..some).unwrap_or(paths);
                let routes: Option<Vec<Route>> = paths.iter().map(|p| path(p, ask)).collect();
                routes.map_or_else(|| lacking("route/paths"), Answer::Done)
            })
        });
        parts.map(joined)
    }

    fn table(&self, ask: &Pairs) -> Result<Vec<Request<Vec<u8>>>, Error> {
        pairs(ask)?;
        at_once(ask.leave)?;
        if ask.avoid != Avoid::default() {
            return Err(Error::NotOffered("avoid"));
        }
        let kind = match ask.by {
            By::Drive => "1",
            By::Walk => "3",
            By::Scooter | By::Cycle => return Err(Error::NotOffered("by")),
        };
        chunks(ask)
            .map(|(_, to, from)| {
                let mut origins = String::with_capacity(from.len() * 22);
                for (_, point) in &from {
                    if !origins.is_empty() {
                        origins.push('|');
                    }
                    origins.push_str(&written(*point, "from")?);
                }
                let fields = vec![
                    ("origins", origins),
                    ("destination", written(to, "to")?),
                    ("type", kind.to_owned()),
                ];
                self.ask("/v3/distance", fields)
            })
            .collect()
    }

    fn tabled(&self, ask: &Pairs, answers: &[Response<Vec<u8>>]) -> Answer<Table> {
        let mut table = match pairs(ask).and_then(|()| {
            Table::new(ask.from.len(), ask.columns().len(), |row, column| {
                let same = ask.from.get(row) == ask.columns().get(column);
                same.then_some(Leg::default())
            })
        }) {
            Ok(table) => table,
            Err(error) => return lacking(error.code()),
        };
        let chunks: Vec<_> = chunks(ask).collect();
        let done = each(answers, chunks.len(), |at, answer| {
            open(answer).map(|value| {
                let Some((column, _, from)) = chunks.get(at) else {
                    return;
                };
                let results = list(&value, "results");
                for (place, (row, _)) in from.iter().enumerate() {
                    let mine = |r: &&Value| number(r, "origin_id") == Some((place + 1) as f64);
                    match results.iter().find(mine).map(cell) {
                        Some(Cell::Leg(leg)) => table.set(*row, *column, leg),
                        Some(Cell::NoWay) => {}
                        _ => table.doubt(*row, *column),
                    }
                }
            })
        });
        done.map(|_| table)
    }
}

/// What is said of one pair.
enum Cell {
    Leg(Leg),
    NoWay,
    Unsaid,
}

fn cell(value: &Value) -> Cell {
    // 1: no road between them; 2: too far from any road; 3: not in China.
    match text(value, "code").as_str() {
        "1" | "2" | "3" => return Cell::NoWay,
        "" => {}
        _ => return Cell::Unsaid,
    }
    let leg = number(value, "distance")
        .zip(number(value, "duration"))
        .and_then(|(metres, seconds)| leg(metres, seconds));
    match leg {
        Some(leg) if text(value, "info").is_empty() || leg.metres > 0 => Cell::Leg(leg),
        _ => Cell::Unsaid,
    }
}

/// One request each: a column, its point, and up to a hundred rows with their points. Pairs of the same point are not asked for.
fn chunks(ask: &Pairs) -> impl Iterator<Item = (usize, Point, Vec<(usize, Point)>)> + '_ {
    ask.columns()
        .iter()
        .enumerate()
        .flat_map(move |(column, to)| {
            let rows: Vec<(usize, Point)> = ask
                .from
                .iter()
                .enumerate()
                .filter(|(_, from)| *from != to)
                .map(|(row, from)| (row, *from))
                .collect();
            let parts: Vec<_> = rows
                .chunks(FROM)
                .map(|rows| (column, *to, rows.to_vec()))
                .collect();
            parts
        })
}

/// The JSON in an answer, if it says that all went well.
fn open(answer: &Response<Vec<u8>>) -> Answer<Value> {
    if answer.status() != StatusCode::OK {
        return unclear(answer, answer.status().as_str());
    }
    json(answer).and_then(|value| {
        if text(&value, "status") == "1" {
            return Answer::Done(value);
        }
        let said = said(&value);
        let why = match said.code.parse::<u32>().unwrap_or(0) {
            // Too many questions in this moment, or too much to do.
            0 | 10004 | 10014..=10017 | 10019..=10021 | 10029 | 20003 => {
                return Answer::Unknown(said);
            }
            10003 | 10010 | 10044 | 10045 | 40000 | 40003 => Why::Limit,
            10001..=10013 | 10026 | 10041 | 40002 => Why::Rights,
            20000..=20002 | 20012 => Why::Invalid,
            20011 | 20800 => Why::Elsewhere,
            _ => Why::Other,
        };
        Answer::Refused(why, said)
    })
}

fn said(value: &Value) -> Said {
    Said {
        code: text(value, "infocode"),
        text: text(value, "info"),
    }
}

/// All of a list, or an answer that something in it cannot be read.
fn all(found: &[Value], read: impl Fn(&Value) -> Option<Place>) -> Answer<Vec<Place>> {
    let places: Option<Vec<Place>> = found.iter().map(read).collect();
    places.map_or_else(|| lacking("location"), Answer::Done)
}

fn poi(one: &Value) -> Option<Place> {
    let area = text(one, "adcode");
    let parts = Parts {
        country: String::new(),
        country_code: country_of(&area).to_owned(),
        state: text(one, "pname"),
        city: text(one, "cityname"),
        district: text(one, "adname"),
        area,
        ..Parts::default()
    };
    let mut address = String::new();
    for part in [&parts.state, &parts.city, &parts.district] {
        // Beijing is a province and a city at once.
        if !address.ends_with(part.as_str()) {
            address.push_str(part);
        }
    }
    address.push_str(&text(one, "address"));
    Some(Place {
        id: text(one, "id"),
        name: text(one, "name"),
        address,
        parts,
        point: point(&text(one, "location"))?,
        fit: Fit::House,
        kind: text(one, "type"),
        phone: text(one, "business/tel"),
        entrance: point(&text(one, "navi/entr_location")),
        ..Place::default()
    })
}

fn parts(one: &Value, house: &Value, street: &str, number: &str) -> Parts {
    let state = text(one, "province");
    let mut city = text(one, "city");
    // For Beijing, Shanghai, Tianjin and Chongqing it says only the province.
    if city.is_empty()
        && matches!(
            text(one, "citycode").as_str(),
            "010" | "021" | "022" | "023"
        )
    {
        city.clone_from(&state);
    }
    let area = text(one, "adcode");
    Parts {
        country: text(one, "country"),
        country_code: country_of(&area).to_owned(),
        state,
        city,
        district: text(one, "district"),
        quarter: text(one, "township"),
        street: text(house, street),
        number: text(house, number),
        postcode: String::new(),
        area,
    }
}

/// Which code of a country a number of a district belongs to.
fn country_of(area: &str) -> &'static str {
    match area.get(..2) {
        Some("71") => "TW",
        Some("81") => "HK",
        Some("82") => "MO",
        Some(two) if area.len() == 6 && two.bytes().all(|b| b.is_ascii_digit()) => "CN",
        _ => "",
    }
}

fn fit(level: &str) -> Fit {
    match level {
        "门牌号" | "单元号" | "兴趣点" | "公交站台、地铁站" | "公交站台" | "地铁站" => {
            Fit::House
        }
        "道路" | "道路交叉路口" => Fit::Street,
        "国家" | "省" | "市" | "区县" | "开发区" | "乡镇" | "村庄" | "热点商圈" => {
            Fit::Area
        }
        _ => Fit::Unsaid,
    }
}

fn path(value: &Value, ask: &Way) -> Option<Route> {
    let metres = number(value, "distance")?;
    let seconds = number(value, "cost/duration").or_else(|| number(value, "duration"))?;
    let leg = leg(metres, seconds)?;
    let mut path = Vec::new();
    if ask.path {
        for step in list(value, "steps") {
            for pair in text(step, "polyline").split(';').filter(|p| !p.is_empty()) {
                along(&mut path, point(pair)?);
            }
        }
    }
    let toll = match number(value, "cost/tolls") {
        Some(yuan) if ask.toll && ask.by == By::Drive => {
            let fen = (yuan * 100.0).round();
            if fen == 0.0 {
                Toll::Free
            } else if fen < 1e12 {
                let fen = fen as i64;
                Toll::Costs(
                    money(fen / 100, fen % 100 * 10_000_000, "CNY")
                        .into_iter()
                        .collect(),
                )
            } else {
                Toll::Unsaid
            }
        }
        _ => Toll::Unsaid,
    };
    Some(Route {
        metres: leg.metres,
        seconds: leg.seconds,
        legs: vec![leg],
        path,
        toll,
    })
}

/// `116.480881,39.989410`, moved to where GPS has it.
fn point(text: &str) -> Option<Point> {
    let (lon, lat) = text.split_once(',')?;
    let point = Point::new(lat.trim().parse().ok()?, lon.trim().parse().ok()?).ok()?;
    Some(from_gcj02(point))
}

/// The other way round.
fn written(point: Point, field: &'static str) -> Result<String, Error> {
    if !point.is_real() {
        return Err(Error::BadField(field));
    }
    let point = to_gcj02(point);
    Ok(format!("{},{}", degree(point.lon), degree(point.lat)))
}

fn in_china(text: &str) -> Result<(), Error> {
    country(text)?;
    if matches!(text, "" | "CN" | "HK" | "MO") {
        Ok(())
    } else {
        Err(Error::NotOffered("country"))
    }
}

fn in_chinese(language: &str) -> Result<(), Error> {
    token(language, 20, "language")?;
    if language.is_empty() || language == "zh" || language.starts_with("zh-") {
        Ok(())
    } else {
        Err(Error::NotOffered("language"))
    }
}

fn city(text: &str) -> Result<(), Error> {
    if text.is_empty() {
        return Ok(());
    }
    words(text, 50, "city")
}

fn at_once(leave: Leave) -> Result<(), Error> {
    match leave {
        Leave::Any | Leave::Now => Ok(()),
        Leave::At(_) => Err(Error::NotOffered("leave")),
    }
}
