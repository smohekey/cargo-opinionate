use opinionate::{Report, Rule, Workspace};

use crate::{CrateTypes, Placement, UnitKind, relative, scopes, snake_case, source_diagnostic};

/// A file holding a type that needs a file of its own (as `one-type-per-file` tells) is named
/// after it, in snake case: `ObjectKind` in `object_kind.rs`. When the file holds more than one,
/// the first is the one checked, as it's the one `one-type-per-file` leaves there. Crate roots,
/// mod.rs files and inline modules aren't named after a type, so they aren't checked. There's no
/// fix: renaming a module is a refactor of its own.
pub struct TypeNamedFiles;

impl Rule for TypeNamedFiles {
	fn id(&self) -> &'static str {
		"type-named-files"
	}

	fn summary(&self) -> &'static str {
		"A file holding a type that needs a file of its own is named after it."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let Ok(tree) = workspace.sources() else {
			return;
		};
		for (krate, source) in tree.crates().iter().enumerate() {
			let scopes = scopes(tree, krate);
			let types = CrateTypes::read(tree, krate, &scopes);
			for (index, module) in source.modules().iter().enumerate() {
				if UnitKind::of(tree, source, index) != UnitKind::File {
					continue;
				}
				let file = tree.file_of(module);
				let Some(stem) = file.path().file_stem().and_then(|stem| stem.to_str()) else {
					continue;
				};
				let own: Vec<usize> = types
					.declared_in(index)
					.into_iter()
					.filter(|&id| matches!(types.placement(id), Placement::Own(_)))
					.collect();
				let Some(staying) = types.staying(&own, Some(stem)) else {
					continue;
				};
				let info = types.get(staying);
				let named = snake_case(&info.name);
				if named == stem {
					continue;
				}
				let shown = relative(file.path(), workspace.root());
				report.emit(
					source_diagnostic(
						workspace,
						source,
						file,
						info.names[0],
						format!(
							"`{shown}` holds `{}`, which needs a file of its own, but isn't named after it",
							info.name
						),
					)
					.help(format!(
						"name the file `{named}.rs`, and its module `{named}`, or move `{}` into a file \
						 of its own of that name",
						info.name
					)),
				);
			}
		}
	}
}
