use std::{
	fmt,
	path::{Path, PathBuf},
	sync::Arc,
};

use super::{
	Span,
	syntax::{Edition, Parse, SourceFile, TextRange},
};

/// A Rust source file, parsed. Its syntax tree is lossless, so it's there even for a file that
/// doesn't parse cleanly; rules see what did.
#[derive(Clone)]
pub struct RustFile {
	path: PathBuf,
	text: Arc<str>,
	edition: Edition,
	parse: Parse<SourceFile>,
}

impl RustFile {
	pub(crate) fn parse(path: PathBuf, text: String, edition: Edition) -> Self {
		let parse = SourceFile::parse(&text, edition);
		Self {
			path,
			text: text.into(),
			edition,
			parse,
		}
	}

	/// The file, as an absolute path.
	pub fn path(&self) -> &Path {
		&self.path
	}

	pub fn text(&self) -> &str {
		&self.text
	}

	/// The edition it was parsed in: its crate's.
	pub fn edition(&self) -> Edition {
		self.edition
	}

	/// The file's syntax tree. rust-analyzer's trees can't cross threads, so it's built from the kept
	/// parse each time; cheap, but worth calling once per rule.
	pub fn tree(&self) -> SourceFile {
		self.parse.tree()
	}

	/// The span of `range` in this file.
	pub fn span(&self, range: TextRange) -> Span {
		Span::new(
			&self.path,
			usize::from(range.start())..usize::from(range.end()),
		)
	}
}

/// The path and edition, not the text.
impl fmt::Debug for RustFile {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter
			.debug_struct("RustFile")
			.field("path", &self.path)
			.field("edition", &self.edition)
			.field("len", &self.text.len())
			.finish_non_exhaustive()
	}
}
