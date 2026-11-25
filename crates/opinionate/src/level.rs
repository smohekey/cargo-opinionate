use std::fmt;

/// How a rule's findings are treated, as with rustc's lint levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
	/// The rule doesn't run.
	Allow,
	/// Findings are reported, and don't fail `check`.
	Warn,
	/// Findings are reported, and fail `check`.
	Deny,
}

impl Level {
	/// The level a config names: `allow`, `warn` or `deny`.
	pub fn parse(name: &str) -> Option<Self> {
		match name {
			"allow" => Some(Self::Allow),
			"warn" => Some(Self::Warn),
			"deny" => Some(Self::Deny),
			_ => None,
		}
	}

	/// The level's name, as a config writes it.
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Allow => "allow",
			Self::Warn => "warn",
			Self::Deny => "deny",
		}
	}
}

impl fmt::Display for Level {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(self.as_str())
	}
}
