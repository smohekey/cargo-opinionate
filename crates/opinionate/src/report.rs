use super::Diagnostic;

/// Where a rule puts what it finds.
#[derive(Debug, Default)]
pub struct Report {
	diagnostics: Vec<Diagnostic>,
}

impl Report {
	pub(crate) fn new() -> Self {
		Self::default()
	}

	/// Report a finding.
	pub fn emit(&mut self, diagnostic: Diagnostic) {
		self.diagnostics.push(diagnostic);
	}

	pub(crate) fn into_diagnostics(self) -> Vec<Diagnostic> {
		self.diagnostics
	}
}
