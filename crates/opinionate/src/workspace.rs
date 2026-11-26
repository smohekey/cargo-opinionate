use std::{
	collections::HashMap,
	path::{Component, Path, PathBuf},
	sync::{Arc, OnceLock},
};

use cargo_metadata::MetadataCommand;

use super::{Error, Member, SourceTree, TomlFile};

/// A cargo workspace: its root manifest and its members' manifests, as found by `cargo metadata`,
/// and, read the first time a rule asks, their Rust source.
#[derive(Clone, Debug)]
pub struct Workspace {
	root: PathBuf,
	manifest: TomlFile,
	members: Vec<Member>,
	sources: OnceLock<Result<Arc<SourceTree>, Arc<Error>>>,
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
		let packages = metadata.workspace_packages();
		// Each member's folder and its library's crate name, which path dependencies on it are seen by.
		let libraries: HashMap<PathBuf, String> = packages
			.iter()
			.filter_map(|package| {
				let dir = package.manifest_path.parent()?.as_std_path().to_path_buf();
				let library = super::targets_of(package, &HashMap::new())
					.into_iter()
					.find(super::Target::is_library)?;
				Some((dir, library.name().to_owned()))
			})
			.collect();
		let mut members = packages
			.into_iter()
			.map(|package| {
				Ok(Member::new(
					package.name.to_string(),
					package.version.to_string(),
					TomlFile::read(package.manifest_path.as_std_path())?,
					super::targets_of(package, &libraries),
				))
			})
			.collect::<Result<Vec<_>, Error>>()?;
		members.sort_by(|a, b| a.manifest().path().cmp(b.manifest().path()));
		Ok(Self {
			root,
			manifest,
			members,
			sources: OnceLock::new(),
		})
	}

	/// The members' Rust source: a crate for each target, its modules and their files. Read the
	/// first time it's asked for, so a run that only checks manifests never reads source; an error
	/// when a file can't be read, kept for the CLI to report.
	pub fn sources(&self) -> Result<&SourceTree, &Error> {
		match self
			.sources
			.get_or_init(|| SourceTree::load(self).map(Arc::new).map_err(Arc::new))
		{
			Ok(tree) => Ok(tree),
			Err(error) => Err(error),
		}
	}

	/// Why the source couldn't be read, if a rule asked for it and it couldn't.
	pub(crate) fn source_error(&self) -> Option<Arc<Error>> {
		match self.sources.get() {
			Some(Err(error)) => Some(Arc::clone(error)),
			_ => None,
		}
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
