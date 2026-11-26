use std::{ops::Range, path::PathBuf};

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
	/// The one file excepted, written relative to the workspace root and kept resolved against it;
	/// None excepts the package's findings in every file.
	pub file: Option<PathBuf>,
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
			&& self.file.as_deref().is_none_or(|file| {
				diagnostic
					.span
					.as_ref()
					.is_some_and(|span| super::normalize(&span.file) == file)
			})
	}
}

#[cfg(test)]
mod tests {
	use std::path::Path;

	use crate::{Config, Diagnostic, Span, TomlFile};

	fn config(text: &str) -> Config {
		Config::parse(&TomlFile::parse("/ws/opinionate.toml", text.to_owned()).unwrap()).unwrap()
	}

	fn diagnostic(file: &str) -> Diagnostic {
		let mut diagnostic = Diagnostic::new("found")
			.at(Some(Span::new(file, 0..1)))
			.package("b");
		diagnostic.rule = "house::grouped-imports".to_owned();
		diagnostic
	}

	#[test]
	fn a_file_is_relative_to_the_workspace_root_and_matches_only_there() {
		let config = config(
			r#"
[[exceptions]]
rule = "house::grouped-imports"
package = "b"
file = "crates/b/src/lib.rs"
reason = "Generated."
"#,
		);
		let exception = &config.exceptions()[0];
		assert_eq!(
			exception.file.as_deref(),
			Some(Path::new("/ws/crates/b/src/lib.rs"))
		);
		assert!(exception.matches(&diagnostic("/ws/crates/b/src/lib.rs")));
		assert!(exception.matches(&diagnostic("/ws/crates/b/src/../src/lib.rs")));
		assert!(!exception.matches(&diagnostic("/ws/crates/b/src/other.rs")));
		assert!(!exception.matches(&Diagnostic {
			span: None,
			..diagnostic("/ws/crates/b/src/lib.rs")
		}));
	}

	#[test]
	fn without_a_file_every_file_matches() {
		let config = config(
			r#"
[[exceptions]]
rule = "house::grouped-imports"
package = "b"
reason = "Generated."
"#,
		);
		assert!(config.exceptions()[0].matches(&diagnostic("/ws/crates/b/src/other.rs")));
	}
}
