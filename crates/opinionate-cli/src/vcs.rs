//! Whether the work tree is clean, read with gitana's libraries in this process.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use cap_std::{ambient_authority, fs::Dir};
use gitana_config::GitConfigSource;
use gitana_file_store_local::{CapWorkDir, WorktreeFileStore};
use gitana_object::{HashAlgorithm, Sha1, Sha256};
use gitana_object_store::ObjectStore;
use gitana_repository::Repository;
use gitana_repository_layout::RepositoryLayout;
use gitana_submodule_probe::NativeSubmoduleProbe;
use gitana_worktree::{Index, OutsideAttributes, Status, WorkTree};

use opinionate::{Member, Workspace};

use super::VcsState;

/// The state of the git repository holding `workspace`, if there is one, and the warnings git would
/// print while reading its status (about its submodules' `.gitmodules`, say).
pub(crate) fn state(workspace: &Workspace) -> Result<(VcsState, Vec<String>)> {
	let runtime = tokio::runtime::Builder::new_current_thread()
		.build()
		.context("couldn't start the runtime that reads the git status")?;
	// The folders `fix` may write in: the root (its manifest, clippy.toml) and each member's.
	let folders = std::iter::once(workspace.root())
		.chain(workspace.members().iter().map(Member::dir))
		.map(|folder| {
			folder
				.canonicalize()
				.unwrap_or_else(|_| folder.to_path_buf())
		})
		.collect::<Vec<_>>();
	runtime.block_on(read(workspace.root(), &folders))
}

async fn read(root: &Path, written: &[PathBuf]) -> Result<(VcsState, Vec<String>)> {
	let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
	let root = root.as_path();
	let Some(layout) = gitana_repository_layout::try_discover(root).await? else {
		return Ok((VcsState::Untracked, Vec::new()));
	};
	let Some(top) = layout.worktree_root.clone() else {
		bail!(
			"the repository at {} has no work tree",
			layout.git_dir.display()
		);
	};
	let folders = Folders::open(&layout, &top)?;
	match object_format(&layout, &folders).await? {
		Format::Sha256 => status::<Sha256>(layout, top, folders, root, written).await,
		Format::Sha1 => status::<Sha1>(layout, top, folders, root, written).await,
	}
}

/// A repository's folders, opened once.
struct Folders {
	common: Dir,
	git: Dir,
	work: Dir,
}

impl Folders {
	/// The folders of the repository `layout` describes, checked out at `work`.
	fn open(layout: &RepositoryLayout, work: &Path) -> Result<Self> {
		Ok(Self {
			common: open(&layout.common_dir)?,
			git: open(&layout.git_dir)?,
			work: open(work)?,
		})
	}
}

/// The object formats gitana reads.
enum Format {
	Sha1,
	Sha256,
}

/// The object format of the repository `layout` describes, read from its config file alone, as git
/// reads `extensions.*`.
async fn object_format(layout: &RepositoryLayout, folders: &Folders) -> Result<Format> {
	let local = gitana_config_native::read_file_at(
		folders.common.try_clone()?,
		Path::new("config"),
		&layout.common_dir.join("config"),
	)
	.await?;
	let config = GitConfigSource::parse(&String::from_utf8_lossy(&local.unwrap_or_default()))
		.context("the repository's config can't be read")?;
	match config.get_string("extensions", None, "objectformat") {
		Some(format) if format.eq_ignore_ascii_case("sha256") => Ok(Format::Sha256),
		Some(format) if !format.eq_ignore_ascii_case("sha1") => {
			bail!("the repository's object format, {format}, isn't one gitana reads")
		}
		_ => Ok(Format::Sha1),
	}
}

async fn status<H: HashAlgorithm>(
	layout: RepositoryLayout,
	top: PathBuf,
	folders: Folders,
	root: &Path,
	written: &[PathBuf],
) -> Result<(VcsState, Vec<String>)> {
	let Folders { common, git, work } = folders;
	let config = gitana_config_native::for_worktree_at(
		common.try_clone()?,
		git.try_clone()?,
		&layout.common_dir,
		&layout.git_dir,
	)
	.await?;
	let excludes = gitana_config_native::excludes_file_at(&config, work.try_clone()?, &top).await?;
	let attributes =
		gitana_config_native::attributes_files_at(&config, work.try_clone()?, &top).await?;
	// The status looks inside submodules, at any depth, as git's does, with each one's own ignore
	// settings.
	let probe = Arc::new(NativeSubmoduleProbe::<H>::new(
		layout.clone(),
		config.clone(),
	));
	let mut repository = Repository::new(ObjectStore::new(WorktreeFileStore::new(common, git)));
	repository.set_effective_config(config);
	let tree: WorkTree<_, _, H> = WorkTree::new_located(
		repository,
		CapWorkDir::from_dir(work),
		layout.git_dir.clone(),
		top.clone(),
	)
	.with_outside_attributes(OutsideAttributes {
		system: attributes.system,
		global: attributes.global,
	})
	.with_submodule_probe(probe.clone());
	// The status refuses what git's does (a bad `diff.ignoreSubmodules`), and a sparse index, whose
	// folder entries gitana doesn't unfold, in this repository or a submodule.
	let index = tree.load_index().await?;
	// The status doesn't cover a folder outside the work tree, or one in another repository inside
	// it, unless that repository is a submodule.
	let mut known = HashMap::from([(top.clone(), gitlinks(&index))]);
	let (mut outside, mut nested, mut covered) = (Vec::new(), Vec::new(), Vec::new());
	for folder in written {
		if !folder.starts_with(&top) {
			outside.push(relative(folder, root));
		} else if in_other_repository(&top, folder, &mut known).await? {
			nested.push(relative(folder, root));
		} else {
			covered.push(folder);
		}
	}
	let status = tree.status(excludes.as_deref()).await?;
	// A folder the repository ignores, nothing in it tracked nor listed as untracked, is as good as
	// outside version control: the repository's changes elsewhere are nothing to do with it.
	let ignored: Vec<String> = covered
		.into_iter()
		.filter(|folder| is_ignored(&git_relative(folder, &top), &index, &status))
		.map(|folder| relative(folder, root))
		.collect();
	if !written.is_empty() && ignored.len() == written.len() {
		return Ok((
			VcsState::Ignored {
				repository: top.display().to_string(),
			},
			Vec::new(),
		));
	}
	if !outside.is_empty() || !nested.is_empty() || !ignored.is_empty() {
		return Ok((
			VcsState::OutsideWorkTree {
				outside,
				nested,
				ignored,
			},
			Vec::new(),
		));
	}
	let state = if status.changed.is_empty() && status.untracked.is_empty() {
		VcsState::Clean
	} else {
		VcsState::Dirty(status.porcelain_v1().lines().map(str::to_owned).collect())
	};
	Ok((state, probe.warnings()))
}

/// Whether `folder`, in the work tree at `top`, is in a repository nested inside it that isn't one of
/// its submodules: whether a folder on the way down from `top` has a `.git` and isn't a gitlink in
/// the index of the repository it's in. A submodule's own submodules are in its index, so it looks
/// at every depth. `known` holds the gitlinks of each repository read so far, by work tree, `top`'s
/// included.
async fn in_other_repository(
	top: &Path,
	folder: &Path,
	known: &mut HashMap<PathBuf, Vec<String>>,
) -> Result<bool> {
	let Ok(inside) = folder.strip_prefix(top) else {
		return Ok(false);
	};
	let (mut repository, mut path) = (top.to_path_buf(), top.to_path_buf());
	for component in inside.components() {
		path.push(component);
		if !path.join(".git").exists() {
			continue;
		}
		let gitlink = relative(&path, &repository);
		if !known
			.get(&repository)
			.is_some_and(|gitlinks| gitlinks.contains(&gitlink))
		{
			return Ok(true);
		}
		if !known.contains_key(&path) {
			let gitlinks = gitlinks_at(&path).await?;
			known.insert(path.clone(), gitlinks);
		}
		repository = path.clone();
	}
	Ok(false)
}

/// The gitlinks in the index of the submodule checked out at `mount`.
async fn gitlinks_at(mount: &Path) -> Result<Vec<String>> {
	let layout = gitana_repository_layout::inspect_root(mount)
		.await
		.with_context(|| format!("couldn't open the submodule at {}", mount.display()))?;
	let folders = Folders::open(&layout, mount)?;
	match object_format(&layout, &folders).await? {
		Format::Sha256 => gitlinks_in::<Sha256>(&layout, mount, folders).await,
		Format::Sha1 => gitlinks_in::<Sha1>(&layout, mount, folders).await,
	}
}

async fn gitlinks_in<H: HashAlgorithm>(
	layout: &RepositoryLayout,
	mount: &Path,
	folders: Folders,
) -> Result<Vec<String>> {
	let Folders { common, git, work } = folders;
	let tree: WorkTree<_, _, H> = WorkTree::new_located(
		Repository::new(ObjectStore::new(WorktreeFileStore::new(common, git))),
		CapWorkDir::from_dir(work),
		layout.git_dir.clone(),
		mount.to_path_buf(),
	);
	Ok(gitlinks(&tree.load_index().await?))
}

/// Whether the folder at `path` (from the top of the work tree, `/`-separated) is ignored: it's below
/// the top, nothing in it is in `index` (nor is it in a submodule), and `status` lists nothing
/// untracked in it or around it.
/// gitana has no ignore query of its own, but a folder holding a manifest is in one list or the
/// other unless the repository ignores it.
fn is_ignored<H: HashAlgorithm>(path: &[u8], index: &Index<H>, status: &Status) -> bool {
	if path.is_empty() {
		return false;
	}
	let inside =
		|entry: &[u8]| entry == path || entry.starts_with(path) && entry.get(path.len()) == Some(&b'/');
	// A folder in a submodule is under the gitlink above it, which the status looks inside.
	let tracked = index.entries.iter().any(|entry| {
		let entry_path = entry.path.as_bytes();
		inside(entry_path)
			|| entry.mode & 0o170000 == 0o160000
				&& path.starts_with(entry_path)
				&& path.get(entry_path.len()) == Some(&b'/')
	});
	let untracked = status.untracked.iter().any(|entry| {
		let entry_path = entry.path.as_bytes();
		inside(entry_path)
			|| entry.directory
				&& path.starts_with(entry_path)
				&& path.get(entry_path.len()) == Some(&b'/')
	});
	!tracked && !untracked
}

/// `folder`, inside the work tree at `top`, as a git path: `/`-separated, from the top.
fn git_relative(folder: &Path, top: &Path) -> Vec<u8> {
	folder
		.strip_prefix(top)
		.unwrap_or(folder)
		.components()
		.map(|component| component.as_os_str().to_string_lossy().into_owned())
		.collect::<Vec<_>>()
		.join("/")
		.into_bytes()
}

/// The paths of the gitlinks (submodules) in `index`.
fn gitlinks<H: HashAlgorithm>(index: &Index<H>) -> Vec<String> {
	index
		.entries
		.iter()
		.filter(|entry| entry.mode & 0o170000 == 0o160000)
		.map(|entry| String::from_utf8_lossy(entry.path.as_bytes()).into_owned())
		.collect()
}

fn open(path: &Path) -> Result<Dir> {
	Dir::open_ambient_dir(path, ambient_authority())
		.with_context(|| format!("couldn't open {}", path.display()))
}

/// `path` relative to `base`, both absolute, as `/`-separated text (`..` to go up).
fn relative(path: &Path, base: &Path) -> String {
	let path: Vec<_> = path.components().collect();
	let base: Vec<_> = base.components().collect();
	let common = path.iter().zip(&base).take_while(|(a, b)| a == b).count();
	let mut parts: Vec<String> = base[common..].iter().map(|_| "..".to_owned()).collect();
	parts.extend(
		path[common..]
			.iter()
			.map(|component| component.as_os_str().to_string_lossy().into_owned()),
	);
	if parts.is_empty() {
		".".to_owned()
	} else {
		parts.join("/")
	}
}
