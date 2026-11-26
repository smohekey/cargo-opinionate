use std::path::Path;

use anyhow::{Context, Result};
use cap_std::{ambient_authority, fs::Dir};
use gitana_repository_layout::RepositoryLayout;

/// A repository's folders, opened once.
pub(crate) struct Folders {
	pub(crate) common: Dir,
	pub(crate) git: Dir,
	pub(crate) work: Dir,
}

impl Folders {
	/// The folders of the repository `layout` describes, checked out at `work`.
	pub(crate) fn open(layout: &RepositoryLayout, work: &Path) -> Result<Self> {
		Ok(Self {
			common: open(&layout.common_dir)?,
			git: open(&layout.git_dir)?,
			work: open(work)?,
		})
	}
}

fn open(path: &Path) -> Result<Dir> {
	Dir::open_ambient_dir(path, ambient_authority())
		.with_context(|| format!("couldn't open {}", path.display()))
}
