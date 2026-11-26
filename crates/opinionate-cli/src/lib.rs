//! The command line of `cargo-opinionate`: `cargo opinionate check`, `fix` and `rules`.
//!
//! A binary bundles the rulesets it wants and hands them to [`main`]:
//!
//! ```no_run
//! fn main() -> std::process::ExitCode {
//!     opinionate_cli::main([/* opinionate_house::ruleset(), your own… */])
//! }
//! ```

mod apply;
mod cargo;
mod command;
mod folders;
mod message_format;
mod output;
mod rustfmt;
mod sources;
mod vcs;
mod vcs_state;
mod workspace_args;

use std::process::ExitCode;

use clap::Parser;
use opinionate::{Config, Error, Linter, Ruleset, Workspace};

use self::cargo::{Cargo, Command};
pub(crate) use self::{
	command::{CheckArgs, FixArgs, RulesArgs},
	folders::Folders,
	message_format::MessageFormat,
	output::Output,
	rustfmt::format_files,
	sources::Sources,
	vcs_state::VcsState,
	workspace_args::WorkspaceArgs,
};

/// Exit code: a deny-level diagnostic remains.
const DENIED: u8 = 1;
/// Exit code: a usage, config or tool error.
const FAILED: u8 = 2;

/// Run `cargo opinionate` with `rulesets`, and say how it went.
pub fn main(rulesets: impl IntoIterator<Item = Ruleset>) -> ExitCode {
	let Cargo::Opinionate(opinionate) = Cargo::parse();
	let rulesets: Vec<Ruleset> = rulesets.into_iter().collect();
	match opinionate.command {
		Command::Check(args) => args.run(rulesets),
		Command::Fix(args) => args.run(rulesets),
		Command::Rules(args) => args.run(rulesets),
	}
}

/// The workspace `args` names, and a linter for `rulesets` under its config.
pub(crate) fn load(
	args: &WorkspaceArgs,
	rulesets: Vec<Ruleset>,
) -> Result<(Workspace, Linter), Error> {
	let workspace = Workspace::load(args.manifest_path.as_deref())?;
	let config = Config::load(workspace.root())?;
	let linter = Linter::new(rulesets, config)?;
	Ok((workspace, linter))
}
