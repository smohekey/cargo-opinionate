use clap::{Parser, Subcommand};

use super::{CheckArgs, FixArgs, RulesArgs};

/// The command line as cargo passes it: cargo runs `cargo opinionate …` as
/// `cargo-opinionate opinionate …`, so it's parsed as `cargo` with an `opinionate` subcommand.
#[derive(Parser)]
#[command(name = "cargo", bin_name = "cargo")]
pub(crate) enum Cargo {
	/// An opinionated linter for rust.
	#[command(version)]
	Opinionate(Opinionate),
}

#[derive(clap::Args)]
pub(crate) struct Opinionate {
	#[command(subcommand)]
	pub(crate) command: Command,
}

#[derive(Subcommand)]
pub(crate) enum Command {
	/// Check the workspace against the rules.
	Check(CheckArgs),
	/// Apply the rules' fixes, then report what's left.
	Fix(FixArgs),
	/// List the rules, with the level each runs at.
	Rules(RulesArgs),
}
