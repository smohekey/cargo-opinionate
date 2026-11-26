use opinionate::{Diagnostic, Report, Rule, SourceTree, TargetKind, Workspace};

use crate::{
	CrateTypes, Placement, UnitKind, Why, relative, scopes, snake_case, source_diagnostic,
};

/// Each type that needs a file of its own has one, named after it. A type needs one when it's a
/// trait, has impls of its own (derives aside), is used by more than one type (in their
/// definitions or their impls' signatures), or, used by no type, is named in another file than
/// its own. A type without impls used by exactly one type lives in that type's file
/// (`ancillary-types`), and one used by no type and named only in its own file is a helper of that
/// file's functions, so may stay. Each module is checked on its own, an inline module apart from
/// its file: in a file module the type named after the file keeps it (underscores aside, failing
/// that), or the first; in an inline
/// module, the first. A crate root holds only types without impls, such as small value types; a
/// mod.rs is left to `wiring-only-mod-rs`. There's no fix: moving a type is a refactor of its own.
pub struct OneTypePerFile;

impl Rule for OneTypePerFile {
	fn id(&self) -> &'static str {
		"one-type-per-file"
	}

	fn summary(&self) -> &'static str {
		"A type that needs a file of its own doesn't share one with another such type."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let Ok(tree) = workspace.sources() else {
			return;
		};
		for (krate, source) in tree.crates().iter().enumerate() {
			let scopes = scopes(tree, krate);
			let types = CrateTypes::read(tree, krate, &scopes);
			for (index, module) in source.modules().iter().enumerate() {
				let unit = UnitKind::of(tree, source, index);
				if unit == UnitKind::ModRs {
					continue;
				}
				let file = tree.file_of(module);
				let own: Vec<(usize, Why)> = types
					.declared_in(index)
					.into_iter()
					.filter_map(|id| match types.placement(id) {
						Placement::Own(why)
							if unit != UnitKind::Root || matches!(why, Why::Trait | Why::Impl { .. }) =>
						{
							Some((id, why))
						}
						_ => None,
					})
					.collect();
				let ids: Vec<usize> = own.iter().map(|(id, _)| *id).collect();
				let stem = file.path().file_stem().and_then(|stem| stem.to_str());
				let staying = match unit {
					UnitKind::Root | UnitKind::ModRs => None,
					UnitKind::Inline => ids.first().copied(),
					UnitKind::File => types.staying(&ids, stem),
				};
				let shown = relative(file.path(), workspace.root());
				for (id, why) in own {
					if Some(id) == staying {
						continue;
					}
					let info = types.get(id);
					let name = &info.name;
					let message = match (unit, staying) {
						(UnitKind::Inline, Some(other)) => format!(
							"`{name}` needs a file of its own, but shares the inline module `{}` with `{}`",
							module.display_path(),
							types.get(other).name
						),
						(_, Some(other)) => format!(
							"`{name}` needs a file of its own, but shares `{shown}` with `{}`",
							types.get(other).name
						),
						_ => format!("`{name}` needs a file of its own, but is in the crate root, `{shown}`"),
					};
					let mut diagnostic = source_diagnostic(workspace, source, file, info.names[0], message);
					if let Some(other) = staying {
						let other = types.get(other);
						diagnostic = diagnostic.label(
							file.span(other.names[0]),
							format!(
								"`{}` keeps this {}",
								other.name,
								match unit {
									UnitKind::Inline => "module",
									_ => "file",
								}
							),
						);
					}
					diagnostic = because(diagnostic, tree, krate, workspace, &types, &why);
					if unit == UnitKind::Root {
						diagnostic = diagnostic
							.note("a crate root holds only types without impls, such as small value types");
					}
					let dir = file
						.path()
						.parent()
						.map(|dir| relative(dir, workspace.root()))
						.unwrap_or_default();
					let help = match unit {
						UnitKind::Inline => "move it into a file of its own".to_owned(),
						UnitKind::Root
							if matches!(
								source.target().kind(),
								TargetKind::Test | TargetKind::Bench | TargetKind::Example
							) =>
						{
							format!(
								"move it into a module of its own, in a folder under `{dir}`, since each file \
								 directly in `{dir}` is built as a crate of its own"
							)
						}
						_ => format!(
							"move it into `{dir}/{}.rs`, a module of its own beside this one",
							snake_case(name)
						),
					};
					report.emit(diagnostic.help(help));
				}
			}
		}
	}
}

/// `diagnostic`, saying why a type needs a file of its own.
fn because(
	diagnostic: Diagnostic,
	tree: &SourceTree,
	krate: usize,
	workspace: &Workspace,
	types: &CrateTypes,
	why: &Why,
) -> Diagnostic {
	match why {
		Why::Trait => diagnostic.note("it's a trait, and a trait always has a file of its own"),
		Why::Impl { file, range } => diagnostic
			.label(tree.file(*file).span(*range), "an impl of its own")
			.note("it has impls of its own"),
		Why::Users(users) => {
			let names: Vec<String> = users
				.iter()
				.map(|&user| format!("`{}`", types.shown(tree, krate, user, users)))
				.collect();
			diagnostic.note(format!("more than one type uses it: {}", listed(&names)))
		}
		Why::NamedIn(file) => diagnostic.note(format!(
			"`{}` names it too, so it isn't a helper of its own file's functions alone",
			relative(tree.file(*file).path(), workspace.root())
		)),
	}
}

/// `a`, `a and b`, `a, b and c`.
fn listed(names: &[String]) -> String {
	match names {
		[] => String::new(),
		[one] => one.clone(),
		[rest @ .., last] => format!("{} and {last}", rest.join(", ")),
	}
}
