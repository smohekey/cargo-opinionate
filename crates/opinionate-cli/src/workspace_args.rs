use std::path::PathBuf;

use super::MessageFormat;

/// Which workspace to look at, and how to report on it.
#[derive(clap::Args)]
pub(crate) struct WorkspaceArgs {
	/// Path to Cargo.toml of the workspace, or of a package in it.
	#[arg(long, value_name = "PATH")]
	pub(crate) manifest_path: Option<PathBuf>,
	/// How to write diagnostics.
	#[arg(long, value_enum, default_value_t, value_name = "FMT")]
	pub(crate) message_format: MessageFormat,
}
