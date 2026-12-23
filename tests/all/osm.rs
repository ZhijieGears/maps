//! The answers here are real ones, of Nominatim 5.3.3 and OSRM 26.11 with the map of Monaco, shortened. Data © OpenStreetMap contributors, ODbL 1.0.

use maps::{
    Address, Avoid, By, Error, Fit, Leave, Leg, Osm, OsmServers, Pairs, Point, Provider, Search,
    Toll, Typed, Way, Why,
};

use crate::util::{answer, answer_with, done, refused, torture, unknown};

fn osm() -> Osm {
    Osm::new(&OsmServers {
        nominatim: "http://127.0.0.1:8080/".into(),
        drive: "http://127.0.0.1:5000".into(),
        cycle: "https://bikes.example/osrm/".into(),
        reach: 300,
        ..OsmServers::default()
    })
    .unwrap()
}

fn at(lat: f64, lon: f64) -> Point {
    Point { lat, lon }
}

const SHOP: &str = r#"{"place_id":101254,"osm_type":"node","osm_id":7778320964,"lat":"43.7383976","lon":"7.4277289","category":"shop","type":"clothes","place_rank":30,"addresstype":"shop","name":"Miu Miu","display_name":"Miu Miu, 21, Avenue de Monte-Carlo, Monte-Carlo, Monaco, 98000, Monaco","address":{"shop":"Miu Miu","house_number":"21","road":"Avenue de Monte-Carlo","suburb":"Monte-Carlo","ISO3166-2-lvl10":"MC-MC","city":"Monaco","postcode":"98000","country":"Monaco","country_code":"mc"},"extratags":{"contact:phone":"+377 00 00 00 00"},"boundingbox":["43.7383476","43.7384476","7.4276789","7.4277789"]}"#;
const STREET: &str = r#"{"place_id":101916,"osm_type":"way","osm_id":8352246,"lat":"43.7356517","lon":"7.4198399","category":"highway","type":"secondary","place_rank":26,"name":"Rue Grimaldi","display_name":"Rue Grimaldi, La Condamine, Monaco, 98020, Monaco","address":{"road":"Rue Grimaldi","suburb":"La Condamine","city":"Monaco","postcode":"98020","country":"Monaco","country_code":"mc"}}"#;
const ROUTE: &str = r#"{"code":"Ok","routes":[{"legs":[{"steps":[],"weight":164.8,"summary":"","duration":164.8,"distance":1722.8},{"steps":[],"weight":92.9,"summary":"","duration":92.9,"distance":953.8}],"weight_name":"routability","geometry":"_h|iGgchl@eAqFo@gIb@lNRpNZlCEVSH{@m@z@iA^BDc@OQQDU_@kCmHUJDj@sApGYBuAm@]@kBj@a@v@uBDgAe@eBcB[q@e@eC}BcDsAiBc@Q_@Ri@tAsA^k@h@a@Ks@kALaAP@^[Zm@JeA_@{MMcAu@aBOiAFyAp@uDhBz@k@bD","weight":257.7,"duration":257.7,"distance":2676.6}],"waypoints":[{"location":[7.419557,43.731357],"name":"Tunnel Rocher Palais","distance":30.79158355},{"location":[7.419509,43.736794],"name":"Boulevard Rainier III","distance":0.9850374491},{"location":[7.424532,43.738293],"name":"Avenue de l'Hermitage","distance":13.09030081}]}"#;
const TABLE: &str = r#"{"code":"Ok","distances":[[0,1722.8,1567.3],[1826.4,0,2299.5],[1080.8,2438.8,0]],"destinations":[{"distance":30.79158355,"name":"Tunnel Rocher Palais","location":[7.419557,43.731357]},{"distance":0.9850374491,"name":"Boulevard Rainier III","location":[7.419509,43.736794]},{"distance":20105.55216,"name":"Quai Jean-Charles Rey","location":[7.423642,43.72791]}],"durations":[[0,164.8,321.3],[159.6,0,364.1],[216.2,361.7,0]],"sources":[{"distance":30.79158355,"name":"Tunnel Rocher Palais","location":[7.419557,43.731357]},{"distance":0.9850374491,"name":"Boulevard Rainier III","location":[7.419509,43.736794]},{"distance":20105.55216,"name":"Quai Jean-Charles Rey","location":[7.423642,43.72791]}]}"#;

fn three() -> Vec<Point> {
    vec![
        at(43.7311, 7.4197),
        at(43.7368, 7.4195),
        at(43.7384, 7.4246),
    ]
}

#[test]
fn addresses() {
    let ask = Address {
        text: "20 rue Grimaldi, Monaco".into(),
        country: "MC".into(),
        language: "fr".into(),
        ..Address::default()
    };
    let request = osm().locate(&ask).unwrap();
    assert_eq!(
        request.uri(),
        "http://127.0.0.1:8080/search?q=20%20rue%20Grimaldi%2C%20Monaco&countrycodes=mc&limit=10&format=jsonv2&addressdetails=1&accept-language=fr"
    );
    assert_eq!(
        request.headers()["user-agent"],
        concat!("maps/", env!("CARGO_PKG_VERSION"))
    );
    let found = done(osm().located(&ask, &answer(format!("[{STREET},{SHOP}]"))));
    // The house is not on the map: only its street.
    assert_eq!(
        (found[0].fit, found[0].id.as_str(), found[0].point),
        (Fit::Street, "W8352246", at(43.735_651_7, 7.419_839_9))
    );
    assert_eq!(
        (
            found[0].parts.city.as_str(),
            found[0].parts.country_code.as_str()
        ),
        ("Monaco", "MC")
    );
    assert_eq!(
        (
            found[1].fit,
            found[1].parts.number.as_str(),
            found[1].kind.as_str()
        ),
        (Fit::House, "21", "shop=clothes")
    );
    assert_eq!(done(osm().located(&ask, &answer("[]"))), []);
    let elsewhere = Address {
        country: "FR".into(),
        ..ask.clone()
    };
    assert_eq!(
        done(osm().located(&elsewhere, &answer(format!("[{STREET}]")))),
        []
    );
    let between = STREET
        .replace("highway", "place")
        .replace("secondary", "house")
        .replace("26", "30");
    assert_eq!(
        done(osm().located(&ask, &answer(format!("[{between}]"))))[0].fit,
        Fit::Between
    );
    let town = STREET.replace(":26", ":16");
    assert_eq!(
        done(osm().located(&ask, &answer(format!("[{town}]"))))[0].fit,
        Fit::Area
    );
}

#[test]
fn what_is_there() {
    let here = at(43.7384, 7.4277);
    let request = osm().describe(here, "").unwrap();
    assert_eq!(
        request.uri(),
        "http://127.0.0.1:8080/reverse?lat=43.738400&lon=7.427700&layer=address&format=jsonv2&addressdetails=1"
    );
    let place = done(osm().described(here, &answer(SHOP))).unwrap();
    assert_eq!(
        (place.name.as_str(), place.metres.unwrap().round()),
        ("Miu Miu", 2.0)
    );
    assert_eq!(
        done(osm().described(here, &answer(r#"{"error":"Unable to geocode"}"#))),
        None
    );
}

#[test]
fn places() {
    let ask = Search {
        text: "Miu Miu".into(),
        near: Some(at(43.7384, 7.4246)),
        within: 500,
        phone: true,
        ..Search::default()
    };
    let request = osm().search(&ask).unwrap();
    assert_eq!(
        request.uri(),
        "http://127.0.0.1:8080/search?q=Miu%20Miu&limit=40&extratags=1&viewbox=7.418341%2C43.733878%2C7.430859%2C43.742922&bounded=1&format=jsonv2&addressdetails=1"
    );
    let page = done(osm().searched(&ask, &answer(format!("[{STREET},{SHOP}]"))));
    // The nearest first; the street is 490 metres away.
    assert_eq!(
        page.places
            .iter()
            .map(|p| p.metres.unwrap().round())
            .collect::<Vec<_>>(),
        [252.0, 490.0]
    );
    assert_eq!(
        (page.places[0].phone.as_str(), page.next.as_str()),
        ("+377 00 00 00 00", "")
    );
    let closer = Search {
        within: 300,
        ..ask.clone()
    };
    assert_eq!(
        done(osm().searched(&closer, &answer(format!("[{STREET},{SHOP}]"))))
            .places
            .len(),
        1
    );
    // The box is cut at the 180th degree.
    let edge = Search {
        near: Some(at(0.0, 179.999)),
        ..ask.clone()
    };
    assert!(
        osm()
            .search(&edge)
            .unwrap()
            .uri()
            .to_string()
            .contains("%2C180.000000%2C")
    );

    assert_eq!(
        osm().look("N7778320964", "", "").unwrap().uri(),
        "http://127.0.0.1:8080/lookup?osm_ids=N7778320964&extratags=1&format=jsonv2&addressdetails=1"
    );
    assert_eq!(
        done(osm().looked(&answer(format!("[{SHOP}]")))).name,
        "Miu Miu"
    );
    assert_eq!(refused(osm().looked(&answer("[]"))).0, Why::NotFound);
    for bad in ["", "N", "X1", "N1,N2", "N12345678901234567890"] {
        assert_eq!(osm().look(bad, "", "").unwrap_err(), Error::BadField("id"));
    }
    assert_eq!(
        osm().suggest(&Typed::default()).unwrap_err(),
        Error::NotOffered("suggest")
    );
    assert_eq!(
        osm()
            .search(&Search {
                kinds: vec!["a".into()],
                ..ask
            })
            .unwrap_err(),
        Error::NotOffered("kinds")
    );
}

#[test]
fn ways() {
    let ask = Way {
        stops: three(),
        path: true,
        ..Way::default()
    };
    let requests = osm().route(&ask).unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].uri(),
        "http://127.0.0.1:5000/route/v1/driving/7.419700,43.731100;7.419500,43.736800;7.424600,43.738400?overview=simplified&alternatives=false&continue_straight=false"
    );
    let routes = done(osm().routed(&ask, &[answer(ROUTE)]));
    assert_eq!(
        (routes.len(), routes[0].metres, routes[0].seconds),
        (1, 2677, 258)
    );
    assert_eq!(
        routes[0].legs,
        [
            Leg {
                metres: 1723,
                seconds: 165
            },
            Leg {
                metres: 954,
                seconds: 93
            }
        ]
    );
    assert_eq!(
        (routes[0].path.first(), routes[0].path.last()),
        (Some(&at(43.73136, 7.41956)), Some(&at(43.73829, 7.42453)))
    );
    assert_eq!(routes[0].toll, Toll::Unsaid);
    // A stop far from any road, as at sea: OSRM would go to the nearest one, 20 km away.
    let sea = ROUTE.replace("13.09030081", "20105.5");
    assert_eq!(done(osm().routed(&ask, &[answer(&sea)])), []);
    let any = Osm::new(&OsmServers {
        drive: "http://a".into(),
        ..OsmServers::default()
    })
    .unwrap();
    assert_eq!(done(any.routed(&ask, &[answer(&sea)])).len(), 1);
    // No way at all.
    let none = r#"{"message":"Impossible route between points","code":"NoRoute"}"#;
    assert_eq!(done(osm().routed(&ask, &[answer_with(400, none)])), []);
    // An answer to other stops.
    assert_eq!(
        unknown(osm().routed(
            &Way {
                stops: three()[..2].to_vec(),
                ..ask.clone()
            },
            &[answer(ROUTE)]
        )),
        "damaged"
    );
    assert_eq!(unknown(osm().routed(&ask, &[])), "damaged");

    let shy = Way {
        avoid: Avoid {
            motorways: true,
            ferries: true,
            ..Avoid::default()
        },
        ..ask.clone()
    };
    assert!(
        osm().route(&shy).unwrap()[0]
            .uri()
            .query()
            .unwrap()
            .contains("&exclude=motorway%2Cferry&")
    );
    let bikes = Way {
        by: By::Cycle,
        ..ask.clone()
    };
    assert!(
        osm().route(&bikes).unwrap()[0]
            .uri()
            .to_string()
            .starts_with("https://bikes.example/osrm/route/v1/cycling/7.")
    );
    assert_eq!(
        osm()
            .route(&Way {
                by: By::Walk,
                ..ask.clone()
            })
            .unwrap_err(),
        Error::NotOffered("by")
    );
    assert_eq!(
        osm()
            .route(&Way {
                leave: Leave::Now,
                ..ask.clone()
            })
            .unwrap_err(),
        Error::NotOffered("leave")
    );
    // 150 stops are two requests with one stop in common.
    let many = Way {
        stops: (0..150)
            .map(|i| at(43.7 + f64::from(i) / 1e4, 7.4))
            .collect(),
        ..Way::default()
    };
    let requests = osm().route(&many).unwrap();
    let stops = |i: usize| requests[i].uri().path().matches(';').count() + 1;
    assert_eq!((requests.len(), stops(0), stops(1)), (2, 100, 51));
    assert!(
        requests[1]
            .uri()
            .path()
            .starts_with("/route/v1/driving/7.400000,43.709900;")
    );
}

#[test]
fn tables() {
    let ask = Pairs {
        from: vec![at(43.7311, 7.4197), at(43.7368, 7.4195), at(43.6, 7.6)],
        ..Pairs::default()
    };
    let requests = osm().table(&ask).unwrap();
    assert_eq!(
        requests[0].uri(),
        "http://127.0.0.1:5000/table/v1/driving/7.419700,43.731100;7.419500,43.736800;7.600000,43.600000?annotations=duration%2Cdistance"
    );
    let table = done(osm().tabled(&ask, &[answer(TABLE)]));
    assert_eq!(
        table.get(0, 1),
        Some(Leg {
            metres: 1723,
            seconds: 165
        })
    );
    assert_eq!(
        table.get(1, 0),
        Some(Leg {
            metres: 1826,
            seconds: 160
        })
    );
    // The one at sea has no ways, but to itself.
    assert_eq!(
        (table.get(0, 2), table.get(2, 1), table.get(2, 2)),
        (None, None, Some(Leg::default()))
    );
    assert!(table.unsure().is_empty());
    let holes = TABLE
        .replace("[0,1722.8,", "[0,null,")
        .replace("[159.6,", "[null,");
    let table = done(osm().tabled(&ask, &[answer(holes)]));
    assert_eq!((table.get(0, 1), table.get(1, 0)), (None, None));
    assert_eq!(
        unknown(osm().tabled(&ask, &[answer(r#"{"code":"Ok"}"#)])),
        "damaged"
    );

    let other = Pairs {
        to: vec![at(43.7384, 7.4246)],
        ..ask.clone()
    };
    assert!(
        osm().table(&other).unwrap()[0]
            .uri()
            .query()
            .unwrap()
            .ends_with("&sources=0%3B1%3B2&destinations=3")
    );
    // Every pair is asked for once, never with more than a hundred points.
    for (rows, columns) in [(130, 0), (1, 250), (250, 3), (120, 60), (49, 51), (100, 1)] {
        let points = |n: usize| {
            (0..n)
                .map(|i| at(i as f64 / 1000.0, 1.0 + n as f64 / 1000.0))
                .collect::<Vec<_>>()
        };
        let ask = Pairs {
            from: points(rows),
            to: points(columns),
            ..Pairs::default()
        };
        let mut all = 0;
        for request in osm().table(&ask).unwrap() {
            let points = request.uri().path().matches(';').count() + 1;
            assert!(points <= 100, "{rows} {columns}");
            let count = |name| {
                request
                    .uri()
                    .query()
                    .unwrap()
                    .split('&')
                    .find_map(|f| f.strip_prefix(name))
                    .map_or(points, |f: &str| f.matches("%3B").count() + 1)
            };
            all += count("sources=") * count("destinations=");
        }
        assert_eq!(all, rows * if columns == 0 { rows } else { columns });
    }
}

#[test]
fn refusals() {
    let ask = Address {
        text: "x".into(),
        ..Address::default()
    };
    let to = |status, body: &str| osm().located(&ask, &answer_with(status, body));
    assert_eq!(
        refused(to(
            400,
            r#"{"error":{"code":400,"message":"Nothing to search for."}}"#
        )),
        (Why::Invalid, "400".into())
    );
    assert_eq!(refused(to(403, "<html>")), (Why::Rights, "403".into()));
    for status in [429, 500, 502, 503, 504] {
        assert_eq!(unknown(to(status, "")), status.to_string());
    }
    assert_eq!(unknown(to(200, "<html>")), "damaged");
    let way = Way {
        stops: three(),
        ..Way::default()
    };
    let said = r#"{"message":"Exclude flag combination is not supported.","code":"InvalidValue"}"#;
    assert_eq!(
        refused(osm().routed(&way, &[answer_with(400, said)])),
        (Why::Invalid, "InvalidValue".into())
    );
    let new = |servers: OsmServers| Osm::new(&servers).unwrap_err();
    assert_eq!(
        new(OsmServers {
            nominatim: "nominatim:80".into(),
            ..OsmServers::default()
        }),
        Error::BadKey("nominatim")
    );
    assert_eq!(
        new(OsmServers {
            drive: "http://a b".into(),
            ..OsmServers::default()
        }),
        Error::BadKey("drive")
    );
    assert_eq!(
        new(OsmServers {
            agent: "a\nb".into(),
            ..OsmServers::default()
        }),
        Error::BadKey("agent")
    );
    let empty = Osm::new(&OsmServers::default()).unwrap();
    assert_eq!(
        empty.locate(&ask).unwrap_err(),
        Error::NotOffered("nominatim")
    );
}

#[test]
fn nothing_brings_it_down() {
    let way = Way {
        stops: three(),
        path: true,
        ..Way::default()
    };
    for whole in [SHOP, &format!("[{STREET}]"), ROUTE, TABLE] {
        torture(whole, &osm(), &way);
    }
}

#[test]
fn page_after_page() {
    let ask = Search {
        text: "restaurant".into(),
        ..Search::default()
    };
    let some = |from: usize, count: usize| {
        let one = |i: usize| SHOP.replace("101254", &(from + i).to_string());
        answer(format!(
            "[{}]",
            (0..count).map(one).collect::<Vec<_>>().join(",")
        ))
    };
    let first = done(osm().searched(&ask, &some(100, 40)));
    assert!(first.next.starts_with("100,101,") && first.next.ends_with(",139"));
    let second = Search {
        page: first.next.clone(),
        ..ask.clone()
    };
    let request = osm().search(&second).unwrap();
    assert!(
        request
            .uri()
            .to_string()
            .contains("&exclude_place_ids=100%2C101%2C")
    );
    let next = done(osm().searched(&second, &some(140, 40))).next;
    assert!(next.starts_with("100,") && next.ends_with(",178,179"));
    assert_eq!(done(osm().searched(&second, &some(140, 39))).next, "");
    let wrong = Search {
        page: "1;2".into(),
        ..ask
    };
    assert_eq!(osm().search(&wrong).unwrap_err(), Error::BadField("page"));
}

/// OSRM always says "Ok" or why not.
#[test]
fn nothing_is_not_anything() {
    let way = Way {
        stops: three(),
        ..Way::default()
    };
    for body in [
        "null",
        "[]",
        "5",
        "{}",
        r#"{"ok":true}"#,
        r#"{"code":"Ok","routes":[]}"#,
    ] {
        assert_eq!(
            unknown(osm().routed(&way, &[answer(body)])),
            "damaged",
            "{body}"
        );
    }
    let nowhere = SHOP.replace("43.7383976", "");
    let found = osm().located(
        &Address::default(),
        &answer(format!("[{nowhere},{STREET}]")),
    );
    assert_eq!(done(found).len(), 1);
}
