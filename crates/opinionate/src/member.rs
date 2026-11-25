use std::path::Path;

use super::TomlFile;

/// A package that's a member of the workspace.
#[derive(Clone, Debug)]
pub struct Member {
	name: String,
	version: String,
	manifest: TomlFile,
}

impl Member {
	pub(crate) fn new(name: String, version: String, manifest: TomlFile) -> Self {
		Self {
			name,
			version,
			manifest,
		}
	}

	pub fn name(&self) -> &str {
		&self.name
	}

	/// The package's version, as cargo resolved it (inherited from the workspace or not).
	pub fn version(&self) -> &str {
		&self.version
	}

	/// The package's `Cargo.toml`.
	pub fn manifest(&self) -> &TomlFile {
		&self.manifest
	}

	/// The folder holding the package's `Cargo.toml`.
	pub fn dir(&self) -> &Path {
		self.manifest.path().parent().unwrap_or(Path::new(""))
	}
}
