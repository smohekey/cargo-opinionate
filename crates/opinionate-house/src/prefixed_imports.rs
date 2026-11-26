use std::collections::BTreeSet;

use opinionate::{Edit, Fix, Report, Rule, Safety, Workspace, syntax::AstNode};

use crate::{
	ModuleScope, UseEntry, block_scope, block_uses, child_named, entries, is_external, scopes,
	source_diagnostic,
};

/// A `use` of something in the crate starts with `self::`, `super::` or `crate::`, so a reader
/// can tell a local path from an external crate's. It fires only on a first segment it can place:
/// a module the module declares, an item it declares, or a name another `use` there brings in. A
/// name it can't place (a prelude name, a module a macro generates) is left alone. Prefixing a
/// declared module or item with `self::` names the same thing, so that fix is safe; a name another
/// `use` brings in gets no fix, as its right prefix is that `use`'s.
pub struct PrefixedImports;

impl Rule for PrefixedImports {
	fn id(&self) -> &'static str {
		"prefixed-imports"
	}

	fn summary(&self) -> &'static str {
		"A `use` of something in the crate starts with `self::`, `super::` or `crate::`."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let Ok(tree) = workspace.sources() else {
			return;
		};
		for (krate, source) in tree.crates().iter().enumerate() {
			let scopes = scopes(tree, krate);
			for (index, module) in source.modules().iter().enumerate() {
				let file = tree.file_of(module);
				let scope = &scopes[index];
				let module_entries: Vec<&UseEntry> = scope
					.uses
					.iter()
					.flat_map(|scope_use| &scope_use.entries)
					.collect();
				// A shared first segment, `a` in `use a::{B, C};`, is reported once.
				let mut seen = BTreeSet::new();
				let mut found = Vec::new();
				for entry in &module_entries {
					let bound = bound_elsewhere(module_entries.iter().copied(), entry);
					if let Some(local) = classify(entry, source, index, scope, &scopes[0], bound) {
						found.push(((*entry).clone(), local));
					}
				}
				for item in block_uses(module, file) {
					let (declared, block_items) = block_scope(&item);
					let block_entries: Vec<UseEntry> = block_items.iter().flat_map(entries).collect();
					for entry in entries(&item) {
						let Some(first) = entry.segments.first() else {
							continue;
						};
						if declared.contains(first) {
							continue;
						}
						let local = if bound_elsewhere(block_entries.iter(), &entry)(first) {
							Some(Local::Bound)
						} else {
							let bound = bound_elsewhere(module_entries.iter().copied(), &entry);
							classify(&entry, source, index, scope, &scopes[0], bound)
						};
						if let Some(local) = local {
							found.push((entry, local));
						}
					}
				}
				for (entry, local) in found {
					let Some(first) = entry.nodes.first() else {
						continue;
					};
					let range = first.syntax().text_range();
					if !seen.insert(range.start()) {
						continue;
					}
					let name = &entry.segments[0];
					let mut path = entry.segments.join("::");
					if entry.glob {
						path.push_str("::*");
					}
					let diagnostic = source_diagnostic(
						workspace,
						source,
						file,
						range,
						format!("`use {path}` doesn't say where `{name}` is"),
					);
					let diagnostic = match local {
						Local::Module | Local::Item => {
							let what = if local == Local::Module {
								"a module"
							} else {
								"an item"
							};
							let start = usize::from(range.start());
							diagnostic
								.help(format!(
									"`{name}` is {what} `{}` declares: write `self::{path}`",
									module.display_path()
								))
								.fix(Some(Fix::new(
									Safety::Safe,
									"start the path with `self::`",
									vec![Edit::new(file.path(), start..start, "self::")],
								)))
						}
						Local::Bound => diagnostic.help(format!(
							"`{name}` is a name another `use` brings in: start this path where that \
							 one does"
						)),
					};
					report.emit(diagnostic);
				}
			}
		}
	}
}

/// What a path's first segment is, when it's known to be local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Local {
	/// A module the module declares.
	Module,
	/// An item the module declares.
	Item,
	/// A name another `use` brings in.
	Bound,
}

/// What `entry`'s first segment is, in module `index` with scope `scope`; None when it's prefixed
/// already, or can't be placed. `bound` says whether a name is brought in by another `use`.
fn classify(
	entry: &UseEntry,
	source: &opinionate::SourceCrate,
	index: usize,
	scope: &ModuleScope,
	root: &ModuleScope,
	bound: impl Fn(&str) -> bool,
) -> Option<Local> {
	if entry.leading_colons {
		return None;
	}
	let first = entry.segments.first()?;
	if matches!(first.as_str(), "crate" | "self" | "super" | "Self")
		|| is_external(first, source.target(), root, scope)
	{
		return None;
	}
	if child_named(source, index, first).is_some() {
		Some(Local::Module)
	} else if scope.declares(first) && !scope.declares_macro(first) {
		Some(Local::Item)
	} else if bound(first) {
		Some(Local::Bound)
	} else {
		None
	}
}

/// Whether a name is brought in by one of `entries` other than `entry`.
fn bound_elsewhere<'a>(
	entries: impl Iterator<Item = &'a UseEntry> + Clone,
	entry: &UseEntry,
) -> impl Fn(&str) -> bool {
	let own = entry.tree.syntax().text_range();
	move |name| {
		entries
			.clone()
			.any(|other| other.tree.syntax().text_range() != own && other.bound() == Some(name))
	}
}
