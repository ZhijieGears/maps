# maps

Where an address is, what is near, how far it is by road, and in which order to go to many places, for programs written in Rust.

- **By itself**, without any provider: distances over the ground, what is nearest, the area around a point, the shifted positions of China (GCJ-02, BD-09), ways as short texts, and **the best tours** for a fleet: up to 2000 stops and 500 cars (of different kinds), with opening times, loads, working hours and prices.
- **With a provider** (features `amap`, `google`, `osm`), all with the same functions, the trait `Provider`: address to position and back, places by name or kind, suggestions while somebody types, a way along the roads with tolls, and a table of distances and times between many points. **Amap** (高德) knows China, **Google Maps** the world, and `osm` is **your own servers** with the data of OpenStreetMap, Nominatim and OSRM.

For every matter there are two functions: one makes the **request**, which you send; the other says what the **answer** means: done, refused, or not known. Nothing is sent from here: no network, file, clock, thread or random source is used, and nothing is kept between calls. The same input gives the same output. There is no `unsafe` code in this crate.

What it does **not** do: send, repeat or store anything; show a map; public transport, lorries (heights, weights), turn-by-turn instructions, traffic reports, positions from an IP address, weather, putting a GPS track onto roads, areas with arbitrary edges. Tours: a car goes once and does not come back to load again; there are no pairs of "fetch here, bring there" and no breaks.

**What was tried**: `osm` against real servers, Nominatim 5.3.3 and OSRM 26.11. `amap` and `google` were built by their published documents and **never tried with a real key**: try each function you use first.

```toml
[dependencies]
maps = { git = "https://github.com/ZhijieGears/maps", tag = "v0.1.1", features = ["google"] }
http = "1.6" # requests and answers, only with a provider
```

All positions are `Point { lat, lon }` in degrees of GPS (WGS 84), whatever the provider counts in; metres and seconds are whole numbers (`u32`), money is `Money { amount: i64, currency }` in the smallest unit. All types are `Clone` and `Debug`, which shows no key; what you fill in has a `Default`. `Error` is `Copy` and a `std::error::Error`.

## Tours

```rust
use maps::{Car, Error, Left, Leg, Point, Stop, Table, Unserved, Window, plan};

// Who is where: the depot first. The table says how far it is from each to each.
let places = [Point::new(52.5251, 13.3694)?, Point::new(52.5200, 13.4050)?, Point::new(52.4870, 13.4250)?, Point::new(52.5070, 13.3320)?];
let table = Table::guess(&places, 1.3, 25.0)?; // straight × 1.3 at 25 km/h; better: from a provider, see below
assert_eq!(table.get(0, 1), Some(Leg { metres: 3227, seconds: 465 }));

// Times are seconds from any moment you choose, here from midnight; those since 1970 will do, too.
let hours = |from: u32, to: u32| Window { from: from * 3600, to: to * 3600 };
let stops = [
    Stop { at: 1, stay: 600, load: vec![120], open: vec![hours(9, 12), hours(14, 17)], ..Stop::default() },
    Stop { at: 2, stay: 900, load: vec![300], ..Stop::default() },
    Stop { at: 3, stay: 300, load: vec![700], ..Stop::default() },
];
let van = Car { start: Some(0), end: Some(0), hours: hours(8, 16), room: vec![500], price: 4000, per_km: 30, per_hour: 2500, ..Car::default() };
let found = plan(&table, &stops, &[van.clone(), van], 0)?;

let tour = &found.tours[0];
let order: Vec<usize> = tour.visits.iter().map(|v| v.stop).collect();
assert_eq!((found.tours.len(), tour.car, order), (1, 0, vec![0, 1])); // one van does both; the numbers are those of `stops`
assert_eq!((tour.leave, tour.visits[0].arrive), (9 * 3600 - 465, 9 * 3600)); // it does not leave at 8 only to wait
assert_eq!(found.left, [Left { stop: 2, why: Unserved::Room }]); // 700 fit into no van
# Ok::<(), Error>(())
```

First as many stops as possible are served (by their `weight`), then it is made as cheap as possible: `price` for each car used, `per_km`, and `per_hour` on the road; waiting and working cost nothing. All in one unit, such as cents.

| `Stop` | | default |
|---|---|---|
| `at` | its row and column in the table; several stops may be at one place | 0 |
| `stay` | seconds it takes there | 0 |
| `open` | when the work may **begin**, both ends included; at most 20; who is early waits | always |
| `load` | how much of each kind, at most 4 kinds (grams, litres). The sum of a tour must fit: either all is delivered or all is fetched | nothing |
| `cars` | `Some(vec![0, 2])`: which may go there, such as those with a lift or the right skill. **`Some(vec![])` is nobody**, `None` is all | `None` |
| `weight` | how much it matters if not all can be served, 1 to 1,000,000 | 1 |

| `Car` | | default |
|---|---|---|
| `start`, `end` | its row and column in the table; `None` is wherever the first or last stop is | `None` |
| `hours` | leaves at `from` or later, is done at `to` or earlier | no limit |
| `room` | for each kind of load; a kind not given has no limit | no limit |
| `stops`, `metres` | how many (`usize`), how far (`u32`) at most | the greatest number: no limit |
| `price`, `per_km`, `per_hour` | what it costs | 0, 1, 0 |

`Plan { tours, left, cost }` → `Tour { car, leave, visits, done, metres, seconds }` → `Visit { stop, arrive, begin, leave }`. A car that is not needed has no tour. `cost` is an `f64`. `Left::why` is that of the car that comes closest, if it goes **only there**: `Cars` none may, `NoWay` no road in the table from its start or to its end, `Room` (or it may make no stop), `TooFar`, `TooLate` (closed, or working hours over), `Busy` (it could, but was needed elsewhere: more cars or time would help). Ask again for the pairs in `Table::unsure()` first: a stop is not served if the way there from the start of the car, or from there to its end, is missing.

**How good, how long.** Compared with the best plans ever published for 11 well-known problems of 100 to 1000 stops, those found with `tries` 0 cost 0.9 % more on average; these have cars that are all alike. If cars differ, the best is not known; against the best of many runs it was 0.3 % with 20 to 80 stops, and 3 % (8 % at worst, about one car too many) with 150 stops, 12 cars and opening hours, 2 % with `tries` 100,000. On one core of a laptop: 100 stops 0.3 s, 500 stops 1 s, 1000 stops 5 s, up to 11 s if a car has very many stops; memory: 20 MB, most of it the table. The time is that of your thread, so do not do it in a request somebody waits for. `tries` is how often to try, 20,000 + 200 for each stop if 0: twice as many take twice as long and mostly, not always, find something cheaper; 5000 are enough for a first look. PyVRP 0.14.1, a well-known solver, was 2.2 % off after the same 0.3 s with 100 to 300 stops, where this one was 1.1 % off.

## A provider

```rust
# #[cfg(all(feature = "amap", feature = "google", feature = "osm"))] {
use http::Response;
use maps::{Address, Answer, Error, Fit, Google, GoogleKeys, Pairs, Point, Provider, Why};

let google = Google::new(&GoogleKeys { key: "a-key".into() })?; // make it once and keep it; `Box<dyn Provider>` works, too

let ask = Address { text: "1600 Amphitheatre Parkway, Mountain View".into(), country: "US".into(), ..Address::default() };
let request = google.locate(&ask)?; // http::Request<Vec<u8>>: send it
assert_eq!(request.uri().host(), Some("geocode.googleapis.com"));
let answer = Response::new(br#"{"results":[{"placeId":"ChIJ1","location":{"latitude":37.4220,"longitude":-122.0841},
    "granularity":"ROOFTOP","formattedAddress":"1600 Amphitheatre Pkwy, Mountain View, CA 94043, USA","types":["street_address"]}]}"#.to_vec());
match google.located(&ask, &answer) {
    Answer::Done(places) => match places.first() {
        Some(place) if place.fit == Fit::House => assert_eq!(place.point, Point { lat: 37.4220, lon: -122.0841 }),
        Some(_) => { /* only the street or the town: let somebody look at it before a car goes there */ }
        None => { /* there is no such address: ask who wrote it */ }
    },
    Answer::Refused(Why::Limit | Why::Rights, _said) => { /* nothing works until somebody has looked at the account */ }
    Answer::Refused(_why, _said) => { /* the same question will be refused again */ }
    Answer::Unknown(_said) => { /* ask again a little later */ }
}

// The table for the tours. There may be many requests: send all, and give the answers in the same order.
let points: Vec<Point> = (0..60).map(|i| Point { lat: 52.5, lon: 13.0 + f64::from(i) / 100.0 }).collect();
let requests = google.table(&Pairs { from: points, ..Pairs::default() })?;
assert_eq!(requests.len(), 9); // 25 × 25 pairs each
// let Answer::Done(table) = google.tabled(&pairs, &answers) …; plan(&table, …)
# }
# Ok::<(), maps::Error>(())
```

| Asks | understands | gives |
|---|---|---|
| `locate(&Address)` | `located(&ask, &answer)` | `Vec<Place>`, the best first |
| `describe(point, language)` | `described(point, &answer)` | `Option<Place>`: the nearest address |
| `search(&Search)` | `searched(&ask, &answer)` | `Page { places, next }` |
| `suggest(&Typed)` | `suggested(&ask, &answer)` | `Vec<Hint>` |
| `look(id, language, session)` | `looked(&answer)` | `Place` |
| `route(&Way)`: **`Vec`** of requests | `routed(&ask, &answers)` | `Vec<Route>`, the best first, empty if there is no way |
| `table(&Pairs)`: **`Vec`** of requests | `tabled(&ask, &answers)` | `Table` |

An empty text in what you fill in means "not given". Give the same `ask` to both functions. Send the requests of one `route` or `table` side by side only as fast as your account allows; if one answer is `Unknown` or `Refused`, so is the whole: keep the good answers, send only the bad ones again, then put all together.

- **`Address`** `{ text, country, city, language }`: the whole address in one line. `country` is two capital letters; what is found in another country is dropped. `city` only for Amap.
- **`Search`** `{ text, kinds, near, within, country, city, language, page, phone }`: `kinds` in the provider's words (`restaurant` for Google, `050000` for Amap). `within` metres of `near`, 1 to 50,000; then the nearest come first. The next page: the same with `page: page.next`, until `next` is empty. `osm` gives the best known 40 first, not the nearest: ask for all pages, or for less `within`.
- **`Typed`** `{ text, near, country, city, language, session }`: ask at every few letters. For Google make a new `session` (up to 36 letters, digits, `-`) for each time somebody types, and give it to `look` when they choose: all that then costs one question.
- **`Place`** `{ id, name, address, parts, point, fit, kind, phone, closed, entrance, metres }`; `closed` is `Closed::No` (or not said), `ForNow`, `ForGood`; `parts` is `Parts { country, country_code, state, city, district, quarter, street, number, postcode, area }`. What the provider does not say is empty; a place without a position is left out.
- **`Fit`**: `House` this very house; `Between` reckoned from its neighbours; `Street` anywhere along it; `Area` the middle of a town or a postcode; `Unsaid`. All three give a street or a town when they do not know the house: **always look at it**, and with `describe` at `metres`, too: from the middle of the sea the answer may be a country far away.
- **`Way`** `{ stops, by, avoid, leave, path, toll, others }`: 2 to 500 stops in this order. `By`: `Drive` (default), `Scooter`, `Cycle`, `Walk`. `Avoid { tolls, motorways, ferries }`. `Leave`: `Any` (default), `Now` with the traffic of the moment, `At(jiff::Timestamp)`. `path: true` for all points, to draw it; `others: true` for more than one way, only with two stops.
- **`Route`** `{ metres, seconds, legs, path, toll }`: a `Leg { metres, seconds }` for each stop but the first. `Toll`: `Unsaid`, `Free`, `Costs(Vec<Money>)`, one sum for each currency, empty if only known that it costs.
- **`Pairs`** `{ from, to, by, avoid, leave }`: rows and columns, `to` empty for each to each. `Table::get(row, column)` is `None` for no way; pairs the provider failed at are also in `Table::unsure()`: ask again for these, or they are taken for "no way" in a plan. From your own numbers: `Table::new(rows, columns, |r, c| Some(Leg { .. }))`.

`Answer<T>`: `Done(T)`, `Refused(Why, Said)`, `Unknown(Said)`; `answer.map(f)` changes what is in it. `Why`: `NotFound` only from `looked`: the place is gone; `Elsewhere` no map of there; `Limit` nothing left of a day or of the money; `Rights` the key; `Invalid`; `Other`. `why.code()` never changes. `Said { code, text }` are the provider's words, for you, not for customers; the codes `damaged` and `too_large` are ours, for an answer nobody can read or over 16 MB.

### What each can do

`NotOffered("…")` with the name of the field tells you before anything is sent.

| | `amap` | `google` | `osm` |
|---|---|---|---|
| make it | `Amap::new(&AmapKeys { key, secret })`, `secret` empty if signing is off | `Google::new(&GoogleKeys { key })` | `Osm::new(&OsmServers { nominatim, drive, scooter, cycle, walk, reach, agent })` |
| where | China | the world | what you loaded |
| language | Chinese only | any | any with a name on the map |
| `suggest` | yes, with positions | yes, position by `look` | no |
| `kinds` | several | one with a text, up to 50 without | no: write the kind as text |
| `phone` | yes | yes, costs more | if it is on the map |
| `by` | all four | all four, where Google has them | those you gave a server for |
| `avoid` | by car, all three; `tolls` is only "fewer" | all three | what your profile of OSRM has as `excludable`, each combination by itself |
| `leave` | always the traffic of now, `At` never | all | `Any` |
| `toll` | yes | yes, costs more | no |
| requests for `route` | one for each leg | one for 27 stops | one for 100 stops |
| requests for `table` | one for each column and 100 rows; by car or on foot | one for 25 × 25 | one for 100 points |

- **Amap.** The key is in the address of each request: keep it out of your log. A table of 100 points is 100 requests, which the free account does not allow in a second. A way with more than two stops is that of each leg by itself.
- **Google.** Switch on the Geocoding API (it is version 4 here), the Places API (New) and the Routes API. Its terms allow you to store positions for 30 days only, place numbers (`id`) for ever, and to show what it says only on a Google map; read them. In mainland China its positions may be off by half a kilometre (GCJ-02): use Amap there. A used-up daily quota looks the same as too many questions at once: `Unknown`, `RESOURCE_EXHAUSTED`.
- **OSM.** The addresses are those of your servers, each empty if you have none, without `/route/v1`. To find places by kind ("restaurant"), import the phrases once: `nominatim special-phrases --import-from-wiki`. Set `reach` (such as 300 metres): OSRM moves every point to the nearest road, however far that is, and gives a way even from the middle of the sea; with `reach` such a point has none. The public server of Nominatim is no replacement for your own: read [its rules](https://operations.osmfoundation.org/policies/nominatim/). Whoever shows this data must name [OpenStreetMap](https://www.openstreetmap.org/copyright).

An address does not move: store what was found with the address, where the terms allow it, and ask only once. The same goes for a table of places you go to every day.

## Without a provider

```rust
use maps::{Area, Error, Point, from_gcj02, from_polyline, to_bd09, to_gcj02, to_polyline};

let (berlin, paris) = (Point::new(52.5200, 13.4050)?, Point::new(48.8566, 2.3522)?);
assert_eq!(berlin.metres_to(paris).round(), 879_699.0); // straight over the ground
assert_eq!(berlin.bearing_to(paris).round(), 247.0); // degrees from north over east

let shops = [paris, Point::new(52.4, 13.1)?, Point::new(53.55, 9.99)?];
let near = berlin.nearest(&shops, 2, 300_000.0); // the two nearest within 300 km
assert_eq!(near.iter().map(|n| n.0).collect::<Vec<_>>(), [1, 2]); // (number, metres)

// For a database: the square to look in first. Then `metres_to` for each found in it.
let area = Area::around(berlin, 5_000.0)?; // Area { south, west, north, east }
assert!(area.holds(Point::new(52.54, 13.42)?));

// Maps of China: Amap, Tencent and Google count in GCJ-02, Baidu in BD-09. Outside of China GCJ-02 is GPS;
// BD-09 is moved everywhere, so use it only for points in China.
let gps = Point::new(39.911_954, 116.377_817)?;
assert_eq!(gps.metres_to(to_gcj02(gps)).round(), 555.0);
assert!(from_gcj02(to_gcj02(gps)).metres_to(gps) < 0.01);
assert!(gps.metres_to(to_bd09(gps)) > 1000.0);

// Ways as Google and others write them, with 5 or 6 digits.
let way = [Point::new(38.5, -120.2)?, Point::new(40.7, -120.95)?];
assert_eq!(to_polyline(&way, 5)?, "_p~iF~ps|U_ulLnnqC");
assert_eq!(from_polyline("_p~iF~ps|U_ulLnnqC", 5)?, way);
# Ok::<(), Error>(())
```

`metres_to` is right to a hundred-thousandth, but for points nearly opposite each other on the globe, where it is to half a percent. An `Area` over the 180th degree has `west` greater than `east`: look for `lon >= west OR lon <= east` then. `Point::new` refuses what is not on the earth; a `Point { .. }` you made yourself is checked by whoever takes it (`BadField`), and `metres_to` gives NaN. GCJ-02 is applied inside rough borders of China (without Taiwan), which take in neighbours, too: Kathmandu, Bishkek and Chongjin are moved as if they were in China. Convert only what you know to be in China. `from_bd09` is the way back from `to_bd09`.

## Errors

From the functions that make something; what a provider says is an `Answer`.

| `Error` | `code()` | |
|---|---|---|
| `NotOffered(what)` | `not_offered` | the provider cannot do that |
| `BadKey(which)` | `bad_key` | a key or the address of a server cannot be right |
| `BadField(which)` | `bad_field` | something you gave cannot be so |
| `BadStop(number, which)`, `BadCar(number, which)` | `bad_stop`, `bad_car` | the same in a plan: which stop or car, counted from 0, and which field |
| `Damaged` | `damaged` | not a polyline |
| `TooLarge(what)` | `too_large` | over a limit: 2000 stops, 500 cars, 6,250,000 pairs in a table, a text that is too long |

Apache-2.0.
