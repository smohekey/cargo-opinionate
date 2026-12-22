use std::collections::{BTreeMap, BTreeSet};

use opinionate::{
	Edit, Fix, Report, Rule, Safety, SourceTree, TargetKind, Workspace,
	syntax::{AstNode, ast},
};

use crate::{
	DeclaredItem, ItemVisibility, ModuleScope, after_line, byte_range, child_named, has_comment,
	indent_at, is_within, leaf_text, prefix_text, publicly_reachable, same_cfg, scopes, sites,
	source_diagnostic, walk,
};

/// A module re-exports the items of each private module it declares that are meant for other
/// modules: every `pub` one, and each `pub(crate)` one a path outside the child reaches through
/// it, so other code can name them through the parent. "Its items" are those the child declares,
/// not what it re-exports itself. `pub mod` children, test-only children and macros aren't
/// counted, nor is a proc-macro crate's root, which can't re-export. A `pub(crate)` item the parent
/// imports with a private `use`, and that nothing else outside the child reaches, needs nothing
/// more: the parent is its only user. Library crates only.
///
/// The fix adds the re-exports, extending the parent's re-export of that child or adding one after
/// the parent's last `use` (or its last `mod` line), and is unsafe: it widens what other modules
/// can name, and a `pub` item made public API may turn out not to be, as rustc then says
/// (`private_interfaces`, `async_fn_in_trait`). It isn't offered where the re-export would go
/// unused, which rustc warns about: a `pub(crate)` one no path will go through, or a `pub` one
/// from a parent that isn't public all the way from the crate root.
pub struct ParentReexports;

impl Rule for ParentReexports {
	fn id(&self) -> &'static str {
		"parent-reexports"
	}

	fn summary(&self) -> &'static str {
		"A module re-exports the `pub` items of the private modules it declares, and the \
		 `pub(crate)` ones used outside them."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let Ok(tree) = workspace.sources() else {
			return;
		};
		// The crates each file is a module of: a library's and a binary's, say.
		let mut crates_of: CratesOf = BTreeMap::new();
		for (krate, source) in tree.crates().iter().enumerate() {
			for module in source.modules() {
				crates_of.entry(module.file()).or_default().insert(krate);
			}
		}
		for (krate, source) in tree.crates().iter().enumerate() {
			if !source.target().is_library() {
				continue;
			}
			let scopes = scopes(tree, krate);
			let reached = reached(tree, krate, &scopes);
			for (parent, module) in source.modules().iter().enumerate() {
				if module.is_test_only() || parent == 0 && source.target().kind() == TargetKind::ProcMacro {
					continue;
				}
				let context = Parent {
					krate,
					parent,
					scopes: &scopes,
					reached: &reached,
					crates_of: &crates_of,
				};
				check_parent(workspace, tree, &context, report);
			}
		}
	}
}

/// A child's item its parent doesn't re-export.
struct Missing {
	child: usize,
	item: DeclaredItem,
	/// The `cfg`s it's built under: its child's and its own.
	cfg: Vec<String>,
	/// Whether a path outside the child reaches it.
	reached: bool,
	/// Whether one of those paths will go through the parent once it re-exports the item: one in a
	/// file only crates that have the parent's file too have as a module. A path in a file a binary
	/// shares with the library goes on through the child, as the binary's root doesn't re-export
	/// it.
	reroutable: bool,
	/// Whether the parent imports it with a private `use`.
	imported: bool,
}

/// The items a path outside their module reaches through it, by module and name, with the modules
/// those paths are written in.
type Reached = BTreeMap<(usize, String), BTreeSet<usize>>;

/// The crates each file is a module of, by the file's index.
type CratesOf = BTreeMap<usize, BTreeSet<usize>>;

/// A module checked, and what's known of its crate.
struct Parent<'a> {
	krate: usize,
	parent: usize,
	scopes: &'a [ModuleScope],
	reached: &'a Reached,
	crates_of: &'a CratesOf,
}

fn check_parent(
	workspace: &Workspace,
	tree: &SourceTree,
	context: &Parent<'_>,
	report: &mut Report,
) {
	let Parent {
		krate,
		parent,
		scopes,
		reached,
		crates_of,
	} = *context;
	let source = &tree.crates()[krate];
	let module = source.module(parent);
	let scope = &scopes[parent];
	let reexports = scope.reexports(tree, krate, parent);
	// The parent's own private `use` of the very item (`use self::c::Item;`).
	let imported = |child: usize, name: &str| {
		scope.uses.iter().any(|scope_use| {
			scope_use.visibility == ItemVisibility::Private
				&& scope_use.entries.iter().any(|entry| {
					entry.bound() == Some(name)
						&& walk(tree, krate, parent, &entry.segments).is_some_and(|walked| {
							walked.krate == krate
								&& walked.last() == child
								&& walked.consumed + 1 == entry.segments.len()
						})
				})
		})
	};
	let mut missing = Vec::new();
	for &child in module.children() {
		let child_module = source.module(child);
		if child_module.is_public() || child_module.is_test_only() {
			continue;
		}
		for item in &scopes[child].items {
			if item.macro_def || item.cfg.iter().any(|cfg| cfg_is_test_only(cfg)) {
				continue;
			}
			let writers = reached.get(&(child, item.name.clone()));
			let is_imported = imported(child, &item.name);
			let needed = match item.visibility {
				ItemVisibility::Public => true,
				ItemVisibility::Crate => writers
					.is_some_and(|writers| !(is_imported && writers.iter().all(|&writer| writer == parent))),
				ItemVisibility::Private | ItemVisibility::Restricted => false,
			};
			let exported = reexports.iter().any(|reexport| {
				reexport.child == child && reexport.item.as_ref().is_none_or(|name| *name == item.name)
			});
			if needed && !exported {
				let mut cfg = child_module.cfg().to_vec();
				cfg.extend(item.cfg.iter().cloned());
				let parent_crates = crates_of.get(&module.file());
				let reroutable = writers.is_some_and(|writers| {
					writers.iter().any(|&writer| {
						let file = source.module(writer).file();
						crates_of
							.get(&file)
							.zip(parent_crates)
							.is_some_and(|(crates, parent_crates)| crates.is_subset(parent_crates))
					})
				});
				missing.push(Missing {
					child,
					item: item.clone(),
					cfg,
					reached: writers.is_some(),
					reroutable,
					imported: is_imported,
				});
			}
		}
	}
	// Two `cfg` sets that differ are taken to exclude each other: the `cfg(unix)` and
	// `cfg(windows)` twins of one name.
	let apart = |a: &[String], b: &[String]| !a.is_empty() && !b.is_empty() && !same_cfg(a, b);
	let taken = |at: usize| {
		let this = &missing[at];
		let name = this.item.name.as_str();
		scope.declares(name)
			|| child_named(source, parent, name).is_some()
			|| scope.uses.iter().any(|scope_use| {
				!apart(&scope_use.cfg, &this.cfg)
					&& scope_use
						.entries
						.iter()
						.any(|entry| entry.bound() == Some(name))
			})
			|| missing.iter().enumerate().any(|(other_at, other)| {
				other_at != at && other.item.name == name && !apart(&other.cfg, &this.cfg)
			})
	};
	let public_parent = publicly_reachable(source, parent);
	// The fixable ones, grouped by child, visibility and `cfg`: each group is one re-export.
	let mut groups: Vec<(usize, ItemVisibility, Vec<String>, Vec<usize>)> = Vec::new();
	let mut blocked = vec![false; missing.len()];
	// A `pub use` from a parent public all the way up is an export, never unused; anything else is
	// used only by the paths that will go through it.
	let fixable = |this: &Missing| {
		this.reroutable || public_parent && this.item.visibility == ItemVisibility::Public
	};
	for (at, this) in missing.iter().enumerate() {
		blocked[at] = this.imported || taken(at);
		if blocked[at] || !fixable(this) {
			continue;
		}
		let visibility = this.item.visibility;
		match groups.iter_mut().find(|(child, group_visibility, cfg, _)| {
			*child == this.child && *group_visibility == visibility && same_cfg(cfg, &this.cfg)
		}) {
			Some((_, _, _, members)) => members.push(at),
			None => groups.push((this.child, visibility, this.cfg.clone(), vec![at])),
		}
	}
	let mut fixes: Vec<Option<Fix>> = vec![None; missing.len()];
	for (child, visibility, cfg, members) in &groups {
		let names: Vec<&str> = members
			.iter()
			.map(|&at| missing[at].item.name.as_str())
			.collect();
		fixes[members[0]] = reexport_fix(tree, krate, parent, scope, *child, *visibility, cfg, &names);
	}
	let parent_path = module.display_path();
	for (at, this) in missing.iter().enumerate() {
		let child_module = source.module(this.child);
		let child_name = child_module.name().unwrap_or_default();
		let item_path = format!("{}::{}", child_module.display_path(), this.item.name);
		let message = match this.item.visibility {
			ItemVisibility::Public => {
				format!("`{item_path}` is `pub`, but `{parent_path}` doesn't re-export it")
			}
			_ => format!(
				"`{item_path}` is used outside `{child_name}`, but `{parent_path}` doesn't \
				 re-export it"
			),
		};
		let help = if this.imported {
			let other = match this.item.visibility {
				ItemVisibility::Public => "",
				_ => ", and other modules use it too",
			};
			format!(
				"`{parent_path}` imports it with a private `use`{other}: make that `use` `{}`",
				this.item.visibility.prefix().trim_end()
			)
		} else if blocked[at] {
			format!(
				"`{parent_path}` already has something named `{}` there, so it can't be \
				 re-exported under that name: rename one, or re-export it `as` another name",
				this.item.name
			)
		} else if fixable(this) {
			format!(
				"re-export it, `{}use self::{child_name}::{};` in `{parent_path}`, and refer to it \
				 through there",
				this.item.visibility.prefix(),
				this.item.name
			)
		} else if this.reached {
			format!(
				"the paths reaching it are in files another crate (a binary, say) has as modules too, \
				 so they can't go through a re-export in `{parent_path}` alone and it would go unused: \
				 have that crate use the library rather than declare the same modules"
			)
		} else {
			format!(
				"nothing outside `{child_name}` that this rule can see refers to it, and \
				 `{parent_path}` doesn't export it, so a re-export would go unused: narrow it to \
				 `pub(super)` or less if nothing else needs it, or re-export it"
			)
		};
		let diagnostic = source_diagnostic(
			workspace,
			source,
			tree.file_of(child_module),
			this.item.range,
			message,
		)
		.help(help)
		.fix(fixes[at].take());
		report.emit(diagnostic);
	}
}

/// The fix re-exporting `names` of module `child` from `parent`, at `visibility` and under `cfg`:
/// added to the parent's re-export of that child when it has one just like it, else in a `use`
/// of its own after the parent's last `use`, or its last `mod` line when it has none, so its `mod`
/// lines stay together.
#[allow(clippy::too_many_arguments)]
fn reexport_fix(
	tree: &SourceTree,
	krate: usize,
	parent: usize,
	scope: &ModuleScope,
	child: usize,
	visibility: ItemVisibility,
	cfg: &[String],
	names: &[&str],
) -> Option<Fix> {
	let source = &tree.crates()[krate];
	let parent_file = tree.file_of(source.module(parent));
	let child_module = source.module(child);
	let child_name = child_module.name()?;
	let shown = names.join("`, `");
	// Making a `pub` item public can show it was never public API: its signature names something
	// the crate keeps to itself, or it's a trait with `async fn`s.
	let message = match visibility {
		ItemVisibility::Public => format!(
			"re-export `{shown}` from `{}` (should rustc then warn about it as public API, \
			 `private_interfaces` or `async_fn_in_trait` say, it isn't public API: narrow it to \
			 `pub(crate)`)",
			source.module(parent).display_path()
		),
		_ => format!(
			"re-export `{shown}` from `{}`",
			source.module(parent).display_path()
		),
	};
	let reexports = scope.reexports(tree, krate, parent);
	let existing = scope.uses.iter().enumerate().find(|(index, scope_use)| {
		scope_use.visibility == visibility
			&& same_cfg(&scope_use.cfg, cfg)
			&& scope_use.attrs.len() == scope_use.cfg.len()
			&& !scope_use.entries.is_empty()
			&& scope_use
				.entries
				.iter()
				.enumerate()
				.all(|(entry_index, entry)| {
					entry.module_path() == scope_use.entries[0].module_path()
						&& reexports.iter().any(|reexport| {
							reexport.at == (*index, entry_index)
								&& reexport.child == child
								&& reexport.item.is_some()
						})
				})
			&& scope_use
				.item
				.use_tree()
				.is_some_and(|tree| !has_comment(tree.syntax()))
	});
	if let Some((_, scope_use)) = existing {
		let use_tree = scope_use.item.use_tree()?;
		let first = &scope_use.entries[0];
		let mut leaves: Vec<String> = scope_use.entries.iter().map(leaf_text).collect();
		leaves.extend(names.iter().map(|name| (*name).to_owned()));
		let text = format!(
			"{}::{{{}}}",
			prefix_text(first, first.module_path().len()),
			leaves.join(", ")
		);
		let edit = Edit::new(
			parent_file.path(),
			byte_range(use_tree.syntax().text_range()),
			text,
		);
		return Some(Fix::new(Safety::Unsafe, message, vec![edit]));
	}
	// After the parent's last `use`, else its last `mod` line, else the child's own.
	let (_, declaration) = child_module.declaration()?;
	let file = parent_file;
	let last_use = scope
		.uses
		.iter()
		.map(|scope_use| scope_use.item.syntax().text_range())
		.max_by_key(|range| range.end());
	let last_mod = source
		.module(parent)
		.items(file)
		.into_iter()
		.filter(|item| matches!(item, ast::Item::Module(_)))
		.map(|item| item.syntax().text_range())
		.max_by_key(|range| range.end());
	let range = last_use.or(last_mod).unwrap_or(declaration);
	let text = file.text();
	let indent = indent_at(text, usize::from(range.start()));
	let at = after_line(text, usize::from(range.end()));
	let list = match names {
		[name] => (*name).to_owned(),
		_ => format!("{{{}}}", names.join(", ")),
	};
	let mut insertion = String::new();
	for predicate in cfg {
		insertion.push_str(&format!("\n{indent}#[{predicate}]"));
	}
	insertion.push_str(&format!(
		"\n{indent}{}use self::{child_name}::{list};",
		visibility.prefix()
	));
	Some(Fix::new(
		Safety::Unsafe,
		message,
		vec![Edit::new(file.path(), at..at, insertion)],
	))
}

/// The items of crate `krate`'s modules that a path outside their module reaches through it, by
/// name, with the modules those paths are in: `crate::a::c::Item`, or `c::Item` in `a`. Paths in
/// test-only modules aren't counted, as a re-export only they use would go unused in a build.
fn reached(tree: &SourceTree, krate: usize, scopes: &[ModuleScope]) -> Reached {
	let source = &tree.crates()[krate];
	let mut reached = Reached::new();
	for site in sites(tree, krate, scopes) {
		if site.leading_colons || source.module(site.module).is_test_only() {
			continue;
		}
		let Some(walked) = walk(tree, krate, site.module, &site.segments) else {
			continue;
		};
		if walked.krate != krate || walked.consumed == 0 || walked.consumed >= site.segments.len() {
			continue;
		}
		if matches!(
			site.segments[walked.consumed - 1].as_str(),
			"self" | "super" | "crate"
		) {
			continue;
		}
		let child = walked.last();
		if is_within(source, site.module, child) {
			continue;
		}
		reached
			.entry((child, site.segments[walked.consumed].clone()))
			.or_default()
			.insert(site.module);
	}
	reached
}

/// Whether `cfg` holds only when testing: `cfg(test)`, or `cfg(all(…))` with `test` among its
/// predicates.
fn cfg_is_test_only(cfg: &str) -> bool {
	let cfg: String = cfg.split_whitespace().collect();
	let Some(predicate) = cfg
		.strip_prefix("cfg(")
		.and_then(|rest| rest.strip_suffix(')'))
	else {
		return false;
	};
	if predicate == "test" {
		return true;
	}
	let Some(all) = predicate
		.strip_prefix("all(")
		.and_then(|rest| rest.strip_suffix(')'))
	else {
		return false;
	};
	let mut depth = 0;
	let mut start = 0;
	let mut parts = Vec::new();
	for (at, character) in all.char_indices() {
		match character {
			'(' => depth += 1,
			')' => depth -= 1,
			',' if depth == 0 => {
				parts.push(&all[start..at]);
				start = at + 1;
			}
			_ => {}
		}
	}
	parts.push(&all[start..]);
	parts.contains(&"test")
}
