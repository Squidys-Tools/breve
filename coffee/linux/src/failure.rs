//! Why breve could not go on.

pub type Failure = Box<dyn std::error::Error>;
pub type Outcome<T> = Result<T, Failure>;
