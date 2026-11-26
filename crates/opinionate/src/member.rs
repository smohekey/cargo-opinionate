use std::path::Path;

use super::{Target, TomlFile};

/// A package that's a member of the workspace.
#[derive(Clone, Debug)]
pub struct Member {
	name: String,
	version: String,
	manifest: TomlFile,
	targets: Vec<Target>,
}

impl Member {
	pub(crate) fn new(
		name: String,
		version: String,
		manifest: TomlFile,
		targets: Vec<Target>,
	) -> Self {
		Self {
			name,
			version,
			manifest,
			targets,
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

	/// The crates the package builds: its library, binaries, tests, examples, benches and build
	/// script, in `cargo metadata`'s order.
	pub fn targets(&self) -> &[Target] {
		&self.targets
	}
}
