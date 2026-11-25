use opinionate::{Diagnostic, Fix, Report, Rule, Safety, Workspace};
use toml_edit::{Item, value};

use crate::{inherits, new_table, position_after, table_at};

/// When the workspace declares `[workspace.lints]`, every member takes them with
/// `[lints] workspace = true`.
///
/// Adding the table turns the workspace's lints on for the package, which can report new warnings
/// or errors, so that fix is unsafe. A member with lints of its own gets no fix: cargo can't combine
/// the two, so either the package takes the workspace's lints or the project records an exception.
pub struct WorkspaceLints;

impl Rule for WorkspaceLints {
	fn id(&self) -> &'static str {
		"workspace-lints"
	}

	fn summary(&self) -> &'static str {
		"Members take the workspace's lints with `[lints] workspace = true`."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		if table_at(workspace.manifest().table(), &["workspace", "lints"]).is_none() {
			return;
		}
		for member in workspace.members() {
			let manifest = member.manifest();
			let diagnostic = match manifest.table().get("lints") {
				Some(item) if inherits(item) => continue,
				None => {
					let edit = manifest.edit(|document| {
						// After `[package]` and the tables under it, where the house style keeps it.
						let mut lints = new_table();
						lints.set_position(
							document
								.get("package")
								.and_then(Item::as_table)
								.and_then(position_after),
						);
						lints["workspace"] = value(true);
						document.insert("lints", Item::Table(lints));
					});
					Diagnostic::new(
						"`[lints] workspace = true` is missing, so the workspace's lints don't apply here",
					)
					.at(manifest.span(manifest.table().get("package").and_then(Item::span)))
					.note("this turns the workspace's lints on for the package, which may report new warnings or errors")
					.fix(edit.map(|edit| {
						Fix::new(Safety::Unsafe, "add `[lints] workspace = true`", vec![edit])
					}))
				}
				Some(item) => {
					Diagnostic::new("the package declares its own lints instead of taking the workspace's")
						.at(manifest.span(item.span()))
						.help(format!(
							"cargo can't combine the two; if the package needs its own lints, record an \
					 exception for `house::workspace-lints` and package `{}` in opinionate.toml, with \
					 the reason",
							member.name()
						))
				}
			};
			report.emit(diagnostic.package(member.name()));
		}
	}
}
