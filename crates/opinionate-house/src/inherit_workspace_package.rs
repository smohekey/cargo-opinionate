use opinionate::{Diagnostic, Edit, Fix, Report, Rule, Safety, Workspace};
use toml_edit::Item;

use crate::{
	entry_span, inherited, inherits, normalize, relative, replace, same_item, show, table_at,
};

/// The `[package]` fields a member can inherit from `[workspace.package]`.
const INHERITABLE: &[&str] = &[
	"authors",
	"categories",
	"description",
	"documentation",
	"edition",
	"exclude",
	"homepage",
	"include",
	"keywords",
	"license",
	"license-file",
	"publish",
	"readme",
	"repository",
	"rust-version",
	"version",
];

/// The fields holding a path: a member's own value is relative to the member, an inherited one to
/// the workspace root, so the same text can name different files.
const PATH_KEYS: &[&str] = &["readme", "license-file"];

/// Members inherit each field `[workspace.package]` defines (`edition.workspace = true`), instead
/// of setting their own value or leaving it out.
///
/// Inheriting a value the member already has is a safe fix. Inheriting a different value, or one
/// the member leaves out (so cargo's default applies), changes the package, so that fix is unsafe.
pub struct InheritWorkspacePackage;

impl Rule for InheritWorkspacePackage {
	fn id(&self) -> &'static str {
		"inherit-workspace-package"
	}

	fn summary(&self) -> &'static str {
		"Members inherit each field [workspace.package] defines, instead of setting or omitting it."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let Some(shared) = table_at(workspace.manifest().table(), &["workspace", "package"]) else {
			return;
		};
		for member in workspace.members() {
			let manifest = member.manifest();
			let Some(package) = table_at(manifest.table(), &["package"]) else {
				continue;
			};
			let header = manifest.table().get("package").and_then(Item::span);
			for key in INHERITABLE {
				let Some(shared_value) = shared.get(key) else {
					continue;
				};
				let edit = manifest.edit(|document| {
					if let Some(package) = document
						.get_mut("package")
						.and_then(Item::as_table_like_mut)
					{
						replace(package, key, inherited(&[], false));
					}
				});
				let diagnostic = match package.get(key) {
					Some(item) if inherits(item) => continue,
					None => Diagnostic::new(format!("`{key}` isn't inherited from the workspace"))
						.at(manifest.span(header.clone()))
						.note(format!(
							"the workspace sets `{key} = {}`; left out here, the package gets cargo's \
							 default instead",
							show(shared_value)
						))
						.fix(fix(Safety::Unsafe, key, edit)),
					Some(item) => {
						let diagnostic = Diagnostic::new(format!(
							"`{key}` is set here instead of inherited from the workspace"
						))
						.at(manifest.span(entry_span(package, key)));
						let paths = PATH_KEYS
							.contains(key)
							.then(|| item.as_str().zip(shared_value.as_str()))
							.flatten();
						let difference = match paths {
							Some((own, shared)) => {
								let own = normalize(&member.dir().join(own));
								let shared = normalize(&workspace.root().join(shared));
								(own != shared).then(|| {
									format!(
										"this names `{}`, but inheriting names `{}`",
										relative(&own, workspace.root()),
										relative(&shared, workspace.root())
									)
								})
							}
							None => (!same_item(item, shared_value)).then(|| {
								format!(
									"this sets `{}`, but the workspace sets `{}`",
									show(item),
									show(shared_value)
								)
							}),
						};
						match difference {
							None => diagnostic.fix(fix(Safety::Safe, key, edit)),
							Some(difference) => diagnostic
								.note(difference)
								.fix(fix(Safety::Unsafe, key, edit)),
						}
					}
				};
				report.emit(diagnostic.package(member.name()).item(*key));
			}
		}
	}
}

fn fix(safety: Safety, key: &str, edit: Option<Edit>) -> Option<Fix> {
	edit.map(|edit| {
		Fix::new(
			safety,
			format!("inherit `{key}` from the workspace"),
			vec![edit],
		)
	})
}
