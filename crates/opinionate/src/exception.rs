use std::ops::Range;

use super::Diagnostic;

/// A deliberate exception to a rule, recorded in `opinionate.toml` with the reason for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exception {
	/// The rule's full id, e.g. `house::workspace-lints`.
	pub rule: String,
	/// The package excepted.
	pub package: String,
	/// The one dependency excepted; None excepts all the package's findings for the rule.
	pub dependency: Option<String>,
	pub reason: String,
	/// Where in `opinionate.toml` it's recorded.
	pub span: Option<Range<usize>>,
}

impl Exception {
	/// Whether the exception covers `diagnostic`.
	pub fn matches(&self, diagnostic: &Diagnostic) -> bool {
		diagnostic.rule == self.rule
			&& diagnostic.package.as_deref() == Some(self.package.as_str())
			&& self
				.dependency
				.as_deref()
				.is_none_or(|dependency| diagnostic.item.as_deref() == Some(dependency))
	}
}
