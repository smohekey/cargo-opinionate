use std::{path::PathBuf, process::ExitCode};

use opinionate::{Config, Linter, Ruleset, Workspace};

use crate::{FAILED, MessageFormat, Output};

/// `cargo opinionate rules`.
#[derive(clap::Args)]
pub(crate) struct RulesArgs {
	/// Path to Cargo.toml of the workspace whose opinionate.toml sets the levels shown; by default
	/// the workspace containing the current folder, if there is one.
	#[arg(long, value_name = "PATH")]
	manifest_path: Option<PathBuf>,
}

impl RulesArgs {
	pub(crate) fn run(self, rulesets: Vec<Ruleset>) -> ExitCode {
		let mut output = Output::new(MessageFormat::Human);
		// Outside a workspace there's no config, and the defaults are what apply; a workspace that
		// can't be loaded is an error, not a reason to show levels that may not be its own.
		let config = if self.manifest_path.is_none() && !in_a_package() {
			Ok(Config::default())
		} else {
			Workspace::load(self.manifest_path.as_deref())
				.and_then(|workspace| Config::load(workspace.root()))
		};
		let linter = match config.and_then(|config| Linter::new(rulesets, config)) {
			Ok(linter) => linter,
			Err(error) => {
				output.error(&error);
				return ExitCode::from(FAILED);
			}
		};
		let rules = linter.rules();
		let width = rules.iter().map(|rule| rule.id.len()).max().unwrap_or(0);
		for rule in rules {
			let level = if rule.level == rule.default_level {
				rule.level.to_string()
			} else {
				format!("{} (default {})", rule.level, rule.default_level)
			};
			println!("{:width$}  {:<5}  {}", rule.id, level, rule.summary);
		}
		ExitCode::SUCCESS
	}
}

/// Whether the current folder, or a folder above it, has a `Cargo.toml`, as cargo looks for one.
fn in_a_package() -> bool {
	std::env::current_dir().is_ok_and(|dir| {
		dir
			.ancestors()
			.any(|folder| folder.join("Cargo.toml").is_file())
	})
}
