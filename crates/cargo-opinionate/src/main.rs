//! `cargo opinionate`: an opinionated linter for rust.
//!
//! Cargo runs `cargo opinionate …` as `cargo-opinionate opinionate …`, so the command line is
//! parsed as `cargo` with a single `opinionate` subcommand.

use clap::Parser;

#[derive(Parser)]
#[command(name = "cargo", bin_name = "cargo")]
enum Cargo {
	/// An opinionated linter for rust.
	#[command(version)]
	Opinionate(Args),
}

#[derive(clap::Args)]
struct Args {}

fn main() {
	let Cargo::Opinionate(_args) = Cargo::parse();
}
