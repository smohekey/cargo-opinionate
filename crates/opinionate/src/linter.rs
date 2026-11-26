use std::collections::{BTreeSet, HashSet};

use super::{Config, Diagnostic, Error, Findings, Level, Report, Rule, Ruleset, Workspace};

/// Runs the rules of the bundled rulesets over a workspace, at the levels its config sets, leaving
/// out what its exceptions cover.
pub struct Linter {
	rulesets: Vec<Ruleset>,
	config: Config,
}

/// A rule as `cargo opinionate rules` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleInfo {
	/// The rule's full id, e.g. `house::workspace-lints`.
	pub id: String,
	pub summary: &'static str,
	pub default_level: Level,
	/// The level it runs at: the config's, or the default.
	pub level: Level,
}

impl Linter {
	/// A linter for `rulesets` under `config`; an error if the config names a rule none of the
	/// rulesets has.
	pub fn new(rulesets: impl IntoIterator<Item = Ruleset>, config: Config) -> Result<Self, Error> {
		let rulesets: Vec<Ruleset> = rulesets.into_iter().collect();
		let known = rulesets
			.iter()
			.flat_map(|set| set.rules().map(move |rule| full_id(set, rule)))
			.collect::<BTreeSet<_>>();
		config.validate(&known)?;
		Ok(Self { rulesets, config })
	}

	pub fn config(&self) -> &Config {
		&self.config
	}

	/// Every rule, in ruleset order.
	pub fn rules(&self) -> Vec<RuleInfo> {
		self
			.all_rules()
			.map(|(id, rule)| RuleInfo {
				level: self.level(&id, rule),
				id,
				summary: rule.summary(),
				default_level: rule.default_level(),
			})
			.collect()
	}

	/// Check `workspace` with every rule that isn't at allow.
	pub fn check(&self, workspace: &Workspace) -> Findings {
		let exceptions = self.config.exceptions();
		let mut matched = vec![false; exceptions.len()];
		let mut diagnostics = Vec::new();
		// A file shared by several crates (a `tests/support/mod.rs`) is checked in each; it's
		// reported once.
		let mut seen = HashSet::new();
		for (id, rule) in self.all_rules() {
			let level = self.level(&id, rule);
			if level == Level::Allow {
				// Exceptions to a rule that's off are moot, not unmatched.
				for (index, exception) in exceptions.iter().enumerate() {
					matched[index] |= exception.rule == id;
				}
				continue;
			}
			let mut report = Report::new();
			rule.check(workspace, &mut report);
			for mut diagnostic in report.into_diagnostics() {
				diagnostic.rule.clone_from(&id);
				diagnostic.level = level;
				let mut excepted = false;
				for (index, exception) in exceptions.iter().enumerate() {
					if exception.matches(&diagnostic) {
						matched[index] = true;
						excepted = true;
					}
				}
				let key = (
					diagnostic.rule.clone(),
					diagnostic
						.span
						.as_ref()
						.map(|span| (span.file.clone(), span.range.clone())),
					diagnostic.message.clone(),
				);
				if !excepted && seen.insert(key) {
					diagnostics.push(diagnostic);
				}
			}
		}
		diagnostics.sort_by(|a, b| order(a).cmp(&order(b)));
		let unmatched = exceptions
			.iter()
			.zip(matched)
			.filter(|(_, matched)| !matched)
			.map(|(exception, _)| exception.clone())
			.collect();
		Findings {
			diagnostics,
			unmatched,
			source_error: workspace.source_error(),
		}
	}

	fn all_rules(&self) -> impl Iterator<Item = (String, &dyn Rule)> {
		self
			.rulesets
			.iter()
			.flat_map(|set| set.rules().map(move |rule| (full_id(set, rule), rule)))
	}

	fn level(&self, id: &str, rule: &dyn Rule) -> Level {
		self
			.config
			.level(id)
			.unwrap_or_else(|| rule.default_level())
	}
}

fn full_id(set: &Ruleset, rule: &dyn Rule) -> String {
	format!("{}::{}", set.name(), rule.id())
}

/// Diagnostics in file order, those without a place last.
fn order(diagnostic: &Diagnostic) -> (bool, Option<(&std::path::Path, usize)>, &str) {
	(
		diagnostic.span.is_none(),
		diagnostic
			.span
			.as_ref()
			.map(|span| (span.file.as_path(), span.range.start)),
		&diagnostic.rule,
	)
}
