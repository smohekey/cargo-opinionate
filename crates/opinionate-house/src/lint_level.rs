use toml_edit::Item;

/// A lint level, as a `[lints]` table sets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LintLevel {
	Allow,
	Warn,
	Deny,
	Forbid,
}

impl LintLevel {
	/// The level a `[lints]` entry sets: `"warn"`, or `{ level = "warn", priority = … }`.
	pub(crate) fn of(entry: &Item) -> Option<Self> {
		let level = entry.as_str().or_else(|| {
			entry
				.as_table_like()
				.and_then(|table| table.get("level"))
				.and_then(Item::as_str)
		})?;
		match level {
			"allow" => Some(Self::Allow),
			"warn" => Some(Self::Warn),
			"deny" => Some(Self::Deny),
			"forbid" => Some(Self::Forbid),
			_ => None,
		}
	}
}
