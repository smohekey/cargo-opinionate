use std::collections::{BTreeMap, BTreeSet};

use opinionate::{Fix, Report, Rule, Workspace, syntax::TextRange};

use crate::{Context, ModuleScope, Reexport, scopes, sites, source_diagnostic};

/// A path reaches an item through its parent's re-export, not through the child declaring it:
/// `crate::a::Bar`, not `crate::a::foo::Bar`, when `a` has `pub use self::foo::Bar;`. Paths in
/// `use`s, types, expressions and patterns count; those in macro calls aren't seen. Within a
/// crate `pub` and `pub(crate)` re-exports count; from a package's other crates into its library,
/// only `pub` ones. A re-export under a `cfg` counts only when that's the item's own (its module's
/// and its own), so the shorter path is there whenever the item is. Left alone: the re-export
/// itself, paths ending at a module, globs, and the child's own paths. In a group, `foo::{Bar, Baz}`,
/// the names the parent re-exports move out to it and the rest stay. Both paths name the same
/// item, so the fix is safe.
pub struct ReexportedPaths;

impl Rule for ReexportedPaths {
	fn id(&self) -> &'static str {
		"reexported-paths"
	}

	fn summary(&self) -> &'static str {
		"A path reaches an item through its parent's re-export, not through the child declaring it."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let Ok(tree) = workspace.sources() else {
			return;
		};
		let all_scopes: Vec<Vec<ModuleScope>> = (0..tree.crates().len())
			.map(|krate| scopes(tree, krate))
			.collect();
		let reexports: Vec<Vec<Vec<Reexport>>> = all_scopes
			.iter()
			.enumerate()
			.map(|(krate, scopes)| {
				scopes
					.iter()
					.enumerate()
					.map(|(module, scope)| scope.reexports(tree, krate, module))
					.collect()
			})
			.collect();
		let context = Context {
			tree,
			reexports,
			scopes: &all_scopes,
		};
		// What each crate finds, by the place in a file it's found at: a file several crates have as
		// a module (a library's and a binary's, or a test crates' shared `support`) is fixed only when
		// they all find the same, since one crate's re-export isn't another's.
		let mut found_at: BTreeMap<(usize, u32, u32), Vec<(usize, Finding)>> = BTreeMap::new();
		for (krate, source) in tree.crates().iter().enumerate() {
			// A shared prefix, `c` in `use crate::a::c::{X, Y};`, is fixed once.
			let mut fixed = BTreeSet::new();
			for site in sites(tree, krate, &all_scopes[krate]) {
				let Some(found) = context.check(krate, &site) else {
					continue;
				};
				let fix = context.fix(krate, &site, &found, &mut fixed);
				let written = site.segments[..=found.consumed].join("::");
				let message = if found.name == found.item {
					format!(
						"`{written}` goes through `{}`, but its parent re-exports `{}`",
						site.segments[found.consumed - 1],
						found.item
					)
				} else {
					format!(
						"`{written}` goes through `{}`, but its parent re-exports `{}` as `{}`",
						site.segments[found.consumed - 1],
						found.item,
						found.name
					)
				};
				found_at
					.entry((
						source.module(site.module).file(),
						found.span.start().into(),
						found.span.end().into(),
					))
					.or_default()
					.push((
						krate,
						Finding {
							message,
							help: format!("write `{}`", found.suggested),
							fix,
						},
					));
			}
		}
		let mut crates_of: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
		for (krate, source) in tree.crates().iter().enumerate() {
			for module in source.modules() {
				crates_of.entry(module.file()).or_default().insert(krate);
			}
		}
		for ((file_index, start, end), findings) in found_at {
			let file = tree.file(file_index);
			let span = TextRange::new(start.into(), end.into());
			let finders: BTreeSet<usize> = findings.iter().map(|(krate, _)| *krate).collect();
			let agreed = crates_of.get(&file_index) == Some(&finders)
				&& findings
					.iter()
					.all(|(_, finding)| finding.fix == findings[0].1.fix);
			for (krate, finding) in findings {
				let diagnostic = source_diagnostic(
					workspace,
					&tree.crates()[krate],
					file,
					span,
					finding.message,
				)
				.help(finding.help);
				let diagnostic = match finding.fix {
					Ok(fix) if agreed => diagnostic.fix(fix),
					Err(why) if agreed => diagnostic.note(why),
					_ => diagnostic.note(
						"no fix is offered, as this file is a module of more than one crate, and the \
						 path doesn't reach the same re-export in each",
					),
				};
				report.emit(diagnostic);
			}
		}
	}
}

/// What one crate finds at a place: the diagnostic's text, and its fix or why there's none.
struct Finding {
	message: String,
	help: String,
	fix: Result<Option<Fix>, String>,
}
