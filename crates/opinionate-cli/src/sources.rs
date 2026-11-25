use std::{
	collections::HashMap,
	fs,
	path::{Path, PathBuf},
};

/// The text of the files diagnostics point into, read once each. A file that can't be read (one a
/// fix would create) reads as empty.
#[derive(Debug, Default)]
pub(crate) struct Sources {
	texts: HashMap<PathBuf, String>,
}

impl Sources {
	pub(crate) fn text(&mut self, path: &Path) -> &str {
		self
			.texts
			.entry(path.to_path_buf())
			.or_insert_with(|| fs::read_to_string(path).unwrap_or_default())
	}
}
