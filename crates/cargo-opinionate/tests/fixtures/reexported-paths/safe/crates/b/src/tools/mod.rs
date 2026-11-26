pub mod inner;

pub use self::inner::Deep;
pub(crate) use self::inner::Shallow;

use crate::Circle;

pub fn make() -> crate::Circle {
    let _ = crate::shapes::Gated;
    crate::Circle
}

pub fn square() {
    use crate::Box2 as Square;
    let _ = Square;
}

pub fn group() {
    use crate::{Circle, Line};
    let _ = (Circle, Line);
}

pub fn mixed() {
    use crate::{Circle as Round, shapes::Other};
    let _ = (Round, Other);
}

pub fn every() {
    use crate::shapes::*;
}

#[cfg(unix)]
pub fn native() -> crate::Native {
    crate::Native
}
