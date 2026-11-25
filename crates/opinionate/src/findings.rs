use super::{Diagnostic, Exception, Level};

/// What a check found: the diagnostics no exception covers, and the exceptions that covered nothing.
#[derive(Clone, Debug, Default)]
pub struct Findings {
	pub diagnostics: Vec<Diagnostic>,
	/// Exceptions in the config that matched no diagnostic: stale, or mistyped.
	pub unmatched: Vec<Exception>,
}

impl Findings {
	/// How many diagnostics are at `level`.
	pub fn count(&self, level: Level) -> usize {
		self
			.diagnostics
			.iter()
			.filter(|diagnostic| diagnostic.level == level)
			.count()
	}

	/// Whether any diagnostic is at deny, which fails `check`.
	pub fn denied(&self) -> bool {
		self.count(Level::Deny) > 0
	}
}
