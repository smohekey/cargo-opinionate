//! What a module may re-export: its own items, and its own children's, theirs pulled up too.

mod facade;
mod other;

pub use self::facade::{Big, Elsewhere, Pulled, Skipped};
