/// Where a path leads through modules: the crate it walks, the modules it steps into, and how many
/// of its segments those take; the rest name something in the last of them.
#[derive(Clone, Debug)]
pub(crate) struct Walk {
	/// The index of the crate walked, in the source tree: the path's own, or its package's library.
	pub(crate) krate: usize,
	/// Every module it's in on the way, the one it starts from first.
	pub(crate) modules: Vec<usize>,
	/// How many segments lead to the last of `modules`.
	pub(crate) consumed: usize,
	/// Whether it went into the package's library from another of the package's crates.
	pub(crate) into_library: bool,
}

impl Walk {
	/// The module it ends in.
	pub(crate) fn last(&self) -> usize {
		*self.modules.last().expect("a walk is in a module")
	}
}
