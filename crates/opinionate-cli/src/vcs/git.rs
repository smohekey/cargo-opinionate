use std::{
	fs,
	io::ErrorKind,
	path::{Path, PathBuf},
	process::{Command, Output, Stdio},
};

use anyhow::{Context, Result, bail, ensure};

use super::path_from_bytes;

/// One inspection, retaining warnings without making Git's stdout part of the diagnostics.
#[derive(Default)]
pub(super) struct Git {
	pub(super) warnings: Vec<String>,
}

impl Git {
	fn run(&mut self, dir: &Path, args: &[&str]) -> Result<Output> {
		let mut command = Command::new("git");
		command.args(args).current_dir(dir).stdin(Stdio::null());
		// Inspect the workspace on disk, not a repository or alternate index inherited from a hook
		// or an agent's launcher. Keep Git's normal configuration, including submodule settings.
		for key in [
			"GIT_DIR",
			"GIT_WORK_TREE",
			"GIT_COMMON_DIR",
			"GIT_INDEX_FILE",
			"GIT_PREFIX",
			"GIT_OBJECT_DIRECTORY",
			"GIT_ALTERNATE_OBJECT_DIRECTORIES",
			"GIT_NAMESPACE",
			"GIT_CEILING_DIRECTORIES",
			"GIT_DISCOVERY_ACROSS_FILESYSTEM",
			"GIT_IMPLICIT_WORK_TREE",
			"GIT_SHALLOW_FILE",
			"GIT_GRAFT_FILE",
			"GIT_GLOB_PATHSPECS",
			"GIT_NOGLOB_PATHSPECS",
			"GIT_ICASE_PATHSPECS",
		] {
			command.env_remove(key);
		}
		command
			.env("GIT_OPTIONAL_LOCKS", "0")
			.env("GIT_LITERAL_PATHSPECS", "1");
		command
			.output()
			.context("couldn't run Git; install Git and make sure `git` is on PATH")
	}

	pub(super) fn read(&mut self, dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
		let output = self.run(dir, args)?;
		self.checked(output, args[0])
	}

	fn checked(&mut self, output: Output, command: &str) -> Result<Vec<u8>> {
		let stderr = String::from_utf8_lossy(&output.stderr);
		if !output.status.success() {
			bail!(
				"git {command} failed ({}): {}",
				output.status,
				stderr.trim()
			);
		}
		for line in stderr.lines().filter(|line| !line.is_empty()) {
			let warning = line.strip_prefix("warning: ").unwrap_or(line).to_owned();
			if !self.warnings.contains(&warning) {
				self.warnings.push(warning);
			}
		}
		Ok(output.stdout)
	}

	pub(super) fn discover(&mut self, dir: &Path) -> Result<Option<PathBuf>> {
		let output = self.run(dir, &["rev-parse", "--show-toplevel"])?;
		// Git uses 128 for both no repository and fatal errors. A repository marker (a file,
		// directory or broken symlink) makes a discovery failure an error, never "untracked".
		if output.status.code() == Some(128) && !has_repository_marker(dir)? {
			return Ok(None);
		}
		let bytes = self.checked(output, "rev-parse")?;
		let path = bytes
			.strip_suffix(b"\n")
			.context("Git returned no repository root")?;
		#[cfg(windows)]
		let path = path.strip_suffix(b"\r").unwrap_or(path);
		let path = path_from_bytes(path)?;
		ensure!(
			path.is_absolute(),
			"Git returned a relative repository root"
		);
		Ok(Some(
			path
				.canonicalize()
				.context("couldn't resolve Git's repository root")?,
		))
	}
}

fn has_repository_marker(dir: &Path) -> Result<bool> {
	for ancestor in dir.ancestors() {
		match fs::symlink_metadata(ancestor.join(".git")) {
			Ok(_) => return Ok(true),
			Err(error) if error.kind() == ErrorKind::NotFound => {}
			Err(error) => return Err(error.into()),
		}
		// A bare repository has no .git entry. It must not be treated as an untracked folder.
		if ancestor.join("HEAD").try_exists()? && ancestor.join("objects").try_exists()? {
			return Ok(true);
		}
	}
	Ok(false)
}
