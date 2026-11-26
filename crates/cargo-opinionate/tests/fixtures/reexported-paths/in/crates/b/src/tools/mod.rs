pub mod inner;

pub use self::inner::Deep;
pub(crate) use self::inner::Shallow;

use crate::shapes::Circle;

pub fn make() -> crate::shapes::Circle {
    let _ = crate::shapes::Gated;
    crate::shapes::Circle
}

pub fn square() {
    use crate::shapes::Square;
    let _ = Square;
}

pub fn group() {
    use crate::shapes::{Circle, Line};
    let _ = (Circle, Line);
}

pub fn mixed() {
    use crate::shapes::{Circle as Round, Other};
    let _ = (Round, Other);
}

pub fn every() {
    use crate::shapes::*;
}

#[cfg(unix)]
pub fn native() -> crate::unixy::Native {
    crate::unixy::Native
}
