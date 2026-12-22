use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};

use super::{Git, Status, nul_records, path_from_bytes};

/// Native index paths, including the gitlinks that cover registered submodules.
pub(super) struct Index {
	files: Vec<PathBuf>,
	pub(super) gitlinks: Vec<PathBuf>,
}

impl Index {
	pub(super) fn read(git: &mut Git, top: &Path) -> Result<Self> {
		let bytes = git.read(top, &["ls-files", "--stage", "-z"])?;
		let mut index = Self {
			files: Vec::new(),
			gitlinks: Vec::new(),
		};
		for entry in nul_records(&bytes)? {
			let tab = entry
				.iter()
				.position(|byte| *byte == b'\t')
				.context("invalid Git index entry")?;
			let header: Vec<_> = entry[..tab].split(|byte| *byte == b' ').collect();
			ensure!(
				header.len() == 3
					&& header[0].len() == 6
					&& !header[1].is_empty()
					&& matches!(header[2], b"0" | b"1" | b"2" | b"3"),
				"invalid Git index header"
			);
			let path = path_from_bytes(&entry[tab + 1..])?;
			if header[0] == b"160000" {
				index.gitlinks.push(path.clone());
			}
			index.files.push(path);
		}
		Ok(index)
	}

	pub(super) fn is_ignored(&self, folder: &Path, status: &Status) -> bool {
		if folder.as_os_str().is_empty() {
			return false;
		}
		!self.files.iter().any(|file| file.starts_with(folder))
			&& !self.gitlinks.iter().any(|link| folder.starts_with(link))
			&& !status.untracked.iter().any(|file| file.starts_with(folder))
	}
}
