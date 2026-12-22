#![cfg_attr(
    all(feature = "amap", feature = "google", feature = "osm"),
    doc = include_str!("../README.md")
)]
#![cfg_attr(
    not(all(feature = "amap", feature = "google", feature = "osm")),
    doc = "Addresses to positions, places nearby, distances and times, and the best order of stops."
)]

#[cfg(feature = "amap")]
mod amap;
mod datum;
mod error;
#[cfg(feature = "google")]
mod google;
#[cfg(feature = "online")]
#[cfg_attr(
    not(any(feature = "amap", feature = "google")),
    allow(dead_code, reason = "only some providers say what roads cost")
)]
mod money;
#[cfg(feature = "online")]
mod online;
#[cfg(feature = "osm")]
mod osm;
mod plan;
mod point;
mod polyline;
mod table;
#[cfg(feature = "online")]
#[cfg_attr(
    not(all(feature = "amap", feature = "google", feature = "osm")),
    allow(dead_code, reason = "each provider needs only a part")
)]
mod wire;

#[cfg(feature = "amap")]
pub use amap::{Amap, AmapKeys};
pub use datum::{from_bd09, from_gcj02, to_bd09, to_gcj02};
pub use error::Error;
#[cfg(feature = "google")]
pub use google::{Google, GoogleKeys};
#[cfg(feature = "online")]
pub use online::{
    Address, Answer, Avoid, By, Closed, Fit, Hint, Leave, Money, Page, Pairs, Parts, Place,
    Provider, Route, Said, Search, Toll, Typed, Way, Why,
};
#[cfg(feature = "osm")]
pub use osm::{Osm, OsmServers};
pub use plan::{Car, Left, Plan, Stop, Tour, Unserved, Visit, Window, plan};
pub use point::{Area, Point};
pub use polyline::{from_polyline, to_polyline};
pub use table::{Leg, Table};
