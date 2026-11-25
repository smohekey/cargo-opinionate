use std::path::Path;

use opinionate::{Diagnostic, Fix, Report, Rule, Safety, TomlFile, Workspace};
use toml_edit::{Item, TableLike, Value};

use crate::{DependencySpec, dependency_tables, entry_span, inherits, table_at, table_at_mut};

/// A path dependency on another workspace member also states its version, as publishing needs and
/// cargo-deny's wildcard check expects. Adding the member's own version changes nothing locally,
/// so the fix is safe.
pub struct VersionedInternalDependencies;

impl Rule for VersionedInternalDependencies {
	fn id(&self) -> &'static str {
		"versioned-internal-dependencies"
	}

	fn summary(&self) -> &'static str {
		"A path dependency on a workspace member also states the member's version."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let root = workspace.manifest();
		let shared_path = vec!["workspace".to_owned(), "dependencies".to_owned()];
		if let Some(shared) = table_at(root.table(), &["workspace", "dependencies"]) {
			for (name, item) in shared.iter() {
				let place = Place {
					file: root,
					dir: workspace.root(),
					table: shared,
					path: &shared_path,
					package: None,
				};
				check_entry(workspace, &place, name, item, report);
			}
		}
		for member in workspace.members() {
			let manifest = member.manifest();
			for path in dependency_tables(manifest.table()) {
				let keys: Vec<&str> = path.iter().map(String::as_str).collect();
				let Some(table) = table_at(manifest.table(), &keys) else {
					continue;
				};
				for (name, item) in table.iter() {
					if inherits(item) {
						continue;
					}
					let place = Place {
						file: manifest,
						dir: member.dir(),
						table,
						path: &path,
						package: Some(member.name()),
					};
					check_entry(workspace, &place, name, item, report);
				}
			}
		}
	}
}

/// Where a dependency entry is: the file, the folder its paths are relative to, its table and that
/// table's path, and the package it belongs to (None for `[workspace.dependencies]`).
struct Place<'a> {
	file: &'a TomlFile,
	dir: &'a Path,
	table: &'a dyn TableLike,
	path: &'a [String],
	package: Option<&'a str>,
}

fn check_entry(
	workspace: &Workspace,
	place: &Place<'_>,
	name: &str,
	item: &Item,
	report: &mut Report,
) {
	let Some(target) = DependencySpec::parse(item, place.dir).and_then(|spec| spec.path()) else {
		return;
	};
	let Some(member) = workspace.member_at(&target) else {
		return;
	};
	if item
		.as_table_like()
		.is_some_and(|table| table.contains_key("version"))
	{
		return;
	}
	let version = member.version();
	let edit = place.file.edit(|document| {
		let Some(entry) = table_at_mut(document, place.path).and_then(|table| table.get_mut(name))
		else {
			return;
		};
		let version_first = |a: &str, b: &str| (a != "version").cmp(&(b != "version"));
		match entry {
			Item::Value(Value::InlineTable(table)) => {
				table.insert("version", version.into());
				table.sort_values_by(|a, _, b, _| version_first(a, b));
			}
			Item::Table(table) => {
				table.insert("version", toml_edit::value(version));
				table.sort_values_by(|a, _, b, _| version_first(a, b));
			}
			_ => {}
		}
	});
	let mut diagnostic = Diagnostic::new(format!(
		"`{name}` points at workspace member `{}` by path, without a version",
		member.name()
	))
	.at(place.file.span(entry_span(place.table, name)))
	.note(
		"publishing needs the version, and cargo-deny counts a path dependency without one as a wildcard",
	)
	.fix(edit.map(|edit| {
		Fix::new(
			Safety::Safe,
			format!("add `version = \"{version}\"`"),
			vec![edit],
		)
	}))
	.item(name);
	if let Some(package) = place.package {
		diagnostic = diagnostic.package(package);
	}
	report.emit(diagnostic);
}
