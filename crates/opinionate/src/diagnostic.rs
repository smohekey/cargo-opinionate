use super::{Fix, Level, Span};

/// A finding: what's wrong, where, and optionally how to fix it.
///
/// A rule builds one with [`Diagnostic::new`] and the builder methods, and hands it to its
/// [`Report`](super::Report); the [`Linter`](super::Linter) fills in the rule and the level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
	/// The rule's full id, e.g. `house::workspace-lints`.
	pub rule: String,
	pub level: Level,
	pub message: String,
	/// Where the problem is; None for one with no single place, like a missing file.
	pub span: Option<Span>,
	pub labels: Vec<Label>,
	pub notes: Vec<String>,
	pub help: Vec<String>,
	pub fix: Option<Fix>,
	/// The package the finding is about, for matching exceptions; None for the workspace itself.
	pub package: Option<String>,
	/// What in the package it's about (a dependency's name, a key), for matching exceptions.
	pub item: Option<String>,
}

/// A secondary place a diagnostic points at, with what to say about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
	pub span: Span,
	pub message: String,
}

impl Diagnostic {
	pub fn new(message: impl Into<String>) -> Self {
		Self {
			rule: String::new(),
			level: Level::Warn,
			message: message.into(),
			span: None,
			labels: Vec::new(),
			notes: Vec::new(),
			help: Vec::new(),
			fix: None,
			package: None,
			item: None,
		}
	}

	#[must_use]
	pub fn at(mut self, span: Option<Span>) -> Self {
		self.span = span;
		self
	}

	#[must_use]
	pub fn label(mut self, span: Span, message: impl Into<String>) -> Self {
		self.labels.push(Label {
			span,
			message: message.into(),
		});
		self
	}

	#[must_use]
	pub fn note(mut self, note: impl Into<String>) -> Self {
		self.notes.push(note.into());
		self
	}

	#[must_use]
	pub fn help(mut self, help: impl Into<String>) -> Self {
		self.help.push(help.into());
		self
	}

	#[must_use]
	pub fn fix(mut self, fix: Option<Fix>) -> Self {
		self.fix = fix;
		self
	}

	#[must_use]
	pub fn package(mut self, package: impl Into<String>) -> Self {
		self.package = Some(package.into());
		self
	}

	#[must_use]
	pub fn item(mut self, item: impl Into<String>) -> Self {
		self.item = Some(item.into());
		self
	}
}
