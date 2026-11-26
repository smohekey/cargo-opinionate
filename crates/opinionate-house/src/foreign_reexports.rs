use opinionate::{Report, Rule, SourceCrate, SourceTree, Workspace, syntax::AstNode};

use crate::{ItemVisibility, ModuleScope, is_within, scopes, source_diagnostic, walk};

/// A module re-exports only from its own child modules, or its own items: what a child declares,
/// or what the child re-exports in turn, pulled up a level (a crate root's facade). It doesn't
/// reach past its child, `pub use self::child::grandchild::Thing;`, which `child` re-exports
/// instead, nor outside itself, `pub use crate::other::Thing;`. Re-exports of external crates'
/// items, and of what the rule can't resolve (a glob's names, a module a macro generates), are
/// left alone. There's no fix, as removing a re-export changes what other code can name.
pub struct ForeignReexports;

impl Rule for ForeignReexports {
	fn id(&self) -> &'static str {
		"foreign-reexports"
	}

	fn summary(&self) -> &'static str {
		"A module re-exports only its own items and what its own child modules declare or re-export."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let Ok(tree) = workspace.sources() else {
			return;
		};
		for (krate, source) in tree.crates().iter().enumerate() {
			let scopes = scopes(tree, krate);
			for (index, module) in source.modules().iter().enumerate() {
				let file = tree.file_of(module);
				for scope_use in &scopes[index].uses {
					if !matches!(
						scope_use.visibility,
						ItemVisibility::Public | ItemVisibility::Crate
					) {
						continue;
					}
					for entry in &scope_use.entries {
						if entry.glob || entry.leading_colons {
							continue;
						}
						let Some(reach) = reach(tree, krate, &scopes, index, &entry.segments, 0) else {
							continue;
						};
						let name = entry.segments.last().cloned().unwrap_or_default();
						let here = module.display_path();
						let (message, help) = match reach {
							Reach::PastChild { child, at } => (
								format!(
									"`{here}` re-exports `{name}` from `{}`, past its own child `{}`",
									source.module(at).display_path(),
									source.module(child).name().unwrap_or_default()
								),
								format!(
									"have `{}` re-export it, and pull it up from there",
									source.module(child).display_path()
								),
							),
							Reach::Outside { declaring } => {
								let there = source.module(declaring).display_path();
								(
									format!(
										"`{here}` re-exports `{name}`, which `{there}` declares, outside \
										 `{here}`"
									),
									match source.module(declaring).parent() {
										Some(parent) => format!(
											"re-export it from `{}`, which declares `{there}`, and refer \
											 to it through there",
											source.module(parent).display_path()
										),
										None => format!("refer to it as `crate::{name}`"),
									},
								)
							}
						};
						// The entry's own part of the tree: `Thing` in `self::{a::b::Thing, …}`.
						let range = entry.tree.syntax().text_range();
						report.emit(source_diagnostic(workspace, source, file, range, message).help(help));
					}
				}
			}
		}
	}
}

/// Where a re-export reaches that it shouldn't.
enum Reach {
	/// Into module `at`, below the module's own child `child`.
	PastChild { child: usize, at: usize },
	/// To an item that module `declaring`, outside the module, declares.
	Outside { declaring: usize },
}

/// Where the re-export of `segments` from module `module` of crate `krate` reaches, when that's
/// past its own children or outside it; None when it's fine, or outside the crate, or can't be
/// told.
fn reach(
	tree: &SourceTree,
	krate: usize,
	scopes: &[ModuleScope],
	module: usize,
	segments: &[String],
	depth: usize,
) -> Option<Reach> {
	if depth > 16 {
		return None;
	}
	let walked = walk(tree, krate, module, segments)?;
	if walked.krate != krate {
		return None;
	}
	let source = &tree.crates()[krate];
	// A module named whole is reached where it's declared.
	let (at, item) = if walked.consumed == segments.len() {
		(source.module(walked.last()).parent()?, None)
	} else {
		(walked.last(), Some(&segments[walked.consumed]))
	};
	if at == module {
		let item = item?;
		let scope = &scopes[module];
		if scope.declares(item) || scope.declares_macro(item) {
			return None;
		}
		// `pub use self::Thing;`, with `Thing` brought in by another `use`: where that one reaches.
		let other = scope
			.uses
			.iter()
			.flat_map(|scope_use| &scope_use.entries)
			.find(|entry| {
				entry.bound() == Some(item.as_str()) && !entry.leading_colons && entry.segments != segments
			})?;
		return reach(tree, krate, scopes, module, &other.segments, depth + 1);
	}
	if source.module(at).parent() == Some(module) {
		return None;
	}
	if is_within(source, at, module) {
		return Some(Reach::PastChild {
			child: own_child(source, module, at)?,
			at,
		});
	}
	let declaring = declaring(tree, krate, scopes, module, segments, 0)?;
	if declaring == module || source.module(declaring).parent() == Some(module) {
		return None;
	}
	Some(Reach::Outside { declaring })
}

/// The child of `module` that `inner`, a module below it, is under.
fn own_child(source: &SourceCrate, module: usize, inner: usize) -> Option<usize> {
	std::iter::successors(Some(inner), |&at| source.module(at).parent())
		.find(|&at| source.module(at).parent() == Some(module))
}

/// The module declaring what `segments`, written in module `module` of crate `krate`, names,
/// following the `use`s that bring it in; None when that's outside the crate or can't be found.
/// For a module, it's the module declaring it.
fn declaring(
	tree: &SourceTree,
	krate: usize,
	scopes: &[ModuleScope],
	module: usize,
	segments: &[String],
	depth: usize,
) -> Option<usize> {
	if depth > 16 {
		return None;
	}
	let walked = walk(tree, krate, module, segments)?;
	if walked.krate != krate {
		return None;
	}
	let source = &tree.crates()[krate];
	if walked.consumed == segments.len() {
		return source.module(walked.last()).parent();
	}
	let at = walked.last();
	let name = &segments[walked.consumed];
	let scope = &scopes[at];
	if scope.declares(name) || scope.declares_macro(name) {
		return Some(at);
	}
	scope
		.uses
		.iter()
		.flat_map(|scope_use| &scope_use.entries)
		.find(|entry| {
			entry.bound() == Some(name.as_str()) && !entry.leading_colons && entry.segments != segments
		})
		.and_then(|entry| declaring(tree, krate, scopes, at, &entry.segments, depth + 1))
}
