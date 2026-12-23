//! The answers here are written after the documentation of Amap; its own examples are where they are said to be.

use maps::{
    Address, Amap, AmapKeys, Avoid, By, Error, Fit, Leave, Leg, Money, Pairs, Point, Provider,
    Search, Toll, Typed, Way, Why, to_gcj02,
};

use crate::util::{answer, answer_with, done, refused, torture, unknown};

fn amap() -> Amap {
    Amap::new(&AmapKeys {
        key: "0123456789abcdef".into(),
        secret: String::new(),
    })
    .unwrap()
}

fn at(lat: f64, lon: f64) -> Point {
    Point { lat, lon }
}

/// Where GPS has a point that Amap has at these degrees.
fn gps(lat: f64, lon: f64) -> Point {
    maps::from_gcj02(at(lat, lon))
}

const GEO: &str = r#"{"status":"1","info":"OK","infocode":"10000","count":"1","geocodes":[{"formatted_address":"北京市朝阳区阜通东大街6号","country":"中国","province":"北京市","citycode":"010","city":"北京市","district":"朝阳区","township":[],"neighborhood":{"name":[],"type":[]},"building":{"name":[],"type":[]},"adcode":"110105","street":"阜通东大街","number":"6号","location":"116.480881,39.989410","level":"门牌号"}]}"#;
const REGEO: &str = r#"{"status":"1","regeocode":{"addressComponent":{"city":[],"province":"北京市","adcode":"110105","district":"朝阳区","towncode":"110105026000","streetNumber":{"number":"6号","location":"116.482005,39.990056","direction":"东南","distance":"63.2126","street":"阜通东大街"},"country":"中国","township":"望京街道","businessAreas":[[]],"building":{"name":"方恒国际中心B座","type":"商务住宅;楼宇;商务写字楼"},"neighborhood":{"name":"方恒国际中心","type":"商务住宅;楼宇;商住两用楼宇"},"citycode":"010"},"formatted_address":"北京市朝阳区望京街道方恒国际中心B座"},"info":"OK","infocode":"10000"}"#;
const POIS: &str = r#"{"count":"2","infocode":"10000","pois":[{"parent":"","address":"颐和园路5号","distance":"","pcode":"110000","adcode":"110108","pname":"北京市","cityname":"北京市","type":"科教文化服务;学校;高等院校","typecode":"141201","adname":"海淀区","citycode":"010","name":"北京大学","location":"116.310905,39.992806","id":"B000A816R6","business":{"tel":"010-62752114"},"navi":{"entr_location":"116.310918,39.991926"}},{"parent":"","address":[],"adcode":"810001","pname":"香港特别行政区","cityname":"","adname":"中西区","type":"","name":"中环","location":"114.158,22.281","id":"B0FFF"}],"status":"1","info":"OK"}"#;
const DRIVE: &str = r#"{"status":"1","info":"OK","infocode":"10000","count":"2","route":{"origin":"116.434307,39.90909","destination":"116.434446,39.90816","taxi_cost":"14","paths":[{"distance":"1033","restriction":"0","cost":{"duration":"273","tolls":"5.5","toll_distance":"300","traffic_lights":"2"},"steps":[{"instruction":"向东","step_distance":"40","polyline":"116.434312,39.909053;116.43425,39.909053"},{"step_distance":"900","polyline":"116.43425,39.909053;116.434446,39.90816"}]},{"distance":"2000","cost":{"duration":"400","tolls":"0"},"steps":[]}]}}"#;
const DISTANCE: &str = r#"{"status":"1","info":"OK","infocode":"10000","results":[{"origin_id":"1","dest_id":"1","distance":"261278","duration":"14280"},{"origin_id":"2","dest_id":"1","distance":"0","duration":"0","info":"NO_ROADS","code":"1"},{"origin_id":"3","dest_id":"1","info":"未知错误"}]}"#;

#[test]
fn keys_are_not_shown() {
    let keys = AmapKeys {
        key: "0123456789abcdef".into(),
        secret: "fedcba9876543210".into(),
    };
    assert_eq!(format!("{keys:?}"), "AmapKeys { .. }");
    assert_eq!(format!("{:?}", amap()), "Amap");
}

fn query(uri: &http::Uri) -> Vec<&str> {
    uri.query().unwrap().split('&').collect()
}

#[test]
fn addresses() {
    let ask = Address {
        text: "北京市朝阳区阜通东大街6号".into(),
        city: "北京".into(),
        country: "CN".into(),
        ..Address::default()
    };
    let request = amap().locate(&ask).unwrap();
    assert_eq!(
        request.uri(),
        "https://restapi.amap.com/v3/geocode/geo?address=%E5%8C%97%E4%BA%AC%E5%B8%82%E6%9C%9D%E9%98%B3%E5%8C%BA%E9%98%9C%E9%80%9A%E4%B8%9C%E5%A4%A7%E8%A1%976%E5%8F%B7&city=%E5%8C%97%E4%BA%AC&key=0123456789abcdef"
    );
    let found = done(amap().located(&ask, &answer(GEO)));
    assert_eq!((found.len(), found[0].fit), (1, Fit::House));
    // Moved back to where GPS has it, half a kilometre away.
    assert_eq!(found[0].point, gps(39.98941, 116.480881));
    assert!((400.0..700.0).contains(&found[0].point.metres_to(at(39.98941, 116.480881))));
    let parts = &found[0].parts;
    assert_eq!(
        (
            parts.country_code.as_str(),
            parts.city.as_str(),
            parts.street.as_str(),
            parts.number.as_str(),
            parts.quarter.as_str()
        ),
        ("CN", "北京市", "阜通东大街", "6号", "")
    );
    let town = done(amap().located(&ask, &answer(GEO.replace("门牌号", "区县"))));
    assert_eq!(town[0].fit, Fit::Area);
    let hong_kong = GEO.replace("110105", "810001");
    assert_eq!(done(amap().located(&ask, &answer(hong_kong))), []);
    assert_eq!(
        done(amap().located(&ask, &answer(r#"{"status":"1","count":"0","geocodes":[]}"#))),
        []
    );
    assert_eq!(
        amap()
            .locate(&Address {
                country: "DE".into(),
                ..ask.clone()
            })
            .unwrap_err(),
        Error::NotOffered("country")
    );
    assert_eq!(
        amap()
            .locate(&Address {
                language: "en".into(),
                ..ask
            })
            .unwrap_err(),
        Error::NotOffered("language")
    );
}

#[test]
fn signed() {
    // The order is that of the names, the secret goes behind: the same as `printf '…' | md5sum`.
    let keys = AmapKeys {
        key: "8bbbbb".into(),
        secret: "bbbbb".into(),
    };
    let request = Amap::new(&keys)
        .unwrap()
        .locate(&Address {
            text: "a+b".into(),
            city: "010".into(),
            ..Address::default()
        })
        .unwrap();
    assert_eq!(
        query(request.uri()),
        [
            "address=a%2Bb",
            "city=010",
            "key=8bbbbb",
            "sig=9db05ade681c07de46b8d9d99bf74b4e"
        ]
    );
}

#[test]
fn what_is_there() {
    let here = gps(39.98941, 116.480881);
    let request = amap().describe(here, "zh-CN").unwrap();
    assert_eq!(
        query(request.uri()),
        ["key=0123456789abcdef", "location=116.480881%2C39.989410"]
    );
    let place = done(amap().described(here, &answer(REGEO))).unwrap();
    // It gives no city for Beijing.
    assert_eq!(
        (
            place.parts.city.as_str(),
            place.parts.quarter.as_str(),
            place.name.as_str()
        ),
        ("北京市", "望京街道", "方恒国际中心B座")
    );
    assert_eq!(
        (place.fit, place.metres.unwrap().round()),
        (Fit::House, 120.0)
    );
    let sea = r#"{"status":"1","regeocode":{"addressComponent":{"city":[],"seaArea":"渤海"},"formatted_address":[]},"info":"OK","infocode":"10000"}"#;
    assert_eq!(done(amap().described(here, &answer(sea))), None);
}

#[test]
fn places() {
    let ask = Search {
        text: "大学".into(),
        kinds: vec!["141201".into(), "141200".into()],
        near: Some(gps(39.99, 116.31)),
        within: 2000,
        phone: true,
        ..Search::default()
    };
    let request = amap().search(&ask).unwrap();
    assert_eq!(request.uri().path(), "/v5/place/around");
    assert_eq!(
        query(request.uri()),
        [
            "key=0123456789abcdef",
            "keywords=%E5%A4%A7%E5%AD%A6",
            "location=116.310000%2C39.990000",
            "page_num=1",
            "page_size=25",
            "radius=2000",
            "show_fields=business%2Cnavi",
            "sortrule=distance",
            "types=141201%7C141200"
        ]
    );
    let page = done(amap().searched(&ask, &answer(POIS)));
    // The one in Hong Kong is too far.
    assert_eq!((page.places.len(), page.next.as_str()), (1, ""));
    let place = &page.places[0];
    assert_eq!(
        (
            place.id.as_str(),
            place.address.as_str(),
            place.phone.as_str()
        ),
        ("B000A816R6", "北京市海淀区颐和园路5号", "010-62752114")
    );
    assert_eq!(place.entrance, Some(gps(39.991926, 116.310918)));
    assert_eq!(place.metres.unwrap().round(), 321.0);

    let ask = Search {
        text: "大学".into(),
        city: "北京市".into(),
        page: "3".into(),
        ..Search::default()
    };
    let request = amap().search(&ask).unwrap();
    assert_eq!(request.uri().path(), "/v5/place/text");
    assert_eq!(
        query(request.uri()),
        [
            "city_limit=true",
            "key=0123456789abcdef",
            "keywords=%E5%A4%A7%E5%AD%A6",
            "page_num=3",
            "page_size=25",
            "region=%E5%8C%97%E4%BA%AC%E5%B8%82",
            "show_fields=navi"
        ]
    );
    let places = done(amap().searched(&ask, &answer(POIS))).places;
    assert_eq!(
        (
            places[1].address.as_str(),
            places[1].parts.country_code.as_str()
        ),
        ("香港特别行政区中西区", "HK")
    );
    let one = POIS
        .split("\"pois\":[")
        .nth(1)
        .unwrap()
        .split(",{\"parent\"")
        .next()
        .unwrap();
    let full = format!(r#"{{"status":"1","pois":[{}]}}"#, vec![one; 25].join(","));
    assert_eq!(done(amap().searched(&ask, &answer(full))).next, "4");
    assert_eq!(
        amap()
            .search(&Search {
                page: "x".into(),
                ..ask.clone()
            })
            .unwrap_err(),
        Error::BadField("page")
    );
    assert_eq!(
        amap()
            .search(&Search {
                kinds: vec!["food".into()],
                ..ask
            })
            .unwrap_err(),
        Error::BadField("kinds")
    );

    assert_eq!(
        query(amap().look("B000A816R6", "", "").unwrap().uri()),
        [
            "id=B000A816R6",
            "key=0123456789abcdef",
            "show_fields=business%2Cnavi"
        ]
    );
    assert_eq!(done(amap().looked(&answer(POIS))).name, "北京大学");
    assert_eq!(
        refused(amap().looked(&answer(r#"{"status":"1","infocode":"10000","pois":[]}"#))).0,
        Why::NotFound
    );
}

#[test]
fn typing() {
    let ask = Typed {
        text: "招商银行".into(),
        city: "010".into(),
        near: Some(gps(39.99, 116.31)),
        ..Typed::default()
    };
    let request = amap().suggest(&ask).unwrap();
    assert_eq!(request.uri().path(), "/v3/assistant/inputtips");
    assert_eq!(
        query(request.uri()),
        [
            "city=010",
            "datatype=poi",
            "key=0123456789abcdef",
            "keywords=%E6%8B%9B%E5%95%86%E9%93%B6%E8%A1%8C",
            "location=116.310000%2C39.990000"
        ]
    );
    let hints = done(amap().suggested(&ask, &answer(r#"{"status":"1","tips":[{"id":"B1","name":"招商银行","district":"北京市海淀区","adcode":"110108","location":"116.31,39.99","address":"颐和园路1号"},{"id":[],"name":"招商银行信用卡","district":[],"location":[],"address":[]}],"count":"2"}"#)));
    assert_eq!(
        (hints[0].note.as_str(), hints[0].point),
        ("北京市海淀区颐和园路1号", Some(gps(39.99, 116.31)))
    );
    assert_eq!((hints[1].id.as_str(), hints[1].point), ("", None));
}

#[test]
fn ways() {
    let stops = vec![
        gps(39.90909, 116.434307),
        gps(39.90816, 116.434446),
        gps(39.91, 116.44),
    ];
    let ask = Way {
        stops: stops[..2].to_vec(),
        path: true,
        toll: true,
        others: true,
        ..Way::default()
    };
    let requests = amap().route(&ask).unwrap();
    assert_eq!(
        (requests.len(), requests[0].uri().path()),
        (1, "/v5/direction/driving")
    );
    assert_eq!(
        query(requests[0].uri()),
        [
            "destination=116.434446%2C39.908160",
            "ferry=0",
            "key=0123456789abcdef",
            "origin=116.434307%2C39.909090",
            "show_fields=cost%2Cpolyline",
            "strategy=32"
        ]
    );
    let routes = done(amap().routed(&ask, &[answer(DRIVE)]));
    assert_eq!(
        (
            routes.len(),
            routes[0].metres,
            routes[0].seconds,
            routes[0].path.len()
        ),
        (2, 1033, 273, 3)
    );
    assert_eq!(routes[0].path[2], gps(39.90816, 116.434446));
    assert_eq!(
        routes[0].toll,
        Toll::Costs(vec![Money {
            amount: 550,
            currency: "CNY".into()
        }])
    );
    assert_eq!(routes[1].toll, Toll::Free);

    // Over three stops: two requests, one after the other.
    let ask = Way {
        stops: stops.clone(),
        toll: true,
        ..Way::default()
    };
    let requests = amap().route(&ask).unwrap();
    assert_eq!(requests.len(), 2);
    let routes = done(amap().routed(&ask, &[answer(DRIVE), answer(DRIVE)]));
    assert_eq!(
        (routes.len(), routes[0].metres, routes[0].legs.len()),
        (1, 2066, 2)
    );
    assert_eq!(
        routes[0].toll,
        Toll::Costs(vec![Money {
            amount: 1100,
            currency: "CNY".into()
        }])
    );
    let none = r#"{"status":"0","info":"ROUTE_FAIL","infocode":"20802"}"#;
    assert_eq!(
        done(amap().routed(&ask, &[answer(DRIVE), answer(none)])),
        []
    );

    for (tolls, motorways, strategy) in [
        (true, false, "strategy=36"),
        (false, true, "strategy=35"),
        (true, true, "strategy=42"),
    ] {
        let ask = Way {
            avoid: Avoid {
                tolls,
                motorways,
                ferries: true,
            },
            ..ask.clone()
        };
        let requests = amap().route(&ask).unwrap();
        let query = query(requests[0].uri());
        assert!(query.contains(&strategy) && query.contains(&"ferry=1"));
    }
    for (by, path) in [
        (By::Walk, "walking"),
        (By::Cycle, "bicycling"),
        (By::Scooter, "electrobike"),
    ] {
        let requests = amap().route(&Way { by, ..ask.clone() }).unwrap();
        assert_eq!(requests[0].uri().path(), format!("/v5/direction/{path}"));
        assert_eq!(query(requests[0].uri()).len(), 4);
    }
    let walk = r#"{"status":"1","route":{"paths":[{"distance":"500","cost":{"duration":"400"},"steps":[]}]}}"#;
    let walking = Way {
        by: By::Walk,
        stops: stops[..2].to_vec(),
        ..Way::default()
    };
    assert_eq!(
        done(amap().routed(&walking, &[answer(walk)]))[0].legs,
        [Leg {
            metres: 500,
            seconds: 400
        }]
    );
    let later = Way {
        leave: Leave::At("2026-12-24T08:00:00Z".parse().unwrap()),
        ..walking
    };
    assert_eq!(
        amap().route(&later).unwrap_err(),
        Error::NotOffered("leave")
    );
}

#[test]
fn tables() {
    let from = vec![
        gps(39.989643, 116.481028),
        gps(39.989643, 114.481028),
        gps(39.989643, 115.481028),
    ];
    let ask = Pairs {
        from: from.clone(),
        to: vec![gps(40.004717, 114.465302), from[1]],
        ..Pairs::default()
    };
    let requests = amap().table(&ask).unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        query(requests[0].uri()),
        [
            "destination=114.465302%2C40.004717",
            "key=0123456789abcdef",
            "origins=116.481028%2C39.989643%7C114.481028%2C39.989643%7C115.481028%2C39.989643",
            "type=1"
        ]
    );
    // A point is not asked about itself.
    assert_eq!(query(requests[1].uri())[2].matches("%7C").count(), 1);
    let table = done(amap().tabled(&ask, &[answer(DISTANCE), answer(DISTANCE)]));
    assert_eq!(
        table.get(0, 0),
        Some(Leg {
            metres: 261_278,
            seconds: 14_280
        })
    );
    assert_eq!((table.get(1, 0), table.get(2, 0)), (None, None));
    assert_eq!(
        (table.get(0, 1), table.get(1, 1), table.get(2, 1)),
        (table.get(0, 0), Some(Leg::default()), None)
    );
    assert_eq!(table.unsure(), [(2, 0)]);
    let many = Pairs {
        from: (0..150)
            .map(|i| at(39.0 + f64::from(i) / 100.0, 116.0))
            .collect(),
        ..Pairs::default()
    };
    assert_eq!(amap().table(&many).unwrap().len(), 300);
    assert_eq!(
        amap()
            .table(&Pairs {
                by: By::Cycle,
                ..ask.clone()
            })
            .unwrap_err(),
        Error::NotOffered("by")
    );
    let shy = Pairs {
        avoid: Avoid {
            tolls: true,
            ..Avoid::default()
        },
        ..ask
    };
    assert_eq!(amap().table(&shy).unwrap_err(), Error::NotOffered("avoid"));
}

#[test]
fn refusals() {
    let ask = Address {
        text: "x".into(),
        ..Address::default()
    };
    let say = |code: &str| {
        answer(format!(
            r#"{{"status":"0","info":"SOMETHING","infocode":"{code}"}}"#
        ))
    };
    for (code, why) in [
        ("10001", Why::Rights),
        ("10007", Why::Rights),
        ("10012", Why::Rights),
        ("40002", Why::Rights),
        ("10003", Why::Limit),
        ("10044", Why::Limit),
        ("40000", Why::Limit),
        ("20000", Why::Invalid),
        ("20011", Why::Elsewhere),
        ("20800", Why::Elsewhere),
        ("30001", Why::Other),
    ] {
        assert_eq!(
            refused(amap().located(&ask, &say(code))),
            (why, code.into())
        );
    }
    for code in ["10004", "10014", "10016", "10020", "10021", "20003", ""] {
        assert_eq!(unknown(amap().located(&ask, &say(code))), code);
    }
    assert_eq!(unknown(amap().located(&ask, &answer_with(502, GEO))), "502");
    assert_eq!(unknown(amap().located(&ask, &answer("<html>"))), "damaged");
    assert_eq!(
        unknown(amap().located(&ask, &answer(GEO.replace("116.480881,", "")))),
        "damaged"
    );
    for key in ["", "a b", "a&b"] {
        assert_eq!(
            Amap::new(&AmapKeys {
                key: key.into(),
                secret: String::new()
            })
            .unwrap_err(),
            Error::BadKey("key")
        );
    }
    assert!(!format!("{:?}", amap()).contains("0123"));
}

#[test]
fn nothing_brings_it_down() {
    let way = Way {
        stops: vec![at(39.9, 116.4), at(39.8, 116.3)],
        path: true,
        toll: true,
        others: true,
        ..Way::default()
    };
    for whole in [GEO, REGEO, POIS, DRIVE, DISTANCE] {
        torture(whole, &amap(), &way);
    }
    let _ = to_gcj02(at(f64::NAN, 0.0));
}
