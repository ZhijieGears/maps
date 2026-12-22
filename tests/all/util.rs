#[cfg(feature = "google")]
use http::Request;
use http::Response;
use maps::{Answer, Provider, Way, Why};
#[cfg(feature = "google")]
use serde_json::Value;

pub fn answer(body: impl AsRef<[u8]>) -> Response<Vec<u8>> {
    answer_with(200, body)
}

pub fn answer_with(status: u16, body: impl AsRef<[u8]>) -> Response<Vec<u8>> {
    let answer = Response::builder().status(status);
    answer.body(body.as_ref().to_vec()).unwrap()
}

pub fn done<T: std::fmt::Debug>(answer: Answer<T>) -> T {
    match answer {
        Answer::Done(value) => value,
        other => panic!("{other:?}"),
    }
}

pub fn refused<T: std::fmt::Debug>(answer: Answer<T>) -> (Why, String) {
    match answer {
        Answer::Refused(why, said) => (why, said.code),
        other => panic!("{other:?}"),
    }
}

pub fn unknown<T: std::fmt::Debug>(answer: Answer<T>) -> String {
    match answer {
        Answer::Unknown(said) => said.code,
        other => panic!("{other:?}"),
    }
}

#[cfg(feature = "google")]
pub fn body(request: &Request<Vec<u8>>) -> Value {
    serde_json::from_slice(request.body()).unwrap()
}

/// Every answer cut anywhere, and with every byte changed, is read without a crash.
pub fn torture(whole: &str, provider: &dyn Provider, way: &Way) {
    let pairs = maps::Pairs {
        from: way.stops.clone(),
        ..Default::default()
    };
    let read = |body: &[u8]| {
        let answer = answer(body);
        let _ = provider.located(&Default::default(), &answer);
        let _ = provider.described(way.stops[0], &answer);
        let _ = provider.searched(&Default::default(), &answer);
        let _ = provider.suggested(&Default::default(), &answer);
        let _ = provider.looked(&answer);
        let answers = vec![answer; 2];
        let _ = provider.routed(way, &answers[..1]);
        let _ = provider.tabled(&pairs, &answers);
        let _ = provider.tabled(&pairs, &answers[..1]);
    };
    for cut in 0..whole.len() {
        read(&whole.as_bytes()[..cut]);
        let mut other = whole.as_bytes().to_vec();
        for byte in *b"9-\"[e" {
            other[cut] = byte;
            read(&other);
        }
    }
    for odd in [
        "null",
        "[]",
        "{}",
        "[null]",
        "[[]]",
        "\"\"",
        "1e999",
        "{\"status\":\"1\"}",
        "{\"code\":\"Ok\"}",
    ] {
        read(odd.as_bytes());
    }
}
