/// A test's crate root: a fake with impls needs a file of its own.
struct Fake;

impl Fake {
	fn new() -> Self {
		Self
	}
}

/// A value type: fine.
struct Plain;

#[test]
fn works() {
	let _ = (Fake::new(), Plain);
}
