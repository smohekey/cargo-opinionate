use super::{
	RustFile,
	syntax::{
		AstNode, NodeOrToken, TextRange,
		ast::{self, HasModuleItem},
	},
};

/// A module of a crate: its file, where in that file when it's inline, and its place in the crate's
/// module tree.
#[derive(Clone, Debug)]
pub struct Module {
	path: Vec<String>,
	file: usize,
	inline: Option<TextRange>,
	declaration: Option<(usize, TextRange)>,
	parent: Option<usize>,
	children: Vec<usize>,
	public: bool,
	cfg: Vec<String>,
	test_only: bool,
}

impl Module {
	#[allow(clippy::too_many_arguments)]
	pub(crate) fn new(
		path: Vec<String>,
		file: usize,
		inline: Option<TextRange>,
		declaration: Option<(usize, TextRange)>,
		parent: Option<usize>,
		public: bool,
		cfg: Vec<String>,
		test_only: bool,
	) -> Self {
		Self {
			path,
			file,
			inline,
			declaration,
			parent,
			children: Vec::new(),
			public,
			cfg,
			test_only,
		}
	}

	pub(crate) fn add_child(&mut self, child: usize) {
		self.children.push(child);
	}

	/// The names from the crate root down to it; empty for the root.
	pub fn path(&self) -> &[String] {
		&self.path
	}

	/// Its own name; None for the crate root.
	pub fn name(&self) -> Option<&str> {
		self.path.last().map(String::as_str)
	}

	/// The path code names it by, as `crate::a::b` (or `crate` for the root).
	pub fn display_path(&self) -> String {
		std::iter::once("crate")
			.chain(self.path.iter().map(String::as_str))
			.collect::<Vec<_>>()
			.join("::")
	}

	/// The index of its file in the source tree's files.
	pub fn file(&self) -> usize {
		self.file
	}

	/// Whether it's written inline, `mod x { … }`, rather than in a file of its own.
	pub fn is_inline(&self) -> bool {
		self.inline.is_some()
	}

	/// Where its `mod` item is: the file's index and its range there. None for the crate root.
	pub fn declaration(&self) -> Option<(usize, TextRange)> {
		self.declaration
	}

	/// The index of the module declaring it; None for the crate root.
	pub fn parent(&self) -> Option<usize> {
		self.parent
	}

	/// The indexes of the modules it declares, in order.
	pub fn children(&self) -> &[usize] {
		&self.children
	}

	/// Whether it's declared `pub mod`; true for the crate root.
	pub fn is_public(&self) -> bool {
		self.public
	}

	/// Its `cfg` predicates, from its `mod` item's attributes and its file's own (`cfg(unix)`, say),
	/// as written.
	pub fn cfg(&self) -> &[String] {
		&self.cfg
	}

	/// Whether only tests build it: under `cfg(test)`, or `cfg(all(test, …))`, here or in a module
	/// above it.
	pub fn is_test_only(&self) -> bool {
		self.test_only
	}

	/// Its items, from `file`, which must be the file at its [`file`](Self::file) index.
	pub fn items(&self, file: &RustFile) -> Vec<ast::Item> {
		let tree = file.tree();
		match self.inline {
			None => tree.items().collect(),
			// Straight down to the range, not a search of the file.
			Some(range) => match tree.syntax().covering_element(range) {
				NodeOrToken::Node(node) => node
					.ancestors()
					.take_while(|node| node.text_range() == range)
					.find_map(ast::ItemList::cast)
					.map(|list| list.items().collect())
					.unwrap_or_default(),
				NodeOrToken::Token(_) => Vec::new(),
			},
		}
	}
}
