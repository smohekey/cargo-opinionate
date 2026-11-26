//! Paths through a child to an item its parent re-exports.

mod shapes;
pub mod tools;
#[cfg(unix)]
mod unixy;

#[cfg(unix)]
pub use self::shapes::Gated;
pub use self::shapes::{Circle, Line, Square as Box2};
#[cfg(unix)]
pub use self::unixy::Native;

pub fn area() -> usize {
    let _ = shapes::Circle;
    0
}
