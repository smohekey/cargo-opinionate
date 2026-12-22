use opinionate::{Diagnostic, Edit, Error, Fix, Report, Rule, Safety, Span, TomlFile, Workspace};
use toml_edit::{DocumentMut, InlineTable, Item, Table, TableLike, Value};

use crate::{LintLevel, entry_span, new_table, replace, show, sorted, table_at};

/// The clippy lints the house style relies on, instead of reimplementing them: each with the group
/// that also turns it on, whether it's on by default, and what it's for.
const REQUIRED: &[(&str, &str, bool, &str)] = &[
	(
		"self_named_module_files",
		"restriction",
		false,
		"a module with children uses the `module/mod.rs` form",
	),
	("wildcard_imports", "pedantic", false, "no glob imports"),
	(
		"disallowed_macros",
		"style",
		true,
		"with clippy.toml, it bans `#[async_trait]` in favour of native `async fn`",
	),
];

/// The groups `clippy::all` covers.
const IN_ALL: &[&str] = &["correctness", "suspicious", "style", "complexity", "perf"];

/// The macro clippy.toml must disallow.
const ASYNC_TRAIT: &str = "async_trait::async_trait";

/// The workspace turns on the clippy lints that enforce house conventions clippy already checks,
/// and its clippy.toml disallows `async_trait::async_trait`. Turning on a lint can report new
/// warnings, so the fixes are unsafe.
///
/// Whether a lint is on is worked out as rustc does from the levels Cargo supplies, respecting
/// priorities, lint groups and `forbid`.
pub struct RequiredClippyLints;

impl Rule for RequiredClippyLints {
	fn id(&self) -> &'static str {
		"required-clippy-lints"
	}

	fn summary(&self) -> &'static str {
		"The workspace enables the clippy lints that check house conventions, and bans #[async_trait]."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let root = workspace.manifest();
		let lints = table_at(root.table(), &["workspace", "lints"]);
		let tool = |name: &str| {
			lints
				.and_then(|lints| lints.get(name))
				.and_then(Item::as_table_like)
		};
		let empty = Table::new();
		let (clippy, rust) = (
			tool("clippy").unwrap_or(&empty),
			tool("rust").unwrap_or(&empty),
		);
		for (lint, group, default_on, why) in REQUIRED {
			let (level, decided_by) = effective(clippy, lint, group, *default_on);
			let silenced = level == LintLevel::Warn && warnings_allowed(rust);
			if level != LintLevel::Allow && !silenced {
				continue;
			}
			let span = tool("clippy")
				.and_then(|clippy| entry_span(clippy, lint))
				.or_else(|| {
					lints
						.and_then(|lints| lints.get("clippy"))
						.and_then(Item::span)
				})
				.or_else(|| root.table().get("workspace").and_then(Item::span));
			let mut diagnostic = Diagnostic::new(format!(
				"clippy's `{lint}` lint isn't enabled for the workspace"
			))
			.at(root.span(span))
			.note(format!("the house style relies on it: {why}"))
			.item(*lint);
			if silenced {
				// Turning the lint up to deny, or no longer allowing warnings, both change more than
				// this lint, so that's left to whoever reads this.
				report.emit(
					diagnostic
						.note(
							"it's at warn, and `warnings = \"allow\"` in `[workspace.lints.rust]` \
							 silences every lint at warn",
						)
						.help("set it to deny, or stop allowing `warnings`"),
				);
				continue;
			}
			match decided_by {
				Some(name) if name == *lint => {
					diagnostic = diagnostic.note("`[workspace.lints.clippy]` turns it off");
				}
				Some(name) => {
					diagnostic = diagnostic.note(format!(
						"`{name}` in `[workspace.lints.clippy]` turns it off, coming after anything \
						 that turns it on"
					));
				}
				None => {}
			}
			let entry = enabling_entry(clippy, lint, group);
			let message = format!(
				"set `{lint} = {}` in `[workspace.lints.clippy]`",
				show(&entry)
			);
			let edit = root.edit(|document| enable(document, lint, entry));
			report.emit(diagnostic.fix(edit.map(|edit| Fix::new(Safety::Unsafe, message, vec![edit]))));
		}
		check_clippy_toml(workspace, report);
	}
}

/// The entries that set `lint`'s level: its own, its group's, and `all`'s for the groups `all`
/// covers.
fn applicable<'a>(lint: &'a str, group: &'a str) -> Vec<&'a str> {
	let mut names = vec![lint, group];
	if IN_ALL.contains(&group) {
		names.push("all");
	}
	names
}

/// The level `lint`, of `group`, ends up at under the `[workspace.lints.clippy]` table `clippy`,
/// and the entry that decides it (None when none applies and the lint's default stands).
///
/// cargo hands rustc the entries ordered by priority, and those of equal priority by name in
/// reverse; each overrides the ones before it, except that once a lint is forbidden nothing after
/// can lower it.
fn effective<'a>(
	clippy: &dyn TableLike,
	lint: &'a str,
	group: &'a str,
	default_on: bool,
) -> (LintLevel, Option<&'a str>) {
	let mut entries: Vec<(i64, &str, LintLevel)> = applicable(lint, group)
		.into_iter()
		.filter_map(|name| {
			let entry = clippy.get(name)?;
			Some((priority(entry), name, LintLevel::of(entry)?))
		})
		.collect();
	entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(a.1)));
	let mut level = if default_on {
		LintLevel::Warn
	} else {
		LintLevel::Allow
	};
	let mut decided_by = None;
	for (_, name, entry) in entries {
		if level == LintLevel::Forbid {
			break;
		}
		level = entry;
		decided_by = Some(name);
	}
	(level, decided_by)
}

/// Whether `[workspace.lints.rust]` (`rust`) allows `warnings`, which silences every lint that ends
/// up at warn (but not one at deny or forbid), wherever it comes in the order.
fn warnings_allowed(rust: &dyn TableLike) -> bool {
	rust.get("warnings").and_then(LintLevel::of) == Some(LintLevel::Allow)
}

/// An entry's priority: `{ level = …, priority = n }`, else 0.
fn priority(entry: &Item) -> i64 {
	entry
		.as_table_like()
		.and_then(|table| table.get("priority"))
		.and_then(Item::as_integer)
		.unwrap_or(0)
}

/// The entry that turns `lint` on under `clippy`: `"warn"`, with a priority when it needs one to
/// come after every other entry that applies to it. At the same priority, an entry with a name
/// earlier in the alphabet comes later.
fn enabling_entry(clippy: &dyn TableLike, lint: &str, group: &str) -> Item {
	let others: Vec<(i64, &str)> = applicable(lint, group)
		.into_iter()
		.filter(|name| *name != lint)
		.filter_map(|name| clippy.get(name).map(|entry| (priority(entry), name)))
		.collect();
	let after_plain_warn = others
		.iter()
		.any(|(priority, name)| *priority > 0 || *priority == 0 && *name < lint);
	match others.iter().map(|(priority, _)| *priority).max() {
		Some(highest) if after_plain_warn => {
			let mut entry = InlineTable::new();
			entry.insert("level", "warn".into());
			entry.insert("priority", (highest + 1).into());
			Item::Value(Value::InlineTable(entry))
		}
		_ => toml_edit::value("warn"),
	}
}

/// Put `entry` for `lint` in `[workspace.lints.clippy]`, creating the tables if need be and keeping
/// the lints sorted if they are.
fn enable(document: &mut DocumentMut, lint: &str, entry: Item) {
	let workspace = &mut document["workspace"];
	if workspace.get("lints").is_none() {
		let mut lints = Table::new();
		lints.set_implicit(true);
		workspace["lints"] = Item::Table(lints);
	}
	let clippy = &mut workspace["lints"]["clippy"];
	if clippy.is_none() {
		*clippy = Item::Table(new_table());
	}
	let Some(table) = clippy.as_table_like_mut() else {
		return;
	};
	let was_sorted = sorted(table);
	replace(table, lint, entry);
	if was_sorted && let Some(table) = clippy.as_table_mut() {
		table.sort_values();
	}
}

/// Report a clippy.toml that doesn't disallow `async_trait::async_trait`.
fn check_clippy_toml(workspace: &Workspace, report: &mut Report) {
	let file = match workspace.root_toml("clippy.toml") {
		Ok(None) => workspace.root_toml(".clippy.toml"),
		other => other,
	};
	let note =
		"the house style uses native `async fn` in traits (edition 2024), not the `async_trait` macro";
	let item = macro_entry();
	let diagnostic = match file {
		Err(Error::Invalid {
			path,
			span,
			message,
		}) => {
			report.emit(
				Diagnostic::new(format!("clippy.toml can't be read: {message}"))
					.at(span.map(|span| Span::new(path, span))),
			);
			return;
		}
		Err(error) => {
			report.emit(Diagnostic::new(format!(
				"clippy.toml can't be read: {error}"
			)));
			return;
		}
		Ok(None) => {
			let text = format!("disallowed-macros = [{item}]\n");
			Diagnostic::new(format!(
				"there's no clippy.toml disallowing `{ASYNC_TRAIT}`"
			))
			.fix(Some(Fix::new(
				Safety::Unsafe,
				format!("create clippy.toml disallowing `{ASYNC_TRAIT}`"),
				vec![Edit::new(workspace.root().join("clippy.toml"), 0..0, text)],
			)))
		}
		Ok(Some(file)) => {
			if disallows(&file) {
				return;
			}
			let span = file
				.table()
				.get_key_value("disallowed-macros")
				.and_then(|(key, _)| key.span());
			let edit = file.edit(|document| {
				match document
					.get_mut("disallowed-macros")
					.and_then(Item::as_array_mut)
				{
					Some(array) => array.push(item.clone()),
					None => {
						document["disallowed-macros"] =
							Item::Value(Value::Array(std::iter::once(item.clone()).collect()));
					}
				}
			});
			Diagnostic::new(format!(
				"{} doesn't disallow `{ASYNC_TRAIT}`",
				file
					.path()
					.file_name()
					.map_or_else(|| "clippy.toml".into(), |name| name.to_string_lossy())
			))
			.at(file.span(span))
			.fix(edit.map(|edit| {
				Fix::new(
					Safety::Unsafe,
					format!("add `{ASYNC_TRAIT}` to `disallowed-macros`"),
					vec![edit],
				)
			}))
		}
	};
	report.emit(diagnostic.note(note).item(ASYNC_TRAIT));
}

/// Whether `file` lists `async_trait::async_trait` in `disallowed-macros`, by itself or as a
/// `{ path = … }` table.
fn disallows(file: &TomlFile) -> bool {
	let Some(array) = file
		.table()
		.get("disallowed-macros")
		.and_then(Item::as_array)
	else {
		return false;
	};
	array.iter().any(|entry| {
		entry.as_str() == Some(ASYNC_TRAIT)
			|| entry
				.as_inline_table()
				.and_then(|table| table.get("path"))
				.and_then(Value::as_str)
				== Some(ASYNC_TRAIT)
	})
}

/// `{ path = "async_trait::async_trait", reason = "…" }`.
fn macro_entry() -> Value {
	let mut table = InlineTable::new();
	table.insert("path", ASYNC_TRAIT.into());
	table.insert("reason", "use native `async fn` in traits instead".into());
	Value::InlineTable(table)
}

#[cfg(test)]
mod tests {
	use toml_edit::{DocumentMut, Item, Table, TableLike};

	use super::{LintLevel, effective, enabling_entry, warnings_allowed};

	/// The `[workspace.lints]` tables in `lints` (`[clippy]` and `[rust]`).
	fn tables(lints: &str) -> (Table, Table) {
		let document: DocumentMut = lints.parse().unwrap();
		let tool = |name: &str| {
			document
				.get(name)
				.and_then(Item::as_table)
				.cloned()
				.unwrap_or_default()
		};
		(tool("clippy"), tool("rust"))
	}

	/// Whether `lint` (of `group`, on by default or not) is on under `lints`.
	fn on(lints: &str, lint: &str, group: &str, default_on: bool) -> bool {
		let (clippy, rust) = tables(lints);
		is_on(&clippy, &rust, lint, group, default_on)
	}

	fn is_on(
		clippy: &dyn TableLike,
		rust: &dyn TableLike,
		lint: &str,
		group: &str,
		default_on: bool,
	) -> bool {
		let (level, _) = effective(clippy, lint, group, default_on);
		level != LintLevel::Allow && !(level == LintLevel::Warn && warnings_allowed(rust))
	}

	#[test]
	fn a_default_lint_is_on_until_something_turns_it_off() {
		assert!(on("", "disallowed_macros", "style", true));
		assert!(!on(
			"[clippy]\nstyle = \"allow\"",
			"disallowed_macros",
			"style",
			true
		));
		assert!(!on(
			"[clippy]\nall = \"allow\"",
			"disallowed_macros",
			"style",
			true
		));
	}

	#[test]
	fn all_covers_style_but_not_pedantic() {
		assert!(!on(
			"[clippy]\nall = \"warn\"",
			"wildcard_imports",
			"pedantic",
			false
		));
		assert!(on(
			"[clippy]\npedantic = \"warn\"",
			"wildcard_imports",
			"pedantic",
			false
		));
	}

	#[test]
	fn at_equal_priority_the_name_later_in_the_alphabet_goes_first() {
		// cargo passes `disallowed_macros` before `all`, so `all` has the last word.
		let lints = "[clippy]\nall = \"allow\"\ndisallowed_macros = \"warn\"";
		assert!(!on(lints, "disallowed_macros", "style", true));
		let lints =
			"[clippy]\nall = { level = \"allow\", priority = -1 }\ndisallowed_macros = \"warn\"";
		assert!(on(lints, "disallowed_macros", "style", true));
	}

	#[test]
	fn a_higher_priority_goes_later() {
		let lints =
			"[clippy]\nwildcard_imports = \"warn\"\npedantic = { level = \"allow\", priority = 1 }";
		assert!(!on(lints, "wildcard_imports", "pedantic", false));
		let lints = "[clippy]\npedantic = { level = \"warn\", priority = -1 }";
		assert!(on(lints, "wildcard_imports", "pedantic", false));
	}

	#[test]
	fn nothing_after_a_forbid_lowers_it() {
		let lints =
			"[clippy]\npedantic = { level = \"forbid\", priority = -1 }\nwildcard_imports = \"allow\"";
		assert!(on(lints, "wildcard_imports", "pedantic", false));
	}

	#[test]
	fn allowing_warnings_silences_a_lint_at_warn_but_not_at_deny() {
		let lints = "[rust]\nwarnings = \"allow\"\n\n[clippy]\nwildcard_imports = \"warn\"";
		assert!(!on(lints, "wildcard_imports", "pedantic", false));
		let lints = "[rust]\nwarnings = \"allow\"\n\n[clippy]\nwildcard_imports = \"deny\"";
		assert!(on(lints, "wildcard_imports", "pedantic", false));
	}

	#[test]
	fn the_enabling_entry_comes_after_whatever_turned_the_lint_off() {
		for (lints, lint, group, default_on) in [
			(
				"[clippy]\npedantic = { level = \"allow\", priority = 1 }",
				"wildcard_imports",
				"pedantic",
				false,
			),
			(
				"[clippy]\nall = \"allow\"",
				"disallowed_macros",
				"style",
				true,
			),
			(
				"[clippy]\nwildcard_imports = \"allow\"",
				"wildcard_imports",
				"pedantic",
				false,
			),
			("", "self_named_module_files", "restriction", false),
		] {
			let (mut clippy, rust) = tables(lints);
			assert!(!is_on(&clippy, &rust, lint, group, default_on), "{lints}");
			let entry = enabling_entry(&clippy, lint, group);
			clippy.insert(lint, entry);
			assert!(
				is_on(&clippy, &rust, lint, group, default_on),
				"{lints} then {clippy}"
			);
		}
	}
}
