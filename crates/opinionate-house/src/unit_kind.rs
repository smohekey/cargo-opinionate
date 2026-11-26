use opinionate::{SourceCrate, SourceTree};

/// What a module is to the source-organisation rules: each module is checked on its own, a file's
/// own items apart from the inline modules in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnitKind {
	/// A target's crate root: lib.rs, main.rs, a test's file, build.rs.
	Root,
	/// A module in a file named `mod.rs`, which holds only wiring.
	ModRs,
	/// A module written inline, `mod x { … }`.
	Inline,
	/// A module in a file of its own, named for the module.
	File,
}

impl UnitKind {
	/// What module `module` of `source` is.
	pub(crate) fn of(tree: &SourceTree, source: &SourceCrate, module: usize) -> Self {
		let it = source.module(module);
		if it.parent().is_none() {
			Self::Root
		} else if it.is_inline() {
			Self::Inline
		} else if is_mod_rs(tree, source, it.file()) {
			Self::ModRs
		} else {
			Self::File
		}
	}
}

/// Whether file `file` is a `mod.rs` holding a module of `source`, rather than its crate root.
pub(crate) fn is_mod_rs(tree: &SourceTree, source: &SourceCrate, file: usize) -> bool {
	file != source.root().file()
		&& tree
			.file(file)
			.path()
			.file_name()
			.is_some_and(|name| name == "mod.rs")
}
