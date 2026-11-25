use opinionate::{Diagnostic, Fix, Report, Rule, Safety, Workspace};
use toml_edit::{DocumentMut, Item, Value};

use crate::{
	DependencySpec, dependency_tables, entry_span, inherited, inherits, new_table, replace, sorted,
	table_at, table_at_mut, workspace_entry,
};

/// Every dependency is declared once, in `[workspace.dependencies]`, and members take it with
/// `dep.workspace = true`, adding only features and `optional`.
///
/// Moving a dependency the workspace doesn't declare yet is safe: the new workspace entry has the
/// member's source and default features, and the member keeps its features. Switching to an entry
/// the workspace already has is safe when that entry asks for the same thing; otherwise the member
/// would get a different version or features, so the fix is unsafe.
pub struct WorkspaceDependencies;

impl Rule for WorkspaceDependencies {
	fn id(&self) -> &'static str {
		"workspace-dependencies"
	}

	fn summary(&self) -> &'static str {
		"Members take each dependency from [workspace.dependencies] with `dep.workspace = true`."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let root = workspace.manifest();
		let shared = table_at(root.table(), &["workspace", "dependencies"]);
		for member in workspace.members() {
			let manifest = member.manifest();
			let same_file = manifest.path() == root.path();
			for path in dependency_tables(manifest.table()) {
				let keys: Vec<&str> = path.iter().map(String::as_str).collect();
				let Some(table) = table_at(manifest.table(), &keys) else {
					continue;
				};
				for (name, item) in table.iter() {
					if inherits(item) {
						continue;
					}
					let Some(spec) = DependencySpec::parse(item, member.dir()) else {
						continue;
					};
					let span = manifest.span(entry_span(table, name));
					let shared_entry = shared.and_then(|shared| shared.get(name));
					let diagnostic = match shared_entry {
						Some(shared_item) => {
							let Some(shared_spec) = DependencySpec::parse(shared_item, workspace.root()) else {
								continue;
							};
							let safe = spec.served_by(&shared_spec);
							let replacement = inherited(&spec.extra_features(&shared_spec), spec.optional());
							let edit = manifest.edit(|document| set(document, &path, name, replacement));
							let mut diagnostic = Diagnostic::new(format!(
								"`{name}` is declared here instead of taken from `[workspace.dependencies]`"
							))
							.at(span);
							if !safe {
								for difference in spec.differences(&shared_spec) {
									diagnostic = diagnostic.note(difference);
								}
							}
							let safety = if safe { Safety::Safe } else { Safety::Unsafe };
							diagnostic.fix(edit.map(|edit| {
								Fix::new(
									safety,
									format!("take `{name}` from the workspace"),
									vec![edit],
								)
							}))
						}
						None => {
							let Some(entry) = workspace_entry(item, member.dir(), workspace.root()) else {
								continue;
							};
							let replacement = inherited(spec.features(), spec.optional());
							let edits = if same_file {
								root
									.edit(|document| {
										add_shared(document, name, entry);
										set(document, &path, name, replacement);
									})
									.into_iter()
									.collect()
							} else {
								[
									root.edit(|document| add_shared(document, name, entry)),
									manifest.edit(|document| set(document, &path, name, replacement)),
								]
								.into_iter()
								.flatten()
								.collect()
							};
							Diagnostic::new(format!("`{name}` isn't in `[workspace.dependencies]`"))
								.at(span)
								.fix(Some(Fix::new(
									Safety::Safe,
									format!("move `{name}` to `[workspace.dependencies]`"),
									edits,
								)))
						}
					};
					report.emit(diagnostic.package(member.name()).item(name));
				}
			}
		}
	}
}

/// Put `item` under `name` in the dependency table at `path`.
fn set(document: &mut DocumentMut, path: &[String], name: &str, item: Item) {
	if let Some(table) = table_at_mut(document, path) {
		replace(table, name, item);
	}
}

/// Add `entry` to `[workspace.dependencies]` as `name`, creating the table if need be and keeping
/// it sorted if it is.
fn add_shared(document: &mut DocumentMut, name: &str, entry: Value) {
	let dependencies = &mut document["workspace"]["dependencies"];
	if dependencies.is_none() {
		*dependencies = Item::Table(new_table());
	}
	if let Some(table) = dependencies.as_table_mut() {
		let was_sorted = sorted(table);
		table.insert(name, Item::Value(entry));
		if was_sorted {
			table.sort_values();
		}
	} else if let Some(table) = dependencies.as_inline_table_mut() {
		let was_sorted = sorted(table);
		table.insert(name, entry);
		if was_sorted {
			table.sort_values();
		}
	}
}
