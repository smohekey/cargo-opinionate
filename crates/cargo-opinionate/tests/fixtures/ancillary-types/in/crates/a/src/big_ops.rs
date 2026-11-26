impl crate::Big {
	pub fn run(&self, _step: Step) {}
}

/// Used only by `Big`, beside the impl of `Big` that uses it: fine.
pub struct Step;
