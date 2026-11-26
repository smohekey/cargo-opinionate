mod child;

pub struct Thing;

pub enum Choice {
	One,
}

pub union Bits {
	pub word: u32,
}

pub trait Behaviour {}

pub fn helper() {}

pub const LIMIT: u32 = 1;

pub static NAME: &str = "a";

pub type Alias = Thing;

impl Thing {
	pub fn new() -> Self {
		Self
	}
}

macro_rules! noop {
	() => {};
}

noop!();

/// An inline module's body is code, not wiring.
mod inner {
	pub fn hidden() {}
}

unsafe extern "C" {
	fn abs(input: i32) -> i32;
}
