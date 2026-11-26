use opinionate::{Report, Rule, Workspace};

use crate::{CrateTypes, Placement, UnitKind, is_mod_rs, relative, scopes, source_diagnostic};

/// A type with no impls of its own (derives aside) that exactly one type uses, in its definition or
/// its impls' signatures, lives in that type's file, or beside an impl of that type whose signature
/// uses it (a type's impls may be split across files): it's ancillary to it. A trait is never
/// ancillary. A crate root may hold such a type, as one of its small value types; one in a mod.rs,
/// or used by a type in one, is left to `wiring-only-mod-rs` first. There's no fix: moving a type is
/// a refactor of its own.
pub struct AncillaryTypes;

impl Rule for AncillaryTypes {
	fn id(&self) -> &'static str {
		"ancillary-types"
	}

	fn summary(&self) -> &'static str {
		"A type without impls that only one type uses lives in that type's file."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let Ok(tree) = workspace.sources() else {
			return;
		};
		for (krate, source) in tree.crates().iter().enumerate() {
			let scopes = scopes(tree, krate);
			let types = CrateTypes::read(tree, krate, &scopes);
			for module in 0..source.modules().len() {
				for id in types.declared_in(module) {
					let Placement::Ancillary { user } = types.placement(id) else {
						continue;
					};
					let info = types.get(id);
					let beside = info
						.users
						.get(&user)
						.is_some_and(|files| files.contains(&info.file));
					let user = types.get(user);
					if info.file == user.file
						|| beside
						|| UnitKind::of(tree, source, info.module) == UnitKind::Root
						|| is_mod_rs(tree, source, info.file)
						|| is_mod_rs(tree, source, user.file)
					{
						continue;
					}
					let file = tree.file(info.file);
					let there = relative(tree.file(user.file).path(), workspace.root());
					let diagnostic = source_diagnostic(
						workspace,
						source,
						file,
						info.names[0],
						format!(
							"`{}` is used only by `{}`, so it belongs in `{}`'s file, `{there}`",
							info.name, user.name, user.name
						),
					)
					.label(
						tree.file(user.file).span(user.names[0]),
						"the one type using it",
					)
					.help(format!("move it into `{there}`"));
					report.emit(diagnostic);
				}
			}
		}
	}
}
