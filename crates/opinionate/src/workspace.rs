use std::path::{Component, Path, PathBuf};

use cargo_metadata::MetadataCommand;

use super::{Error, Member, TomlFile};

/// A cargo workspace: its root manifest and its members' manifests, as found by `cargo metadata`.
#[derive(Clone, Debug)]
pub struct Workspace {
	root: PathBuf,
	manifest: TomlFile,
	members: Vec<Member>,
}

impl Workspace {
	/// Load the workspace that `manifest_path` belongs to, or the one containing the current folder.
	pub fn load(manifest_path: Option<&Path>) -> Result<Self, Error> {
		let mut command = MetadataCommand::new();
		command.no_deps();
		if let Some(path) = manifest_path {
			command.manifest_path(path);
		}
		let metadata = command.exec()?;
		let root = metadata.workspace_root.clone().into_std_path_buf();
		let manifest = TomlFile::read(root.join("Cargo.toml"))?;
		let mut members = metadata
			.workspace_packages()
			.into_iter()
			.map(|package| {
				Ok(Member::new(
					package.name.to_string(),
					package.version.to_string(),
					TomlFile::read(package.manifest_path.as_std_path())?,
				))
			})
			.collect::<Result<Vec<_>, Error>>()?;
		members.sort_by(|a, b| a.manifest().path().cmp(b.manifest().path()));
		Ok(Self {
			root,
			manifest,
			members,
		})
	}

	/// The workspace's root folder.
	pub fn root(&self) -> &Path {
		&self.root
	}

	/// The root `Cargo.toml`, the one with `[workspace]`.
	pub fn manifest(&self) -> &TomlFile {
		&self.manifest
	}

	/// The member packages, ordered by manifest path.
	pub fn members(&self) -> &[Member] {
		&self.members
	}

	/// The member whose folder is `dir`, compared after resolving `.` and `..`.
	pub fn member_at(&self, dir: &Path) -> Option<&Member> {
		let dir = normalize(dir);
		self
			.members
			.iter()
			.find(|member| normalize(member.dir()) == dir)
	}

	/// The TOML file named `name` in the root folder, such as `clippy.toml`, or None if there isn't
	/// one.
	pub fn root_toml(&self, name: &str) -> Result<Option<TomlFile>, Error> {
		TomlFile::read_if_exists(self.root.join(name))
	}
}

/// `path` with `.` dropped and each `..` taking off the part before it, without touching the
/// filesystem (so a symlink isn't followed).
pub(crate) fn normalize(path: &Path) -> PathBuf {
	let mut normal = PathBuf::new();
	for component in path.components() {
		match component {
			Component::CurDir => {}
			Component::ParentDir => {
				if !normal.pop() {
					normal.push("..");
				}
			}
			other => normal.push(other),
		}
	}
	normal
}
