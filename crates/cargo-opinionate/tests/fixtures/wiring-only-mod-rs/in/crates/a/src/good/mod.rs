//! Docs, attributes, comments and `mod`, `use` and `extern crate` items are wiring.

// A comment.
extern crate alloc;

mod child;
#[cfg(test)]
mod tests;

pub use self::child::Child;
