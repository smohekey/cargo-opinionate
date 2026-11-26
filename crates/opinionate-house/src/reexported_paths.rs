use std::collections::{BTreeMap, BTreeSet};

use opinionate::{
	Edit, Fix, Report, Rule, Safety, SourceTree, Workspace,
	syntax::{AstNode, TextRange, ast},
};

use crate::{
	ItemVisibility, ModuleScope, Reexport, Site, SiteKind, byte_range, has_comment, is_within,
	same_cfg, scopes, segment_text, sites, source_diagnostic, walk,
};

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

struct Context<'a> {
	tree: &'a SourceTree,
	/// Each crate's modules' re-exports.
	reexports: Vec<Vec<Vec<Reexport>>>,
	/// Each crate's modules' scopes.
	scopes: &'a [Vec<ModuleScope>],
}

/// A path through a child to an item its parent re-exports.
struct Found {
	/// The index of the segment naming the item; the child's is the one before.
	consumed: usize,
	item: String,
	/// The name the parent re-exports it as.
	name: String,
	/// Whether the path starts at the child's name, in the parent.
	bare: bool,
	/// The crate the path walks, the child it goes through, and that child's parent.
	krate: usize,
	child: usize,
	parent: usize,
	/// Whether it goes into the package's library from another of its crates.
	into_library: bool,
	/// From the child's segment to the item's name.
	span: TextRange,
	/// The path to write instead.
	suggested: String,
}

impl Context<'_> {
	fn check(&self, krate: usize, site: &Site) -> Option<Found> {
		if site.leading_colons {
			return None;
		}
		if let SiteKind::Use { entry, at } = &site.kind {
			if entry.glob {
				return None;
			}
			if let Some(at) = at
				&& self.reexports[krate][site.module]
					.iter()
					.any(|reexport| reexport.at == *at)
			{
				return None;
			}
		}
		let source = &self.tree.crates()[krate];
		let walked = walk(self.tree, krate, site.module, &site.segments)?;
		let consumed = walked.consumed;
		if consumed == 0 || consumed >= site.segments.len() {
			return None;
		}
		if matches!(
			site.segments[consumed - 1].as_str(),
			"self" | "super" | "crate"
		) {
			return None;
		}
		let child = walked.last();
		let target = &self.tree.crates()[walked.krate];
		let parent = target.module(child).parent()?;
		let bare = walked.modules.len() == 1;
		if bare && (walked.into_library || parent != site.module) {
			return None;
		}
		if !walked.into_library && is_within(source, site.module, child) {
			return None;
		}
		let item = &site.segments[consumed];
		let name = self.reexported(walked.krate, parent, child, item, walked.into_library)?;
		let child_node = &site.nodes[consumed - 1];
		let item_node = &site.nodes[consumed];
		// From the child's segment to the item's name when they're written together; else, in a
		// group (`c::{X, Y}`), the item's name.
		let together = match &site.kind {
			SiteKind::Written => true,
			SiteKind::Use { .. } => {
				let tree_of =
					|node: &ast::PathSegment| node.syntax().ancestors().find_map(ast::UseTree::cast);
				tree_of(child_node) == tree_of(item_node)
			}
		};
		let span = if together {
			TextRange::new(
				child_node.syntax().text_range().start(),
				name_end(item_node),
			)
		} else {
			TextRange::new(item_node.syntax().text_range().start(), name_end(item_node))
		};
		let mut suggested: Vec<String> = site.segments[..consumed - 1].to_vec();
		if bare {
			suggested.push("self".to_owned());
		}
		suggested.push(name.clone());
		suggested.extend(site.segments[consumed + 1..].iter().cloned());
		Some(Found {
			consumed,
			item: item.clone(),
			name,
			bare,
			krate: walked.krate,
			child,
			parent,
			into_library: walked.into_library,
			span,
			suggested: suggested.join("::"),
		})
	}

	/// The name module `parent` of crate `krate` re-exports `item` of its child `child` as, when a
	/// path may go through it: its own name when there's a re-export under it, else an alias.
	fn reexported(
		&self,
		krate: usize,
		parent: usize,
		child: usize,
		item: &str,
		into_library: bool,
	) -> Option<String> {
		let own_cfg = self.item_cfg(krate, child, item);
		self.reexports[krate][parent]
			.iter()
			.filter(|reexport| {
				reexport.child == child
					&& reexport.item.as_deref() == Some(item)
					&& (reexport.cfg.is_empty() || same_cfg(&reexport.cfg, &own_cfg))
					&& (reexport.visibility == ItemVisibility::Public
						|| !into_library && reexport.visibility == ItemVisibility::Crate)
			})
			.min_by_key(|reexport| reexport.name.as_deref() != Some(item))?
			.name
			.clone()
	}

	/// The `cfg`s item `item` of module `child` is built under: its module's, and those on its own
	/// declaration, or on the `use` bringing it in there.
	fn item_cfg(&self, krate: usize, child: usize, item: &str) -> Vec<String> {
		let mut cfg = self.tree.crates()[krate].module(child).cfg().to_vec();
		let scope = &self.scopes[krate][child];
		match scope.items.iter().find(|declared| declared.name == item) {
			Some(declared) => cfg.extend(declared.cfg.iter().cloned()),
			None => {
				if let Some(scope_use) = scope.uses.iter().find(|scope_use| {
					scope_use
						.entries
						.iter()
						.any(|entry| entry.bound() == Some(item))
				}) {
					cfg.extend(scope_use.cfg.iter().cloned());
				}
			}
		}
		cfg
	}

	/// The fix for `found`, or why there's none.
	fn fix(
		&self,
		krate: usize,
		site: &Site,
		found: &Found,
		fixed: &mut BTreeSet<(usize, usize)>,
	) -> Result<Option<Fix>, String> {
		let source = &self.tree.crates()[krate];
		let module = source.module(site.module);
		let file = self.tree.file_of(module);
		let child_node = &site.nodes[found.consumed - 1];
		let item_node = &site.nodes[found.consumed];
		let span = TextRange::new(
			child_node.syntax().text_range().start(),
			name_end(item_node),
		);
		let replace = |range: TextRange, text: String| {
			Ok(Some(Fix::new(
				Safety::Safe,
				format!("reach `{}` through the parent", found.item),
				vec![Edit::new(file.path(), byte_range(range), text)],
			)))
		};
		let renamed = |text: &str| {
			if found.bare {
				format!("self::{text}")
			} else {
				text.to_owned()
			}
		};
		let SiteKind::Use { entry, .. } = &site.kind else {
			return replace(span, renamed(&found.name));
		};
		let tree_of = |node: &ast::PathSegment| node.syntax().ancestors().find_map(ast::UseTree::cast);
		let (Some(child_tree), Some(item_tree)) = (tree_of(child_node), tree_of(item_node)) else {
			return Ok(None);
		};
		let leaf = found.consumed + 1 == site.segments.len();
		if child_tree == item_tree {
			if entry.self_leaf && leaf && found.name != found.item {
				return Err(format!(
					"no fix is offered, as `{}::{{self}}` would bring in `{}` under another name",
					found.item, found.name
				));
			}
			let alias =
				child_tree == entry.tree && leaf && entry.alias.is_none() && found.name != found.item;
			let item_text = item_node
				.name_ref()
				.map(|name| name.syntax().to_string())
				.unwrap_or_else(|| found.item.clone());
			let text = if alias {
				format!("{} as {item_text}", renamed(&found.name))
			} else {
				renamed(&found.name)
			};
			return replace(span, text);
		}
		// The child's segment ends a prefix the group shares, `c` in `crate::a::c::{X, Y}`: what the
		// parent re-exports moves out to it, and the rest stays under the child.
		let regrouped = self.regroup(file.text(), &child_tree, child_node, found)?;
		if !fixed.insert((
			site.module,
			usize::from(child_tree.syntax().text_range().start()),
		)) {
			return Ok(None);
		}
		replace(child_tree.syntax().text_range(), regrouped)
	}

	/// The text replacing `group`, a tree whose path ends at the child (`crate::a::c::{X, Y}`), with
	/// what the parent re-exports moved out of the child: `crate::a::{X, c::Y}`.
	fn regroup(
		&self,
		text: &str,
		group: &ast::UseTree,
		child_node: &ast::PathSegment,
		found: &Found,
	) -> Result<String, String> {
		let lost = || "no fix is offered, as a comment in the group would be lost".to_owned();
		if has_comment(group.syntax()) {
			return Err(lost());
		}
		let (Some(path), Some(list)) = (group.path(), group.use_tree_list()) else {
			return Err(lost());
		};
		let mut moved = Vec::new();
		let mut kept = Vec::new();
		for element in list.use_trees() {
			let written = element.syntax().to_string();
			let first = element.path().and_then(|path| path.first_segment());
			let Some(first) = first else {
				kept.push(written);
				continue;
			};
			let item = segment_text(&first);
			let reexported = (!matches!(item.as_str(), "self" | "super" | "crate"))
				.then(|| {
					self.reexported(
						found.krate,
						found.parent,
						found.child,
						&item,
						found.into_library,
					)
				})
				.flatten();
			let Some(name) = reexported else {
				kept.push(written);
				continue;
			};
			if name == item {
				moved.push(written);
				continue;
			}
			// Under another name: only a plain leaf can move, keeping the name it brings in.
			let plain = element.use_tree_list().is_none()
				&& element.star_token().is_none()
				&& element
					.path()
					.is_some_and(|path| path.qualifier().is_none());
			if !plain {
				kept.push(written);
				continue;
			}
			moved.push(match element.rename() {
				Some(rename) => format!("{name} {}", rename.syntax()),
				None => format!("{name} as {}", first.syntax()),
			});
		}
		if moved.is_empty() {
			return Err(format!(
				"no fix is offered, as `{}` would come in under another name",
				found.item
			));
		}
		let child_text = child_node.syntax().to_string();
		let mut inner = Vec::new();
		if found.bare {
			inner.push(match moved.as_slice() {
				[one] => format!("self::{one}"),
				many => format!("self::{{{}}}", many.join(", ")),
			});
		} else {
			inner.extend(moved);
		}
		match kept.as_slice() {
			[] => {}
			[only] if only == "self" => inner.push(child_text),
			[only] => inner.push(format!("{child_text}::{only}")),
			many => inner.push(format!("{child_text}::{{{}}}", many.join(", "))),
		}
		// What the group's path says before the child: `crate::a` in `crate::a::c`.
		let before = &text[usize::from(path.syntax().text_range().start())
			..usize::from(child_node.syntax().text_range().start())];
		let prefix = before.strip_suffix("::").unwrap_or(before);
		Ok(match (prefix.is_empty(), inner.as_slice()) {
			(true, [one]) => one.clone(),
			(true, many) => format!("{{{}}}", many.join(", ")),
			(false, [one]) => format!("{prefix}::{one}"),
			(false, many) => format!("{prefix}::{{{}}}", many.join(", ")),
		})
	}
}

/// Where a segment's name ends, before any generic arguments.
fn name_end(segment: &ast::PathSegment) -> opinionate::syntax::TextSize {
	segment
		.name_ref()
		.map(|name| name.syntax().text_range().end())
		.unwrap_or_else(|| segment.syntax().text_range().end())
}
