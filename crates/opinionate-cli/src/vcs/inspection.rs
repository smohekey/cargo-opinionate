use std::{
	collections::HashMap,
	path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use opinionate::{Member, Workspace};

use super::{Git, Index, Status, display_path};
use crate::VcsState;

/// The containing repository's state and the warnings Git emitted while reading it.
pub(crate) fn state(workspace: &Workspace) -> Result<(VcsState, Vec<String>)> {
	let root = workspace.root().canonicalize()?;
	let mut git = Git::default();
	let Some(top) = git.discover(&root)? else {
		return Ok((VcsState::Untracked, git.warnings));
	};
	let mut known = HashMap::from([(top.clone(), Index::read(&mut git, &top)?)]);
	let (mut outside, mut nested, mut covered) = (Vec::new(), Vec::new(), Vec::new());
	for folder in std::iter::once(workspace.root()).chain(workspace.members().iter().map(Member::dir))
	{
		let folder = folder.canonicalize()?;
		if !folder.starts_with(&top) {
			outside.push(relative(&folder, &root));
		} else if in_other_repository(&mut git, &top, &folder, &mut known)? {
			nested.push(relative(&folder, &root));
		} else {
			covered.push(folder);
		}
	}
	// Include untracked files even when status.showUntrackedFiles is disabled. Let Git apply its
	// effective submodule ignore settings, as an ordinary git status would.
	let status = Status::parse(&git.read(
		&top,
		&["status", "--porcelain=v1", "-z", "--untracked-files=all"],
	)?)?;
	let index = &known[&top];
	let ignored: Vec<_> = covered
		.iter()
		.filter(|folder| index.is_ignored(folder.strip_prefix(&top).unwrap(), &status))
		.map(|folder| relative(folder, &root))
		.collect();
	let count = workspace.members().len() + 1;
	let state = if ignored.len() == count {
		VcsState::Ignored {
			repository: display_path(top.as_os_str().as_encoded_bytes()),
		}
	} else if !outside.is_empty() || !nested.is_empty() || !ignored.is_empty() {
		VcsState::OutsideWorkTree {
			outside,
			nested,
			ignored,
		}
	} else if status.changes.is_empty() {
		VcsState::Clean
	} else {
		VcsState::Dirty(status.changes)
	};
	Ok((state, git.warnings))
}

/// Each repository between `folder` and `top` must be a gitlink in its parent's index. Discover
/// their roots through Git, including linked worktrees and submodules with a .git file.
fn in_other_repository(
	git: &mut Git,
	top: &Path,
	folder: &Path,
	known: &mut HashMap<PathBuf, Index>,
) -> Result<bool> {
	let mut child = git
		.discover(folder)?
		.context("Git lost the containing repository")?;
	while child != top {
		let Some(above) = child.parent() else {
			return Ok(true);
		};
		let Some(parent) = git.discover(above)? else {
			return Ok(true);
		};
		if !parent.starts_with(top) || parent == child {
			return Ok(true);
		}
		if !known.contains_key(&parent) {
			known.insert(parent.clone(), Index::read(git, &parent)?);
		}
		if !known[&parent]
			.gitlinks
			.iter()
			.any(|link| parent.join(link) == child)
		{
			return Ok(true);
		}
		child = parent;
	}
	Ok(false)
}

/// Render a relative path only after all repository comparisons have used native paths.
fn relative(path: &Path, base: &Path) -> String {
	let path: Vec<_> = path.components().collect();
	let base: Vec<_> = base.components().collect();
	let common = path.iter().zip(&base).take_while(|(a, b)| a == b).count();
	let relative: PathBuf = std::iter::repeat_n(std::ffi::OsStr::new(".."), base.len() - common)
		.chain(path[common..].iter().map(|component| component.as_os_str()))
		.collect();
	if relative.as_os_str().is_empty() {
		".".into()
	} else {
		display_path(relative.as_os_str().as_encoded_bytes())
	}
}
