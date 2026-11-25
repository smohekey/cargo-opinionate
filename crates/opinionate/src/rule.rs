use super::{Level, Report, Workspace};

/// An opinion: something a workspace should or shouldn't do, checked by looking at it.
pub trait Rule: Send + Sync {
	/// The rule's id within its ruleset, in kebab-case, e.g. `workspace-lints`. Its full id, as
	/// configs and diagnostics name it, is `<ruleset>::<id>`.
	fn id(&self) -> &'static str;

	/// One line saying what the rule wants.
	fn summary(&self) -> &'static str;

	/// The level the rule runs at unless the config says otherwise.
	fn default_level(&self) -> Level {
		Level::Warn
	}

	/// Look at the workspace and report what's wrong with it.
	fn check(&self, workspace: &Workspace, report: &mut Report);
}
