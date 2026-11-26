use std::sync::Arc;

use super::{Diagnostic, Error, Exception, Level};

/// What a check found: the diagnostics no exception covers, and the exceptions that covered nothing.
#[derive(Clone, Debug, Default)]
pub struct Findings {
	pub diagnostics: Vec<Diagnostic>,
	/// Exceptions in the config that matched no diagnostic: stale, or mistyped.
	pub unmatched: Vec<Exception>,
	/// Why the Rust source couldn't be read, when a rule needed it: a file that can't be read or
	/// isn't UTF-8. The rules that needed it found nothing, so the check is incomplete.
	pub source_error: Option<Arc<Error>>,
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
