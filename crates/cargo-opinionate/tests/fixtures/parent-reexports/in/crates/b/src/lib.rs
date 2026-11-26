//! A parent's private children, and which of their items it must re-export.

mod cargo;
mod clash;
mod excepted;
mod hidden;
pub mod open;
mod shape;
#[cfg(test)]
mod tests;
#[cfg(unix)]
mod unix;
mod util;
#[cfg(windows)]
mod windows;

use self::cargo::Cargo;

pub use self::shape::Circle;

pub fn clash() {}

pub fn run() {
    let _ = Cargo;
    util::helper();
}
