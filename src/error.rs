use std::fmt;

/// Why something could not be done. [`Error::code`] is what programs go by.
///
/// What a provider says to a request is never one of these: it is an `Answer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The provider has no such thing, or not by this interface: which.
    NotOffered(&'static str),
    /// A key or an address of a server that cannot be right: which field.
    BadKey(&'static str),
    /// Something in the question that cannot be so: which field.
    BadField(&'static str),
    /// The same in a stop of a plan: which one, counted from 0, and which field.
    BadStop(usize, &'static str),
    /// The same in a car.
    BadCar(usize, &'static str),
    /// It cannot be read.
    Damaged,
    /// More than a limit: of what.
    TooLarge(&'static str),
}

impl Error {
    /// What it is called: never changes once published.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotOffered(_) => "not_offered",
            Self::BadKey(_) => "bad_key",
            Self::BadField(_) => "bad_field",
            Self::BadStop(..) => "bad_stop",
            Self::BadCar(..) => "bad_car",
            Self::Damaged => "damaged",
            Self::TooLarge(_) => "too_large",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOffered(what)
            | Self::BadKey(what)
            | Self::BadField(what)
            | Self::TooLarge(what) => write!(f, "{}: {what}", self.code()),
            Self::BadStop(which, field) | Self::BadCar(which, field) => {
                write!(f, "{} {which}: {field}", self.code())
            }
            Self::Damaged => f.write_str(self.code()),
        }
    }
}

impl std::error::Error for Error {}
