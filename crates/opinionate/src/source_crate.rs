use super::{Module, Target};

/// One crate's source: the target it's built from, and its modules, the crate root first.
#[derive(Clone, Debug)]
pub struct SourceCrate {
	member: usize,
	target: Target,
	modules: Vec<Module>,
}

impl SourceCrate {
	pub(crate) fn new(member: usize, target: Target, modules: Vec<Module>) -> Self {
		Self {
			member,
			target,
			modules,
		}
	}

	/// The index of its package in the workspace's members.
	pub fn member(&self) -> usize {
		self.member
	}

	pub fn target(&self) -> &Target {
		&self.target
	}

	/// Its modules, the crate root at index 0, each before the modules it declares.
	pub fn modules(&self) -> &[Module] {
		&self.modules
	}

	pub fn module(&self, index: usize) -> &Module {
		&self.modules[index]
	}

	pub fn root(&self) -> &Module {
		&self.modules[0]
	}
}
