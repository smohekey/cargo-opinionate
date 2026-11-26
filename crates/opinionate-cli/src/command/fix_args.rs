use std::{collections::BTreeMap, path::PathBuf, process::ExitCode};

use opinionate::{Ruleset, Workspace};

use crate::{DENIED, FAILED, Output, VcsState, WorkspaceArgs, apply, load, vcs};

/// The most times `fix` checks and fixes again, for fixes that had to wait for another's edits
/// (several moving dependencies to the same place in the root manifest, say). It stops sooner, as
/// soon as a round has nothing left to apply. A round reloads the workspace and, when a source rule
/// runs, reparses its Rust source and checks it again: about a second for gitana's 670 files, in a
/// release build (measured 2026-11-26).
const ROUNDS: usize = 100;

/// `cargo opinionate fix`.
#[derive(clap::Args)]
pub(crate) struct FixArgs {
	#[command(flatten)]
	workspace: WorkspaceArgs,
	/// Also apply fixes that change behaviour, such as a different edition or new lints.
	#[arg(long)]
	unsafe_fixes: bool,
	/// Fix even if the work tree has uncommitted changes.
	#[arg(long)]
	allow_dirty: bool,
	/// Fix even if the workspace isn't under version control.
	#[arg(long)]
	allow_no_vcs: bool,
}

impl FixArgs {
	pub(crate) fn run(self, rulesets: Vec<Ruleset>) -> ExitCode {
		let mut output = Output::new(self.workspace.message_format);
		let (mut workspace, linter) = match load(&self.workspace, rulesets) {
			Ok(loaded) => loaded,
			Err(error) => {
				output.error(&error);
				return ExitCode::from(FAILED);
			}
		};
		if let Err((message, notes)) = self.may_write(&workspace, &mut output) {
			output.failure(&message, &notes);
			return ExitCode::from(FAILED);
		}
		let mut fixed: BTreeMap<PathBuf, usize> = BTreeMap::new();
		for _ in 0..ROUNDS {
			let findings = linter.check(&workspace);
			// With source a rule couldn't read, what it would fix is unknown; nothing more is written.
			if let Some(error) = &findings.source_error {
				output.fixed(&fixed);
				output.error(error);
				return ExitCode::from(FAILED);
			}
			let chosen = apply::choose(&findings.diagnostics, self.unsafe_fixes);
			if chosen.is_empty() {
				break;
			}
			match apply::apply(&chosen) {
				Ok(counts) => {
					for (file, count) in counts {
						*fixed.entry(file).or_default() += count;
					}
				}
				Err(error) => {
					output.fixed(&fixed);
					output.failure(&format!("couldn't write a fix: {error}"), &[]);
					return ExitCode::from(FAILED);
				}
			}
			workspace = match Workspace::load(self.workspace.manifest_path.as_deref()) {
				Ok(workspace) => workspace,
				Err(error) => {
					output.fixed(&fixed);
					output.error(&error);
					return ExitCode::from(FAILED);
				}
			};
		}
		// The Rust files fixed are formatted as `cargo fmt` would, and the workspace read again for the
		// last check, since they changed again.
		if fixed
			.keys()
			.any(|file| file.extension().is_some_and(|extension| extension == "rs"))
		{
			for warning in crate::format_files(fixed.keys(), &workspace) {
				output.warning(&warning);
			}
			workspace = match Workspace::load(self.workspace.manifest_path.as_deref()) {
				Ok(workspace) => workspace,
				Err(error) => {
					output.fixed(&fixed);
					output.error(&error);
					return ExitCode::from(FAILED);
				}
			};
		}
		output.fixed(&fixed);
		let findings = linter.check(&workspace);
		output.findings(&findings, linter.config());
		output.summary(&findings);
		if let Some(error) = &findings.source_error {
			output.error(error);
			return ExitCode::from(FAILED);
		}
		if findings.denied() {
			ExitCode::from(DENIED)
		} else {
			ExitCode::SUCCESS
		}
	}

	/// Whether version control allows `fix` to write, given the flags; why not if it doesn't. The
	/// warnings git would print while reading the status go to `output`.
	fn may_write(
		&self,
		workspace: &Workspace,
		output: &mut Output,
	) -> Result<(), (String, Vec<String>)> {
		if self.allow_dirty && self.allow_no_vcs {
			return Ok(());
		}
		let state = vcs::state(workspace).map(|(state, warnings)| {
			for warning in &warnings {
				output.warning(warning);
			}
			state
		});
		match state {
			Ok(VcsState::Untracked) if !self.allow_no_vcs => Err((
				format!(
					"no git repository holds the workspace at {}",
					workspace.root().display()
				),
				vec![
					"`fix` rewrites files, so it wants them in version control first; pass \
					 `--allow-no-vcs` to fix anyway"
						.into(),
				],
			)),
			Ok(VcsState::Ignored { repository }) if !self.allow_no_vcs => Err((
				format!(
					"the git repository at {repository} ignores the workspace at {}",
					workspace.root().display()
				),
				vec![
					"`fix` rewrites files, so it wants them in version control first; pass \
					 `--allow-no-vcs` to fix anyway"
						.into(),
				],
			)),
			Ok(VcsState::Dirty(files)) if !self.allow_dirty => {
				let mut notes = vec![
					"`fix` rewrites files, so it wants the work tree clean first; commit or stash \
					 the changes, or pass `--allow-dirty` to fix anyway"
						.to_owned(),
				];
				notes.extend(files.into_iter().map(|file| format!("changed: {file}")));
				Err(("the work tree has uncommitted changes".into(), notes))
			}
			Ok(VcsState::OutsideWorkTree {
				outside,
				nested,
				ignored,
			}) if !self.allow_dirty => {
				let mut notes = vec![
					"`fix` wants every file it rewrites in a clean work tree first; pass \
					 `--allow-dirty` to fix anyway"
						.to_owned(),
				];
				notes.extend(
					outside
						.into_iter()
						.map(|folder| format!("outside: {folder}")),
				);
				notes.extend(
					nested
						.into_iter()
						.map(|folder| format!("in another repository: {folder}")),
				);
				notes.extend(
					ignored
						.into_iter()
						.map(|folder| format!("ignored by the repository: {folder}")),
				);
				Err((
					"part of the workspace is outside the git work tree `fix` checks".into(),
					notes,
				))
			}
			Ok(_) => Ok(()),
			// The status couldn't be read, but a dirty tree is allowed anyway, and getting as far as
			// an error means there is a repository.
			Err(_) if self.allow_dirty => Ok(()),
			Err(error) => Err((
				"couldn't read the git status of the work tree".into(),
				vec![
					format!("{error:#}"),
					"pass `--allow-dirty` to fix anyway".into(),
				],
			)),
		}
	}
}
