/// No type is named after the file, so the first keeps it.
pub struct One;

impl One {}

pub struct Two;

impl Two {}

/// Used by two types: it needs a file of its own.
pub struct Shared;

pub struct UserA {
	pub shared: Shared,
	pub single: Single,
}

pub struct UserB {
	pub shared: Shared,
}

/// Used by `UserA` alone: `Generic`'s parameter only shares its name.
pub struct Single;

pub struct Generic<Single> {
	pub value: Single,
}
