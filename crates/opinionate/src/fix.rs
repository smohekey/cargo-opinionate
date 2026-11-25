use super::Edit;

/// A change that resolves a diagnostic: one or more edits, applied together or not at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
	/// What the fix does, e.g. "inherit `edition` from the workspace".
	pub message: String,
	pub safety: Safety,
	pub edits: Vec<Edit>,
}

/// Whether a fix keeps the project building and behaving the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Safety {
	/// Behaviour is unchanged; `fix` applies it.
	Safe,
	/// Behaviour may change (a different edition, new lints); only `fix --unsafe-fixes` applies it.
	Unsafe,
}

impl Fix {
	pub fn new(safety: Safety, message: impl Into<String>, edits: Vec<Edit>) -> Self {
		Self {
			message: message.into(),
			safety,
			edits,
		}
	}
}
