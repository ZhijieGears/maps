use maps::{Car, Error, Left, Leg, Plan, Point, Stop, Table, Unserved, Window, plan};

/// Goes through a plan by itself and checks every promise. Gives what it costs.
fn check(table: &Table, stops: &[Stop], cars: &[Car], plan: &Plan) -> f64 {
    let mut seen = vec![0; stops.len()];
    let mut cost = 0.0;
    for tour in &plan.tours {
        let car = &cars[tour.car];
        let (mut at, mut time) = (car.start, tour.leave);
        let (mut metres, mut seconds, mut load) = (0, 0, [0_u64; 4]);
        assert!(time >= car.hours.from && !tour.visits.is_empty());
        assert!(tour.visits.len() <= car.stops);
        for visit in &tour.visits {
            let stop = &stops[visit.stop];
            seen[visit.stop] += 1;
            let leg = at.map_or(Leg::default(), |at| table.get(at, stop.at).unwrap());
            assert_eq!(visit.arrive, time + leg.seconds);
            assert!(visit.begin >= visit.arrive);
            let open = |w: &Window| w.from <= visit.begin && visit.begin <= w.to;
            assert!(stop.open.is_empty() || stop.open.iter().any(open));
            assert_eq!(visit.leave, visit.begin + stop.stay);
            assert!(stop.cars.as_ref().is_none_or(|all| all.contains(&tour.car)));
            (at, time) = (Some(stop.at), visit.leave);
            metres += u64::from(leg.metres);
            seconds += leg.seconds;
            for (sum, one) in load.iter_mut().zip(&stop.load) {
                *sum += u64::from(*one);
            }
        }
        let home = at
            .zip(car.end)
            .map_or(Leg::default(), |(a, b)| table.get(a, b).unwrap());
        assert_eq!(tour.done, time + home.seconds);
        assert_eq!(
            (tour.metres, tour.seconds),
            (metres + u64::from(home.metres), seconds + home.seconds)
        );
        assert!(tour.done <= car.hours.to && tour.metres <= u64::from(car.metres));
        assert!(
            load.iter()
                .zip(&car.room)
                .all(|(load, room)| load <= &u64::from(*room))
        );
        cost += f64::from(car.price)
            + tour.metres as f64 / 1000.0 * f64::from(car.per_km)
            + f64::from(tour.seconds) / 3600.0 * f64::from(car.per_hour);
    }
    for left in &plan.left {
        seen[left.stop] += 1;
    }
    assert!(seen.iter().all(|s| *s == 1), "{seen:?}");
    assert!(plan.tours.windows(2).all(|w| w[0].car < w[1].car));
    assert!((cost - plan.cost).abs() < 1e-6 * cost.max(1.0));
    cost
}

/// Numbers that look random.
struct Dice(u64);

impl Dice {
    fn below(&mut self, end: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % u64::from(end.max(1))) as u32
    }
}

/// So many points in a town, each to each.
fn town(count: usize, dice: &mut Dice) -> Table {
    let points: Vec<(f64, f64)> = (0..count)
        .map(|_| (f64::from(dice.below(20_000)), f64::from(dice.below(20_000))))
        .collect();
    Table::new(count, count, |a, b| {
        let metres = (points[a].0 - points[b].0).hypot(points[a].1 - points[b].1);
        Some(Leg {
            metres: metres as u32,
            seconds: (metres / 8.0) as u32,
        })
    })
    .unwrap()
}

fn stop(at: usize) -> Stop {
    Stop {
        at,
        ..Stop::default()
    }
}

/// The best way through all stops from 0 and back, by trying all.
fn shortest(table: &Table, stops: usize) -> u32 {
    fn go(table: &Table, at: usize, left: &mut Vec<usize>, so_far: u32, best: &mut u32) {
        if left.is_empty() {
            *best = (*best).min(so_far + table.get(at, 0).unwrap().metres);
            return;
        }
        for i in 0..left.len() {
            let next = left.swap_remove(i);
            go(
                table,
                next,
                left,
                so_far + table.get(at, next).unwrap().metres,
                best,
            );
            left.push(next);
            let last = left.len() - 1;
            left.swap(i, last);
        }
    }
    let mut best = u32::MAX;
    go(table, 0, &mut (1..=stops).collect(), 0, &mut best);
    best
}

#[test]
fn one_car_finds_the_shortest_way() {
    let mut dice = Dice(1);
    for _ in 0..12 {
        let table = town(8, &mut dice);
        let stops: Vec<Stop> = (1..8).map(stop).collect();
        let cars = [Car {
            start: Some(0),
            end: Some(0),
            ..Car::default()
        }];
        let found = plan(&table, &stops, &cars, 500).unwrap();
        check(&table, &stops, &cars, &found);
        assert_eq!(found.tours[0].metres, u64::from(shortest(&table, 7)));
    }
}

#[test]
fn every_promise_is_kept() {
    let mut dice = Dice(2);
    let mut left = [0; 6];
    for round in 0..150 {
        let count = 2 + dice.below(40) as usize;
        let mut table = town(count, &mut dice);
        if round % 5 == 0 {
            // One-way streets and places nobody gets to.
            let known = table.clone();
            table = Table::new(count, count, |a, b| {
                (a == b || (a * 7 + b * 3 + round) % 11 != 0).then(|| known.get(a, b).unwrap())
            })
            .unwrap();
        }
        let fleet = 1 + dice.below(6) as usize;
        let window = |dice: &mut Dice| {
            let from = dice.below(28_000);
            Window {
                from,
                to: from + dice.below(9_000),
            }
        };
        let stops: Vec<Stop> = (0..dice.below(60))
            .map(|_| Stop {
                at: dice.below(count as u32) as usize,
                stay: dice.below(900),
                open: (0..dice.below(4)).map(|_| window(&mut dice)).collect(),
                load: (0..dice.below(5)).map(|_| dice.below(60)).collect(),
                cars: (dice.below(3) > 0).then(|| {
                    let all = 0..1 + dice.below(2);
                    all.map(|_| dice.below(fleet as u32) as usize).collect()
                }),
                weight: 1 + dice.below(3),
            })
            .collect();
        let cars: Vec<Car> = (0..fleet)
            .map(|i| Car {
                start: (dice.below(4) > 0).then_some(0),
                end: (dice.below(3) > 0).then(|| dice.below(count as u32) as usize),
                hours: Window {
                    from: dice.below(9_000),
                    to: 20_000 + dice.below(20_000),
                },
                room: (0..dice.below(5)).map(|_| 50 + dice.below(400)).collect(),
                stops: if i % 3 == 0 {
                    usize::MAX
                } else {
                    dice.below(12) as usize
                },
                metres: if i % 2 == 0 {
                    u32::MAX
                } else {
                    dice.below(90_000)
                },
                price: dice.below(3) * 20,
                per_km: dice.below(3),
                per_hour: dice.below(2) * 15,
            })
            .collect();
        let found = plan(&table, &stops, &cars, 400).unwrap();
        check(&table, &stops, &cars, &found);
        assert_eq!(found, plan(&table, &stops, &cars, 400).unwrap());
        for one in &found.left {
            left[one.why as usize] += 1;
        }
    }
    // The first is only for no car at all.
    assert!(left[1..].iter().all(|n| *n > 0), "{left:?}");
}

#[test]
fn cars_and_time_and_room() {
    // Three places in a row, ten minutes and ten kilometres from each other.
    let table = Table::new(4, 4, |a, b| {
        let far = a.abs_diff(b) as u32;
        Some(Leg {
            metres: far * 10_000,
            seconds: far * 600,
        })
    })
    .unwrap();
    let home = Car {
        start: Some(0),
        end: Some(0),
        hours: Window {
            from: 0,
            to: 36_000,
        },
        ..Car::default()
    };
    let some: Vec<Stop> = (1..4).map(stop).collect();

    // It leaves only when it has to: work begins at 9000 at the first place, 600 seconds away.
    let mut late = some.clone();
    late[0].open = vec![Window {
        from: 9_000,
        to: 9_500,
    }];
    late[0].stay = 300;
    let found = plan(&table, &late, std::slice::from_ref(&home), 0).unwrap();
    let tour = &found.tours[0];
    assert_eq!(found.cost, 60.0);
    // Going out past the first place and back to it later is as good: then it is served on the way home.
    assert!(
        tour.done <= 9_300 + 5 * 600 && tour.leave >= 5_400,
        "{tour:?}"
    );

    // Two cars cost more than one unless there is no room.
    let paid = Car {
        price: 100,
        ..home.clone()
    };
    let found = plan(&table, &some, &[paid.clone(), paid.clone()], 0).unwrap();
    assert_eq!((found.tours.len(), found.cost), (1, 160.0));
    let mut heavy = some.clone();
    heavy.iter_mut().for_each(|s| s.load = vec![5]);
    let small = Car {
        room: vec![10],
        ..paid.clone()
    };
    let found = plan(&table, &heavy, &[small.clone(), small.clone()], 0).unwrap();
    assert_eq!((found.tours.len(), found.left.len()), (2, 0));

    // Who matters more goes first.
    let one = Car {
        stops: 1,
        ..home.clone()
    };
    let mut weighed = some.clone();
    weighed[2].weight = 5;
    let found = plan(&table, &weighed, &[one], 0).unwrap();
    assert_eq!(found.tours[0].visits[0].stop, 2);
    assert_eq!(
        found.left,
        [0, 1].map(|stop| Left {
            stop,
            why: Unserved::Busy
        })
    );

    // Time on the road may count as well as the way, and an open end costs nothing.
    let open = Car {
        end: None,
        per_km: 0,
        per_hour: 60,
        ..home.clone()
    };
    let found = plan(&table, &some, &[open], 0).unwrap();
    assert_eq!(
        (found.cost, found.tours[0].done, found.tours[0].metres),
        (30.0, 1800, 30_000)
    );
}

#[test]
fn why_nobody_goes() {
    let table = Table::new(3, 3, |a, b| {
        (b != 2 || a == 2).then(|| Leg {
            metres: 1000 * a.abs_diff(b) as u32,
            seconds: 100,
        })
    })
    .unwrap();
    let car = Car {
        start: Some(0),
        end: Some(0),
        hours: Window { from: 0, to: 1000 },
        room: vec![10],
        metres: 5000,
        ..Car::default()
    };
    let why = |stop: Stop, car: Car| {
        let found = plan(&table, &[stop], &[car.clone(), Car { stops: 0, ..car }], 10).unwrap();
        found.left.first().map(|l| l.why)
    };
    assert_eq!(why(stop(1), car.clone()), None);
    assert_eq!(why(stop(2), car.clone()), Some(Unserved::NoWay));
    assert_eq!(
        why(
            Stop {
                load: vec![11],
                ..stop(1)
            },
            car.clone()
        ),
        Some(Unserved::Room)
    );
    assert_eq!(
        why(
            stop(1),
            Car {
                metres: 1999,
                ..car.clone()
            }
        ),
        Some(Unserved::TooFar)
    );
    assert_eq!(
        why(
            Stop {
                stay: 900,
                ..stop(1)
            },
            car.clone()
        ),
        Some(Unserved::TooLate)
    );
    let soon = Stop {
        open: vec![Window { from: 0, to: 99 }],
        ..stop(1)
    };
    assert_eq!(why(soon, car.clone()), Some(Unserved::TooLate));
    let found = plan(&table, &[stop(1)], &[], 10).unwrap();
    assert_eq!(
        found.left,
        [Left {
            stop: 0,
            why: Unserved::Cars
        }]
    );
    let mine = Stop {
        cars: Some(vec![1]),
        ..stop(1)
    };
    let found = plan(
        &table,
        &[mine],
        &[
            car,
            Car {
                stops: 0,
                ..Car::default()
            },
        ],
        10,
    )
    .unwrap();
    assert_eq!(found.left[0].why, Unserved::Room);
}

#[test]
fn what_cannot_be() {
    let table = town(3, &mut Dice(3));
    let car = Car::default();
    let bad = |stop: Stop, car: Car| plan(&table, &[stop], &[car], 1).unwrap_err();
    let window = |from, to| Window { from, to };
    for (stop, field) in [
        (stop(3), "at"),
        (
            Stop {
                load: vec![0; 5],
                ..stop(1)
            },
            "load",
        ),
        (
            Stop {
                weight: 0,
                ..stop(1)
            },
            "weight",
        ),
        (
            Stop {
                cars: Some(vec![1]),
                ..stop(1)
            },
            "cars",
        ),
        (
            Stop {
                open: vec![window(2, 1)],
                ..stop(1)
            },
            "open",
        ),
        (
            Stop {
                open: vec![window(1, 2); 21],
                ..stop(1)
            },
            "open",
        ),
    ] {
        assert_eq!(bad(stop, car.clone()), Error::BadStop(0, field));
    }
    for (car, field) in [
        (
            Car {
                start: Some(3),
                ..car.clone()
            },
            "start",
        ),
        (
            Car {
                end: Some(9),
                ..car.clone()
            },
            "end",
        ),
        (
            Car {
                hours: window(2, 1),
                ..car.clone()
            },
            "hours",
        ),
        (
            Car {
                room: vec![0; 5],
                ..car.clone()
            },
            "room",
        ),
    ] {
        assert_eq!(bad(stop(1), car), Error::BadCar(0, field));
    }
    let wide = Table::new(1, 2, |_, _| None).unwrap();
    assert_eq!(plan(&wide, &[], &[], 0), Err(Error::BadField("table")));
    assert_eq!(
        plan(&table, &vec![stop(1); 2001], &[], 0),
        Err(Error::TooLarge("stops"))
    );
    assert_eq!(
        plan(&table, &[], &vec![car.clone(); 501], 0),
        Err(Error::TooLarge("cars"))
    );
    assert_eq!(plan(&table, &[], &[car], 0), Ok(Plan::default()));
}

#[test]
fn a_town_of_real_size() {
    // Homes and drivers from Berlin to Potsdam, guessed.
    let mut dice = Dice(4);
    let points: Vec<Point> = (0..80)
        .map(|_| Point {
            lat: 52.35 + f64::from(dice.below(250)) / 1000.0,
            lon: 13.0 + f64::from(dice.below(600)) / 1000.0,
        })
        .collect();
    let table = Table::guess(&points, 1.3, 35.0).unwrap();
    let stops: Vec<Stop> = (1..80)
        .map(|at| Stop {
            stay: 300,
            ..stop(at)
        })
        .collect();
    let car = Car {
        start: Some(0),
        end: Some(0),
        hours: Window {
            from: 28_800,
            to: 61_200,
        },
        price: 50,
        ..Car::default()
    };
    let cars = vec![car; 10];
    let quick = plan(&table, &stops, &cars, 1).unwrap();
    let good = plan(&table, &stops, &cars, 3000).unwrap();
    assert!(check(&table, &stops, &cars, &good) < check(&table, &stops, &cars, &quick) * 0.95);
    assert!(good.left.is_empty());
}

/// If cars differ it must not stay with those it began with.
#[test]
fn the_right_cars() {
    // Four stops at one place; the last only for the car that costs more. That one can do all.
    let here = Table::new(1, 1, |_, _| Some(Leg::default())).unwrap();
    let mut stops = vec![Stop::default(); 4];
    stops[3].cars = Some(vec![1]);
    let priced = |price, room| Car {
        price,
        room,
        start: Some(0),
        end: Some(0),
        ..Car::default()
    };
    let found = plan(
        &here,
        &stops,
        &[priced(1226, vec![]), priced(1933, vec![])],
        1000,
    )
    .unwrap();
    assert_eq!((found.tours.len(), found.cost), (1, 1933.0));

    // Large and small ones: against what comes out if some are taken away beforehand.
    let mut dice = Dice(77);
    for _ in 0..4 {
        let table = town(41, &mut dice);
        let stops: Vec<Stop> = (1..=40)
            .map(|at| Stop {
                load: vec![5 + dice.below(55)],
                ..stop(at)
            })
            .collect();
        let cars: Vec<Car> = (0..10)
            .map(|i| {
                if i % 2 == 0 {
                    priced(6000, vec![700])
                } else {
                    priced(4500, vec![350])
                }
            })
            .collect();
        let found = plan(&table, &stops, &cars, 0).unwrap();
        let mut best = check(&table, &stops, &cars, &found);
        for large in 0..=3 {
            for small in 0..=5 {
                let mut some = cars.clone();
                for (i, car) in some.iter_mut().enumerate() {
                    if i / 2 >= [large, small][i % 2] {
                        car.stops = 0;
                    }
                }
                let other = plan(&table, &stops, &some, 3000).unwrap();
                if other.left.is_empty() {
                    best = best.min(other.cost);
                }
            }
        }
        assert!(
            found.left.is_empty() && found.cost <= best * 1.01,
            "{} {best}",
            found.cost
        );
    }
}

#[test]
fn nobody_and_any_time() {
    let table = town(3, &mut Dice(3));
    let nobody = Stop {
        cars: Some(vec![]),
        ..stop(1)
    };
    let found = plan(&table, &[stop(2), nobody], &[Car::default()], 10).unwrap();
    let why = Unserved::Cars;
    assert_eq!(found.left, [Left { stop: 1, why }]);

    // Seconds since 1970 are times, too.
    let from = 1_797_933_600;
    let late = Stop {
        open: vec![Window {
            from,
            to: from + 60,
        }],
        ..stop(1)
    };
    let found = plan(&table, &[late], &[Car::default()], 10).unwrap();
    assert_eq!(found.tours[0].visits[0].begin, from);
    // As late as can be.
    let last = Stop {
        stay: u32::MAX,
        ..stop(1)
    };
    let found = plan(&table, &[last.clone(), stop(2)], &[Car::default()], 10).unwrap();
    assert_eq!((found.tours[0].done, found.left.len()), (u32::MAX, 1));

    // Which one is wrong is said.
    let wrong = plan(&table, &[stop(1), stop(1), stop(9)], &[Car::default()], 1).unwrap_err();
    assert_eq!(
        (wrong, wrong.to_string().as_str()),
        (Error::BadStop(2, "at"), "bad_stop 2: at")
    );
}

#[test]
fn farther_than_the_moon() {
    let far = Leg {
        metres: 80_000_000,
        seconds: 0,
    };
    let table = Table::new(61, 61, |_, _| Some(far)).unwrap();
    let stops: Vec<Stop> = (1..=60).map(stop).map(|s| Stop { stay: 0, ..s }).collect();
    let car = Car {
        start: Some(0),
        ..Car::default()
    };
    let found = plan(&table, &stops, &[car], 10).unwrap();
    assert_eq!(found.tours[0].metres, 4_800_000_000);
}
