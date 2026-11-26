use std::{
	collections::{BTreeMap, BTreeSet},
	ops::Range,
	path::{Path, PathBuf},
};

use toml_edit::{Item, TableLike, Value};

use super::{Error, Exception, Level, TomlFile};

/// A workspace's `opinionate.toml`: the level each rule runs at, where it differs from the rule's
/// default, and the exceptions the project has recorded.
///
/// ```toml
/// [rules]
/// "house::workspace-lints" = "deny"
///
/// [[exceptions]]
/// rule = "house::workspace-lints"
/// package = "my-ffi-crate"
/// reason = "Needs unsafe for FFI, so it declares its own [lints.rust]."
/// ```
///
/// Anything else in the file, an unknown rule, or an exception without a reason is an error, so a
/// typo can't quietly turn a rule off.
#[derive(Clone, Debug, Default)]
pub struct Config {
	path: Option<PathBuf>,
	/// Each rule's configured level, and where in the file its id is.
	levels: BTreeMap<String, (Level, Option<Range<usize>>)>,
	exceptions: Vec<Exception>,
}

impl Config {
	/// The config's file name, in the workspace root.
	pub const FILE: &'static str = "opinionate.toml";

	/// The config in the workspace at `root`, or the default (no changes) if it has none.
	pub fn load(root: &Path) -> Result<Self, Error> {
		match TomlFile::read_if_exists(root.join(Self::FILE))? {
			Some(file) => Self::parse(&file),
			None => Ok(Self::default()),
		}
	}

	pub fn parse(file: &TomlFile) -> Result<Self, Error> {
		let invalid = |span: Option<Range<usize>>, message: String| Error::Invalid {
			path: file.path().to_path_buf(),
			span,
			message,
		};
		let mut config = Self {
			path: Some(file.path().to_path_buf()),
			..Self::default()
		};
		for (key, item) in file.table().iter() {
			let name_span = key_span(file.table(), key);
			match key {
				"rules" => {
					let Some(rules) = item.as_table_like() else {
						return Err(invalid(
							name_span,
							"`rules` must be a table of rule ids and levels".into(),
						));
					};
					for (rule, level) in rules.iter() {
						let rule_span = key_span(rules, rule);
						let Some(name) = level.as_str() else {
							return Err(invalid(
								level.span().or(rule_span),
								format!("the level of `{rule}` must be a string: allow, warn or deny"),
							));
						};
						let Some(level) = Level::parse(name) else {
							return Err(invalid(
								level.span().or(rule_span),
								format!("`{name}` isn't a level: use allow, warn or deny"),
							));
						};
						config.levels.insert(rule.to_owned(), (level, rule_span));
					}
				}
				"exceptions" => {
					let tables = tables_in(item).ok_or_else(|| {
						invalid(
							name_span.clone(),
							"`exceptions` must be an array of tables (`[[exceptions]]`)".into(),
						)
					})?;
					let root = file.path().parent().unwrap_or(Path::new(""));
					for (table, span) in tables {
						config
							.exceptions
							.push(exception(table, span, root, &invalid)?);
					}
				}
				other => {
					return Err(invalid(
						name_span,
						format!("unknown key `{other}`: opinionate.toml has `rules` and `exceptions`"),
					));
				}
			}
		}
		Ok(config)
	}

	/// The file the config was read from; None for the default config.
	pub fn path(&self) -> Option<&Path> {
		self.path.as_deref()
	}

	/// The level configured for the rule with full id `rule`, if the config sets one.
	pub fn level(&self, rule: &str) -> Option<Level> {
		self.levels.get(rule).map(|(level, _)| *level)
	}

	pub fn exceptions(&self) -> &[Exception] {
		&self.exceptions
	}

	/// Check that every rule the config names is one of `known`.
	pub(crate) fn validate(&self, known: &BTreeSet<String>) -> Result<(), Error> {
		let named = self
			.levels
			.iter()
			.map(|(rule, (_, span))| (rule, span))
			.chain(
				self
					.exceptions
					.iter()
					.map(|exception| (&exception.rule, &exception.span)),
			);
		for (rule, span) in named {
			if !known.contains(rule) {
				return Err(Error::Invalid {
					path: self.path.clone().unwrap_or_default(),
					span: span.clone(),
					message: format!(
						"unknown rule `{rule}`: `cargo opinionate rules` lists the rules there are"
					),
				});
			}
		}
		Ok(())
	}
}

/// The exception in `table`, which is at `span`; a `file` in it is relative to `root`, the workspace's
/// root folder.
fn exception(
	table: &dyn TableLike,
	span: Option<Range<usize>>,
	root: &Path,
	invalid: &impl Fn(Option<Range<usize>>, String) -> Error,
) -> Result<Exception, Error> {
	let (mut rule, mut package, mut dependency, mut file, mut reason) =
		(None, None, None, None, None);
	for (key, item) in table.iter() {
		let name_span = key_span(table, key);
		let Some(text) = item.as_str() else {
			return Err(invalid(
				item.span().or(name_span),
				format!("`{key}` in an exception must be a string"),
			));
		};
		let slot = match key {
			"rule" => &mut rule,
			"package" => &mut package,
			"dependency" => &mut dependency,
			"file" => &mut file,
			"reason" => &mut reason,
			other => {
				return Err(invalid(
					name_span,
					format!(
						"unknown key `{other}` in an exception: it takes `rule`, `package`, \
						 `dependency`, `file` and `reason`"
					),
				));
			}
		};
		*slot = Some(text.to_owned());
	}
	let missing = |what: &str| invalid(span.clone(), format!("an exception needs `{what}`"));
	let rule = rule.ok_or_else(|| missing("rule"))?;
	let package = package.ok_or_else(|| missing("package"))?;
	let reason = reason
		.filter(|reason| !reason.trim().is_empty())
		.ok_or_else(|| {
			invalid(
				span.clone(),
				"an exception needs a `reason` saying why it's deliberate".into(),
			)
		})?;
	Ok(Exception {
		rule,
		package,
		dependency,
		file: file.map(|file| super::normalize(&root.join(file))),
		reason,
		span,
	})
}

/// Tables, each with where it is.
type Tables<'a> = Vec<(&'a dyn TableLike, Option<Range<usize>>)>;

/// The tables in an array of tables (`[[x]]`) or an array of inline tables, each with its span.
fn tables_in(item: &Item) -> Option<Tables<'_>> {
	match item {
		Item::ArrayOfTables(array) => Some(
			array
				.iter()
				.map(|table| (table as &dyn TableLike, table.span()))
				.collect(),
		),
		Item::Value(Value::Array(array)) => array
			.iter()
			.map(|value| {
				value
					.as_inline_table()
					.map(|table| (table as &dyn TableLike, table.span()))
			})
			.collect(),
		_ => None,
	}
}

/// The span of `key`'s name in `table`.
fn key_span(table: &dyn TableLike, key: &str) -> Option<Range<usize>> {
	table.get_key_value(key).and_then(|(key, _)| key.span())
}
