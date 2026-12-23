//! The answers here are written after the documentation of Google.

use maps::{
    Address, Avoid, By, Closed, Error, Fit, Google, GoogleKeys, Leave, Leg, Money, Pairs, Point,
    Provider, Search, Toll, Typed, Way, Why, to_polyline,
};
use serde_json::json;

use crate::util::{answer, answer_with, body, done, refused, torture, unknown};

fn google() -> Google {
    Google::new(&GoogleKeys {
        key: "a-key".into(),
    })
    .unwrap()
}

fn at(lat: f64, lon: f64) -> Point {
    Point { lat, lon }
}

const GEO: &str = r#"{"results":[{"placeId":"ChIJF4Yf2Ry7j4AR__1AkytDyAE","location":{"latitude":37.4220003,"longitude":-122.0841277},"granularity":"ROOFTOP","formattedAddress":"1600 Amphitheatre Pkwy, Mountain View, CA 94043, USA","addressComponents":[{"longText":"1600","shortText":"1600","types":["street_number"]},{"longText":"Amphitheatre Parkway","shortText":"Amphitheatre Pkwy","types":["route"],"languageCode":"en"},{"longText":"Mountain View","shortText":"Mountain View","types":["locality","political"]},{"longText":"Santa Clara County","shortText":"Santa Clara County","types":["administrative_area_level_2","political"]},{"longText":"California","shortText":"CA","types":["administrative_area_level_1","political"]},{"longText":"United States","shortText":"US","types":["country","political"]},{"longText":"94043","shortText":"94043","types":["postal_code"]}],"types":["street_address"]}]}"#;
const PLACES: &str = r#"{"places":[{"id":"ChIJ1","types":["australian_restaurant","restaurant","food"],"primaryType":"australian_restaurant","formattedAddress":"367 Pitt St, Sydney NSW 2000, Australia","internationalPhoneNumber":"+61 2 0000 0000","location":{"latitude":-33.8758,"longitude":151.2076},"displayName":{"text":"Mountain","languageCode":"en"},"businessStatus":"OPERATIONAL","addressComponents":[{"longText":"Australia","shortText":"AU","types":["country"]}]},{"id":"ChIJ2","types":["restaurant"],"location":{"latitude":-33.8759,"longitude":151.2076},"displayName":{"text":"Gone"},"businessStatus":"CLOSED_PERMANENTLY"}],"nextPageToken":"AeCrKXsZWzNVbPzO-MRWPu52jWO_Xx8aKwOQ69"}"#;
const ROUTES: &str = r#"{"routes":[{"distanceMeters":2598,"duration":"561s","legs":[{"distanceMeters":2000,"duration":"400s"},{"distanceMeters":598,"duration":"160.6s"}],"polyline":{"encodedPolyline":"_p~iF~ps|U_ulLnnqC_mqNvxq`@"},"travelAdvisory":{"tollInfo":{"estimatedPrice":[{"currencyCode":"USD","units":"3","nanos":400000000},{"currencyCode":"JPY","units":"320"}]}}}]}"#;
const MATRIX: &str = r#"[{"originIndex":0,"destinationIndex":1,"status":{},"distanceMeters":822,"duration":"160s","condition":"ROUTE_EXISTS"},{"originIndex":1,"destinationIndex":0,"status":{},"condition":"ROUTE_NOT_FOUND"},{"status":{},"condition":"ROUTE_EXISTS"},{"originIndex":1,"destinationIndex":1,"status":{},"distanceMeters":0,"duration":"0s","condition":"ROUTE_EXISTS"}]"#;

fn header<'a>(request: &'a http::Request<Vec<u8>>, name: &str) -> &'a str {
    request.headers()[name].to_str().unwrap()
}

#[test]
fn keys_are_not_shown() {
    let keys = GoogleKeys {
        key: "a-key".into(),
    };
    assert_eq!(format!("{keys:?}"), "GoogleKeys { .. }");
    assert_eq!(format!("{:?}", google()), "Google");
    let request = google().describe(at(1.0, 2.0), "en").unwrap();
    assert_eq!(header(&request, "x-goog-api-key"), "a-key");
    assert!(!format!("{request:?}").contains("a-key"));
}

#[test]
fn addresses() {
    let ask = Address {
        text: "1600 Amphitheatre Parkway, Mountain View/CA".into(),
        country: "US".into(),
        language: "en".into(),
        ..Address::default()
    };
    let request = google().locate(&ask).unwrap();
    assert_eq!(
        request.uri(),
        "https://geocode.googleapis.com/v4/geocode/address/1600%20Amphitheatre%20Parkway%2C%20Mountain%20View%2FCA?languageCode=en&regionCode=US"
    );
    assert_eq!(
        (
            header(&request, "x-goog-api-key"),
            request.method().as_str()
        ),
        ("a-key", "GET")
    );
    assert!(header(&request, "x-goog-fieldmask").contains("results.granularity"));
    let found = done(google().located(&ask, &answer(GEO)));
    assert_eq!(
        (found[0].fit, found[0].point),
        (Fit::House, at(37.422_000_3, -122.084_127_7))
    );
    let parts = &found[0].parts;
    assert_eq!(
        (
            parts.number.as_str(),
            parts.street.as_str(),
            parts.city.as_str(),
            parts.state.as_str(),
            parts.country_code.as_str(),
            parts.postcode.as_str()
        ),
        (
            "1600",
            "Amphitheatre Parkway",
            "Mountain View",
            "California",
            "US",
            "94043"
        )
    );
    for (said, fit) in [
        ("RANGE_INTERPOLATED", Fit::Between),
        ("APPROXIMATE", Fit::Area),
        ("GEOMETRIC_CENTER", Fit::Area),
        ("NEW", Fit::Unsaid),
    ] {
        assert_eq!(
            done(google().located(&ask, &answer(GEO.replace("ROOFTOP", said))))[0].fit,
            fit
        );
    }
    let street = GEO
        .replace("ROOFTOP", "GEOMETRIC_CENTER")
        .replace("street_address", "route");
    assert_eq!(
        done(google().located(&ask, &answer(street)))[0].fit,
        Fit::Street
    );
    // Nothing found is an empty object; what lies in another country is dropped.
    assert_eq!(done(google().located(&ask, &answer("{}"))), []);
    let canada = Address {
        country: "CA".into(),
        ..ask.clone()
    };
    assert_eq!(done(google().located(&canada, &answer(GEO))), []);
    assert_eq!(
        google()
            .locate(&Address {
                city: "x".into(),
                ..ask
            })
            .unwrap_err(),
        Error::NotOffered("city")
    );
}

#[test]
fn what_is_there() {
    let here = at(37.422, -122.084);
    let request = google().describe(here, "").unwrap();
    assert_eq!(
        request.uri(),
        "https://geocode.googleapis.com/v4/geocode/location/37.422000,-122.084000"
    );
    let place = done(google().described(here, &answer(GEO))).unwrap();
    assert_eq!(place.metres.unwrap().round(), 11.0);
    assert_eq!(done(google().described(here, &answer("{}"))), None);
    assert_eq!(
        google().describe(at(91.0, 0.0), "").unwrap_err(),
        Error::BadField("point")
    );
}

#[test]
fn places() {
    let ask = Search {
        text: "vegetarian food".into(),
        near: Some(at(-33.8757, 151.2076)),
        within: 500,
        phone: true,
        language: "en".into(),
        ..Search::default()
    };
    let request = google().search(&ask).unwrap();
    assert_eq!(
        request.uri(),
        "https://places.googleapis.com/v1/places:searchText"
    );
    assert!(header(&request, "x-goog-fieldmask").contains("places.internationalPhoneNumber"));
    let sent = body(&request);
    assert_eq!(
        (
            &sent["textQuery"],
            &sent["pageSize"],
            &sent["rankPreference"],
            &sent["languageCode"]
        ),
        (
            &json!("vegetarian food"),
            &json!(20),
            &json!("DISTANCE"),
            &json!("en")
        )
    );
    assert!(
        sent["locationRestriction"]["rectangle"]["low"]["latitude"]
            .as_f64()
            .unwrap()
            < -33.8757
    );
    let page = done(google().searched(&ask, &answer(PLACES)));
    assert_eq!(page.next, "AeCrKXsZWzNVbPzO-MRWPu52jWO_Xx8aKwOQ69");
    let first = &page.places[0];
    assert_eq!(
        (
            first.name.as_str(),
            first.kind.as_str(),
            first.phone.as_str(),
            first.metres.unwrap().round()
        ),
        ("Mountain", "australian_restaurant", "+61 2 0000 0000", 11.0)
    );
    assert_eq!(
        (page.places[1].closed, first.closed),
        (Closed::ForGood, Closed::No)
    );
    let next = google()
        .search(&Search {
            page: page.next.clone(),
            ..ask.clone()
        })
        .unwrap();
    assert_eq!(body(&next)["pageToken"], json!(page.next));

    let near = Search {
        text: String::new(),
        kinds: vec!["bakery".into(), "cafe".into()],
        phone: false,
        ..ask.clone()
    };
    let request = google().search(&near).unwrap();
    assert_eq!(
        request.uri(),
        "https://places.googleapis.com/v1/places:searchNearby"
    );
    assert!(!header(&request, "x-goog-fieldmask").contains("Phone"));
    let sent = body(&request);
    assert_eq!(
        (
            &sent["includedTypes"],
            &sent["locationRestriction"]["circle"]["radius"]
        ),
        (&json!(["bakery", "cafe"]), &json!(500.0))
    );
    let bad = |ask: Search| google().search(&ask).unwrap_err();
    assert_eq!(
        bad(Search {
            near: None,
            within: 0,
            ..near.clone()
        }),
        Error::BadField("near")
    );
    assert_eq!(
        bad(Search {
            kinds: vec![],
            ..near.clone()
        }),
        Error::BadField("text")
    );
    assert_eq!(
        bad(Search {
            page: "x".into(),
            ..near.clone()
        }),
        Error::BadField("page")
    );
    assert_eq!(
        bad(Search {
            kinds: vec!["a".into(); 51],
            ..near.clone()
        }),
        Error::TooLarge("kinds")
    );
    assert_eq!(
        bad(Search {
            text: "x".into(),
            ..near
        }),
        Error::NotOffered("kinds")
    );

    let one = PLACES
        .split("\"places\":[")
        .nth(1)
        .unwrap()
        .split(",{\"id\":\"ChIJ2\"")
        .next()
        .unwrap();
    let request = google().look("ChIJ1", "de", "s-1").unwrap();
    assert_eq!(
        request.uri(),
        "https://places.googleapis.com/v1/places/ChIJ1?languageCode=de&sessionToken=s-1"
    );
    assert_eq!(done(google().looked(&answer(one))).name, "Mountain");
    assert_eq!(
        google().look("", "", "").unwrap_err(),
        Error::BadField("id")
    );
    assert_eq!(
        google().look("a/b", "", "").unwrap_err(),
        Error::BadField("id")
    );
}

#[test]
fn typing() {
    let ask = Typed {
        text: "Sicilian piz".into(),
        country: "US".into(),
        near: Some(at(37.77, -122.39)),
        session: "5b3c".into(),
        ..Typed::default()
    };
    let sent = body(&google().suggest(&ask).unwrap());
    assert_eq!(
        (
            &sent["input"],
            &sent["sessionToken"],
            &sent["includedRegionCodes"]
        ),
        (&json!("Sicilian piz"), &json!("5b3c"), &json!(["US"]))
    );
    let hints = done(google().suggested(&ask, &answer(r#"{"suggestions":[{"placePrediction":{"placeId":"ChIJ5","text":{"text":"Amoeba Music, Haight Street"},"structuredFormat":{"mainText":{"text":"Amoeba Music"},"secondaryText":{"text":"Haight Street"}}}},{"queryPrediction":{"text":{"text":"amoeba"}}}]}"#)));
    assert_eq!(
        (
            hints.len(),
            hints[0].id.as_str(),
            hints[0].name.as_str(),
            hints[0].note.as_str(),
            hints[0].point
        ),
        (1, "ChIJ5", "Amoeba Music", "Haight Street", None)
    );
}

#[test]
fn ways() {
    let stops = vec![at(38.5, -120.2), at(40.7, -120.95), at(43.252, -126.453)];
    let ask = Way {
        stops: stops.clone(),
        path: true,
        toll: true,
        ..Way::default()
    };
    let requests = google().route(&ask).unwrap();
    assert_eq!(
        requests[0].uri(),
        "https://routes.googleapis.com/directions/v2:computeRoutes"
    );
    let sent = body(&requests[0]);
    assert_eq!(
        sent["origin"],
        json!({"location": {"latLng": {"latitude": 38.5, "longitude": -120.2}}})
    );
    assert_eq!(
        (
            sent["intermediates"].as_array().unwrap().len(),
            &sent["travelMode"],
            &sent["routingPreference"],
            &sent["extraComputations"]
        ),
        (
            1,
            &json!("DRIVE"),
            &json!("TRAFFIC_UNAWARE"),
            &json!(["TOLLS"])
        )
    );
    let routes = done(google().routed(&ask, &[answer(ROUTES)]));
    assert_eq!(
        (routes[0].metres, routes[0].seconds, routes[0].path.clone()),
        (2598, 561, stops.clone())
    );
    assert_eq!(
        routes[0].legs,
        [
            Leg {
                metres: 2000,
                seconds: 400
            },
            Leg {
                metres: 598,
                seconds: 161
            }
        ]
    );
    let costs = [(340, "USD"), (320, "JPY")].map(|(amount, currency)| Money {
        amount,
        currency: currency.into(),
    });
    assert_eq!(routes[0].toll, Toll::Costs(costs.to_vec()));
    let bare = ROUTES
        .split(",\"travelAdvisory\"")
        .next()
        .unwrap()
        .to_owned()
        + "}]}";
    assert_eq!(
        done(google().routed(&ask, &[answer(&bare)]))[0].toll,
        Toll::Free
    );
    assert_eq!(
        done(google().routed(
            &Way {
                toll: false,
                ..ask.clone()
            },
            &[answer(&bare)]
        ))[0]
            .toll,
        Toll::Unsaid
    );
    assert_eq!(done(google().routed(&ask, &[answer("{}")])), []);
    assert_eq!(
        unknown(google().routed(
            &ask,
            &[answer(
                ROUTES.replace("598,\"duration\":\"160.6s\"", "\"x\"")
            )]
        )),
        "damaged"
    );

    let later = Way {
        by: By::Scooter,
        leave: Leave::At("2026-12-24T08:00:00Z".parse().unwrap()),
        avoid: Avoid {
            tolls: true,
            ..Avoid::default()
        },
        others: true,
        stops: stops[..2].to_vec(),
        ..Way::default()
    };
    let sent = body(&google().route(&later).unwrap()[0]);
    assert_eq!(
        (
            &sent["departureTime"],
            &sent["routingPreference"],
            &sent["travelMode"],
            &sent["computeAlternativeRoutes"]
        ),
        (
            &json!("2026-12-24T08:00:00Z"),
            &json!("TRAFFIC_AWARE"),
            &json!("TWO_WHEELER"),
            &json!(true)
        )
    );
    assert_eq!(sent["routeModifiers"]["avoidTolls"], json!(true));
    let walk = body(
        &google()
            .route(&Way {
                by: By::Walk,
                stops: stops.clone(),
                ..Way::default()
            })
            .unwrap()[0],
    );
    assert!(walk.get("routingPreference").is_none());
    // 60 stops are three requests.
    let many: Vec<Point> = (0..60).map(|i| at(f64::from(i) / 10.0, 1.0)).collect();
    let long = Way {
        stops: many.clone(),
        ..Way::default()
    };
    let counts: Vec<usize> = google()
        .route(&long)
        .unwrap()
        .iter()
        .map(|r| body(r)["intermediates"].as_array().unwrap().len() + 2)
        .collect();
    assert_eq!(counts, [27, 27, 8]);
    let timed = Way {
        leave: later.leave,
        ..long.clone()
    };
    assert_eq!(
        google().route(&timed).unwrap_err(),
        Error::NotOffered("leave")
    );
    let part = |legs: usize| {
        answer(json!({"routes": [{"distanceMeters": legs, "duration": "9s", "legs": vec![json!({"distanceMeters": 1, "duration": "1s"}); legs], "polyline": {"encodedPolyline": to_polyline(&many[..2], 5).unwrap()}}]}).to_string())
    };
    let routes = done(google().routed(&long, &[part(26), part(26), part(7)]));
    assert_eq!(
        (routes[0].metres, routes[0].seconds, routes[0].legs.len()),
        (59, 27, 59)
    );
}

#[test]
fn tables() {
    let ask = Pairs {
        from: vec![at(37.420_761, -122.081_356), at(37.403_184, -122.097_371)],
        to: vec![at(37.42, -122.086), at(37.38, -122.044)],
        ..Pairs::default()
    };
    let requests = google().table(&ask).unwrap();
    assert_eq!(
        requests[0].uri(),
        "https://routes.googleapis.com/distanceMatrix/v2:computeRouteMatrix"
    );
    let sent = body(&requests[0]);
    assert_eq!(
        sent["origins"][1]["waypoint"]["location"]["latLng"]["latitude"],
        json!(37.403_184)
    );
    let table = done(google().tabled(&ask, &[answer(MATRIX)]));
    assert_eq!(
        table.get(0, 1),
        Some(Leg {
            metres: 822,
            seconds: 160
        })
    );
    // One is said to be without a way; the first exists but has no length in the answer.
    assert_eq!(
        (table.get(1, 0), table.get(0, 0), table.unsure()),
        (None, None, &[(0, 0)][..])
    );
    assert_eq!(table.get(1, 1), Some(Leg::default()));
    let failed = MATRIX.replace(
        "\"status\":{},\"distanceMeters\":822",
        "\"status\":{\"code\":13},\"distanceMeters\":822",
    );
    assert_eq!(
        done(google().tabled(&ask, &[answer(failed)])).unsure(),
        [(0, 0), (0, 1)]
    );
    let many = Pairs {
        from: (0..60).map(|i| at(f64::from(i) / 10.0, 1.0)).collect(),
        ..Pairs::default()
    };
    let sizes: Vec<(usize, usize)> = google()
        .table(&many)
        .unwrap()
        .iter()
        .map(|r| {
            let sent = body(r);
            (
                sent["origins"].as_array().unwrap().len(),
                sent["destinations"].as_array().unwrap().len(),
            )
        })
        .collect();
    assert_eq!(
        (sizes.len(), sizes.iter().map(|(a, b)| a * b).sum::<usize>()),
        (9, 3600)
    );
    assert!(sizes.iter().all(|(a, b)| a * b <= 625));
}

#[test]
fn refusals() {
    let ask = Address {
        text: "x".into(),
        ..Address::default()
    };
    let say = |status: u16, code: &str, reason: &str| {
        answer_with(status, json!({"error": {"code": status, "message": "m", "status": code, "details": [{"reason": reason}]}}).to_string())
    };
    for (status, code, reason, why) in [
        (400, "INVALID_ARGUMENT", "API_KEY_INVALID", Why::Rights),
        (403, "PERMISSION_DENIED", "SERVICE_DISABLED", Why::Rights),
        (400, "INVALID_ARGUMENT", "", Why::Invalid),
        (404, "NOT_FOUND", "", Why::NotFound),
        (501, "UNIMPLEMENTED", "", Why::Other),
    ] {
        assert_eq!(
            refused(google().located(&ask, &say(status, code, reason))),
            (why, code.into())
        );
    }
    for (status, code) in [
        (429, "RESOURCE_EXHAUSTED"),
        (500, "INTERNAL"),
        (503, "UNAVAILABLE"),
        (504, "DEADLINE_EXCEEDED"),
    ] {
        assert_eq!(
            unknown(google().located(&ask, &say(status, code, ""))),
            code
        );
    }
    assert_eq!(
        unknown(google().located(&ask, &answer_with(502, "<html>"))),
        "502"
    );
    assert_eq!(
        unknown(google().located(&ask, &answer("<html>"))),
        "damaged"
    );
    // The table is a list, and so is its error.
    let pairs = Pairs {
        from: vec![at(1.0, 1.0), at(2.0, 2.0)],
        ..Pairs::default()
    };
    let listed = r#"[{"error":{"code":403,"message":"m","status":"PERMISSION_DENIED"}}]"#;
    assert_eq!(
        refused(google().tabled(&pairs, &[answer_with(403, listed)])).0,
        Why::Rights
    );
    for key in ["", "a b", "ü"] {
        assert_eq!(
            Google::new(&GoogleKeys { key: key.into() }).unwrap_err(),
            Error::BadKey("key")
        );
    }
    assert_eq!(format!("{:?}", google()), "Google");
}

#[test]
fn nothing_brings_it_down() {
    let way = Way {
        stops: vec![at(38.5, -120.2), at(40.7, -120.95)],
        path: true,
        toll: true,
        ..Way::default()
    };
    for whole in [GEO, PLACES, ROUTES, MATRIX] {
        torture(whole, &google(), &way);
    }
}

/// Only `{}` is "nothing there"; what a proxy or a broken line gives is not.
#[test]
fn nothing_is_not_anything() {
    let (address, words, typed) = (Address::default(), Search::default(), Typed::default());
    let way = Way {
        stops: vec![at(1.0, 1.0), at(2.0, 2.0)],
        ..Way::default()
    };
    for body in [
        "null",
        "[]",
        "5",
        "\"OK\"",
        r#"{"ok":true}"#,
        r#"{"results":{},"places":1,"routes":null,"suggestions":""}"#,
    ] {
        let one = &answer(body);
        assert_eq!(
            unknown(google().located(&address, one)),
            "damaged",
            "{body}"
        );
        assert_eq!(
            unknown(google().described(at(1.0, 1.0), one)),
            "damaged",
            "{body}"
        );
        assert_eq!(unknown(google().searched(&words, one)), "damaged", "{body}");
        assert_eq!(
            unknown(google().suggested(&typed, one)),
            "damaged",
            "{body}"
        );
        assert_eq!(
            unknown(google().routed(&way, &[answer(body)])),
            "damaged",
            "{body}"
        );
    }
    let none = &answer("{}");
    assert_eq!(done(google().located(&address, none)), []);
    assert_eq!(done(google().described(at(1.0, 1.0), none)), None);
    assert_eq!(done(google().searched(&words, none)).places, []);
    assert_eq!(done(google().suggested(&typed, none)), []);
    assert_eq!(done(google().routed(&way, &[answer("{}")])), []);

    // One place nobody knows where it is does not spoil the others.
    let some = PLACES.replacen(
        r#""location":{"latitude":-33.8758,"longitude":151.2076}"#,
        r#""location":{}"#,
        1,
    );
    assert_eq!(
        done(google().searched(&words, &answer(some))).places.len(),
        1
    );
    let shut = PLACES.replace("CLOSED_PERMANENTLY", "CLOSED_TEMPORARILY");
    assert_eq!(
        done(google().searched(&words, &answer(shut))).places[1].closed,
        Closed::ForNow
    );
}
