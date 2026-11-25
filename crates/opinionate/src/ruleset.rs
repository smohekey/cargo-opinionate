use super::Rule;

/// A named group of rules, such as the `house` ruleset. A binary bundles one or more.
pub struct Ruleset {
	name: &'static str,
	rules: Vec<Box<dyn Rule>>,
}

impl Ruleset {
	/// An empty ruleset; `name` prefixes its rules' ids (`<name>::<rule>`).
	pub fn new(name: &'static str) -> Self {
		Self {
			name,
			rules: Vec::new(),
		}
	}

	/// The ruleset with `rule` added.
	#[must_use]
	pub fn with(mut self, rule: impl Rule + 'static) -> Self {
		self.rules.push(Box::new(rule));
		self
	}

	pub fn name(&self) -> &'static str {
		self.name
	}

	pub fn rules(&self) -> impl Iterator<Item = &dyn Rule> {
		self.rules.iter().map(Box::as_ref)
	}
}
