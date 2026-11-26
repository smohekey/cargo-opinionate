//! The crate root may hold types without impls, but not a trait or a type with impls.

mod alpha;
mod beta;
mod elsewhere;
mod gamma;
mod helpers;
mod impls;

pub use self::{
	alpha::{Alpha, Extra, Gated},
	beta::{Generic, One, Shared, Single, Two, UserA, UserB},
	elsewhere::{Elsewhere, Remote},
	gamma::{Exported, Gamma},
};
pub(crate) use self::gamma::Named;

/// A small value type: fine here.
pub struct Value;

/// A type with impls: it needs a file of its own.
pub struct Rooted;

impl Rooted {
	pub fn new() -> Self {
		Self
	}
}

/// A trait: it needs a file of its own.
pub trait RootTrait {}

/// Its own unit: two types with impls clash here.
mod inline_two {
	pub struct First;

	impl First {}

	pub struct Second;

	impl Second {}
}

#[cfg(test)]
mod tests {
	/// One fake with impls: its own unit, so it doesn't clash with the crate root's types.
	struct OneFake;

	impl OneFake {
		fn go(&self) {}
	}
}
