pub struct Gamma;

impl Gamma {}

/// A helper of this file's functions: it may stay.
struct Local;

fn make() -> Local {
	// A type in a function body isn't seen.
	struct Inner;
	impl Inner {}
	Local
}

/// Re-exported, but named nowhere else: it may stay.
pub struct Exported;

pub fn exported() -> Exported {
	Exported
}

/// Named in helpers.rs too: it needs a file of its own.
pub(crate) struct Named;
