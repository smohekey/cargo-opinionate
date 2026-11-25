//! `cargo opinionate`: an opinionated linter for rust, with the house ruleset.

use std::process::ExitCode;

fn main() -> ExitCode {
	opinionate_cli::main([opinionate_house::ruleset()])
}
