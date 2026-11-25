use std::process::ExitCode;

use opinionate::Ruleset;

use crate::{DENIED, FAILED, Output, WorkspaceArgs, load};

/// `cargo opinionate check`.
#[derive(clap::Args)]
pub(crate) struct CheckArgs {
	#[command(flatten)]
	workspace: WorkspaceArgs,
}

impl CheckArgs {
	pub(crate) fn run(self, rulesets: Vec<Ruleset>) -> ExitCode {
		let mut output = Output::new(self.workspace.message_format);
		let (workspace, linter) = match load(&self.workspace, rulesets) {
			Ok(loaded) => loaded,
			Err(error) => {
				output.error(&error);
				return ExitCode::from(FAILED);
			}
		};
		let findings = linter.check(&workspace);
		output.findings(&findings, linter.config());
		output.summary(&findings);
		if findings.denied() {
			ExitCode::from(DENIED)
		} else {
			ExitCode::SUCCESS
		}
	}
}
