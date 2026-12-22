use maps::{
    Area, Error, Leg, Point, Table, from_bd09, from_gcj02, from_polyline, to_bd09, to_gcj02,
    to_polyline,
};

fn at(lat: f64, lon: f64) -> Point {
    Point { lat, lon }
}

#[test]
fn distances_agree_with_geographiclib() {
    let mut worst = 0.0_f64;
    for line in include_str!("geodesic.txt").lines() {
        let n: Vec<f64> = line.split(' ').map(|n| n.parse().unwrap()).collect();
        let (one, two) = (at(n[0], n[1]), at(n[2], n[3]));
        let metres = one.metres_to(two);
        // Nearly on the other side of the globe it is only good to half a percent.
        let allowed = if n[4] > 19_700_000.0 {
            n[4] * 0.006
        } else {
            0.01 + n[4] * 1e-5
        };
        assert!((metres - n[4]).abs() <= allowed, "{line}: {metres}");
        assert!((metres - two.metres_to(one)).abs() < 1e-3 + metres * 1e-9);
        if n[4] > 1000.0 && n[4] < 19_700_000.0 {
            worst = worst.max((metres - n[4]).abs() / n[4].max(1.0));
        }
        if n[4] > 10.0 && n[4] < 19_000_000.0 {
            let off = (one.bearing_to(two) - n[5]).rem_euclid(360.0);
            // On a round earth, not on the flattened one.
            assert!(
                off.min(360.0 - off) < 0.6,
                "{line}: {}",
                one.bearing_to(two)
            );
        }
    }
    assert!(worst < 1e-5, "{worst}");
}

#[test]
fn what_is_not_on_the_earth() {
    assert_eq!(Point::new(91.0, 0.0), Err(Error::BadField("point")));
    assert_eq!(Point::new(0.0, f64::NAN), Err(Error::BadField("point")));
    assert!(at(0.0, 0.0).metres_to(at(0.0, 181.0)).is_nan());
    assert_eq!(at(1.0, 1.0).bearing_to(at(1.0, 1.0)), 0.0);
    assert!(Area::around(at(0.0, 0.0), -1.0).is_err());
    assert!(Area::around(at(0.0, 0.0), f64::NAN).is_err());
}

#[test]
fn the_nearest() {
    let here = at(52.0, 13.0);
    let others = [
        at(52.1, 13.0),
        at(52.01, 13.0),
        at(52.0, 13.0),
        at(f64::NAN, 0.0),
        at(52.02, 13.0),
    ];
    let found = here.nearest(&others, 2, f64::MAX);
    assert_eq!(found.iter().map(|f| f.0).collect::<Vec<_>>(), [2, 1]);
    let found = here.nearest(&others, 10, 3000.0);
    assert_eq!(found.iter().map(|f| f.0).collect::<Vec<_>>(), [2, 1, 4]);
    assert!(here.nearest(&others, 0, f64::MAX).is_empty());
    assert!(here.nearest(&[], 5, 1.0).is_empty());
}

#[test]
fn an_area_holds_all_that_is_near() {
    // Points on a circle a little smaller than asked for, made by going there on a round earth.
    for (lat, lon) in [
        (0.0, 0.0),
        (52.5, 13.4),
        (-33.9, 179.99),
        (71.0, -179.9),
        (89.0, 20.0),
        (-90.0, 0.0),
    ] {
        for metres in [10.0, 5_000.0, 300_000.0, 6_000_000.0] {
            let area = Area::around(at(lat, lon), metres).unwrap();
            assert!(area.holds(at(lat, lon)));
            for step in 0..72 {
                let way = f64::to_radians(f64::from(step) * 5.0);
                let far = metres / 6_378_137.0 * 0.994;
                let from = f64::to_radians(lat);
                let to = (from.sin() * far.cos() + from.cos() * far.sin() * way.cos()).asin();
                let wide = (way.sin() * far.sin() * from.cos())
                    .atan2(far.cos() - from.sin() * to.sin())
                    .to_degrees();
                let there = at(
                    to.to_degrees(),
                    (lon + wide + 540.0).rem_euclid(360.0) - 180.0,
                );
                if at(lat, lon).metres_to(there) <= metres {
                    assert!(area.holds(there), "{lat} {lon} {metres} {there:?} {area:?}");
                }
            }
        }
    }
    let over = Area::around(at(0.0, 179.99), 5_000.0).unwrap();
    assert!(over.west > over.east && over.holds(at(0.0, -179.99)) && !over.holds(at(0.0, 0.0)));
}

#[test]
fn chinese_positions() {
    // From the tests of eviltransform, which most others go by.
    for (gps, moved) in [
        (
            at(31.177_427_6, 121.527_210_6),
            at(31.175_303_983_6, 121.531_541_859_2),
        ),
        (
            at(22.543_847, 113.912_316),
            at(22.540_796_131_7, 113.917_176_480_8),
        ),
        (
            at(39.911_954, 116.377_817),
            at(39.913_345_455_4, 116.384_047_224_6),
        ),
    ] {
        let there = to_gcj02(gps);
        assert!(
            there.metres_to(moved) < 0.01,
            "{there:?} {}",
            there.metres_to(moved)
        );
        assert!(from_gcj02(there).metres_to(gps) < 0.01);
        assert!(from_bd09(to_bd09(gps)).metres_to(gps) < 1.0);
        assert!((300.0..1500.0).contains(&to_bd09(gps).metres_to(gps)));
    }
    // Berlin, Taipei, Seoul, Hanoi are not moved.
    for point in [
        at(52.5, 13.4),
        at(25.03, 121.56),
        at(37.56, 126.97),
        at(21.03, 105.85),
    ] {
        assert_eq!((to_gcj02(point), from_gcj02(point)), (point, point));
    }
    assert_ne!(to_gcj02(at(22.28, 114.16)), at(22.28, 114.16));
    // All over China there and back.
    for i in 0..60 {
        for j in 0..60 {
            let point = at(18.2 + f64::from(i) * 0.55, 74.0 + f64::from(j));
            let back = from_gcj02(to_gcj02(point));
            // At the very edge a point may be moved over it; it is then left where it is.
            assert!(
                back.metres_to(point) < 0.01 || back.metres_to(point) > 50.0,
                "{point:?} {back:?}"
            );
        }
    }
}

#[test]
fn polylines() {
    // Google's own example.
    let way = [at(38.5, -120.2), at(40.7, -120.95), at(43.252, -126.453)];
    assert_eq!(to_polyline(&way, 5).unwrap(), "_p~iF~ps|U_ulLnnqC_mqNvxq`@");
    assert_eq!(
        from_polyline("_p~iF~ps|U_ulLnnqC_mqNvxq`@", 5).unwrap(),
        way
    );
    let edge = [
        at(-90.0, -180.0),
        at(90.0, 180.0),
        at(0.0, 0.0),
        at(0.0, 0.0),
    ];
    for digits in 1..=7 {
        assert_eq!(
            from_polyline(&to_polyline(&edge, digits).unwrap(), digits).unwrap(),
            edge
        );
    }
    assert_eq!(from_polyline("", 5).unwrap(), []);
    for bad in [
        "_",
        "_p~iF",
        "_p~iF~ps|U_",
        "ü",
        "_p~iF ps|U",
        "~~~~~~~~~~~~~~~~~",
        "_ibE~reK~~~~~~F?",
    ] {
        assert_eq!(from_polyline(bad, 5), Err(Error::Damaged), "{bad}");
    }
    assert_eq!(from_polyline("", 0), Err(Error::BadField("digits")));
    assert_eq!(
        to_polyline(&[at(99.0, 0.0)], 5),
        Err(Error::BadField("point"))
    );
}

#[test]
fn tables() {
    let leg = |metres, seconds| Leg { metres, seconds };
    let table = Table::new(2, 3, |r, c| {
        (r != c).then(|| leg(r as u32 * 10 + c as u32, 1))
    })
    .unwrap();
    assert_eq!((table.rows(), table.columns()), (2, 3));
    assert_eq!(
        (
            table.get(1, 2),
            table.get(1, 1),
            table.get(0, 3),
            table.get(2, 0)
        ),
        (Some(leg(12, 1)), None, None, None)
    );
    assert_eq!(
        (table.get(usize::MAX, 0), table.get(0, usize::MAX)),
        (None, None)
    );
    assert_eq!(
        Table::new(3000, 3000, |_, _| None),
        Err(Error::TooLarge("table"))
    );
    assert_eq!(
        Table::new(usize::MAX, 2, |_, _| None),
        Err(Error::TooLarge("table"))
    );
    assert_eq!(
        Table::new(1, 1, |_, _| Some(leg(u32::MAX, 0))),
        Err(Error::BadField("leg"))
    );
    assert_eq!(Table::new(0, 5, |_, _| None).unwrap().get(0, 0), None);

    let table = Table::guess(&[at(52.52, 13.40), at(52.40, 13.06)], 1.3, 50.0).unwrap();
    let there = table.get(0, 1).unwrap();
    assert_eq!(table.get(1, 0), Some(there));
    assert_eq!(table.get(0, 0), Some(leg(0, 0)));
    assert!((33_000..37_000).contains(&there.metres), "{there:?}");
    assert!((i64::from(there.seconds) - i64::from(there.metres) * 36 / 500).abs() <= 1);
    assert_eq!(
        Table::guess(&[at(0.0, 0.0)], 0.5, 50.0),
        Err(Error::BadField("detour"))
    );
    assert_eq!(
        Table::guess(&[at(0.0, 0.0)], 1.0, f64::NAN),
        Err(Error::BadField("speed"))
    );
}

#[test]
fn errors_say_what() {
    for (error, code, text) in [
        (Error::NotOffered("by"), "not_offered", "not_offered: by"),
        (Error::BadKey("key"), "bad_key", "bad_key: key"),
        (Error::BadField("at"), "bad_field", "bad_field: at"),
        (Error::BadStop(3, "at"), "bad_stop", "bad_stop 3: at"),
        (Error::BadCar(0, "end"), "bad_car", "bad_car 0: end"),
        (Error::Damaged, "damaged", "damaged"),
        (Error::TooLarge("table"), "too_large", "too_large: table"),
    ] {
        assert_eq!((error.code(), error.to_string().as_str()), (code, text));
    }
}
