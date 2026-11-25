use std::{ops::Range, path::PathBuf};

/// A range of bytes in a file, which a diagnostic points at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
	/// The file, as an absolute path.
	pub file: PathBuf,
	/// The bytes, as offsets into the file's text.
	pub range: Range<usize>,
}

impl Span {
	pub fn new(file: impl Into<PathBuf>, range: Range<usize>) -> Self {
		Self {
			file: file.into(),
			range,
		}
	}
}
