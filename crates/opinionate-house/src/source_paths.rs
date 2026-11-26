//! Following paths through a crate's module tree, and finding the paths a module writes.

use opinionate::{
	Module, RustFile, SourceCrate, SourceTree,
	syntax::{
		AstNode, WalkEvent,
		ast::{self, HasModuleItem},
	},
};

use crate::{ModuleScope, segment_text};

/// Where a path leads through modules: the crate it walks, the modules it steps into, and how many
/// of its segments those take; the rest name something in the last of them.
#[derive(Clone, Debug)]
pub(crate) struct Walk {
	/// The index of the crate walked, in the source tree: the path's own, or its package's library.
	pub(crate) krate: usize,
	/// Every module it's in on the way, the one it starts from first.
	pub(crate) modules: Vec<usize>,
	/// How many segments lead to the last of `modules`.
	pub(crate) consumed: usize,
	/// Whether it went into the package's library from another of the package's crates.
	pub(crate) into_library: bool,
}

impl Walk {
	/// The module it ends in.
	pub(crate) fn last(&self) -> usize {
		*self.modules.last().expect("a walk is in a module")
	}
}

/// Walk `segments`, written in module `module` of crate `krate`, through module names: from
/// `crate`, `self`, `super`, a child module's name, or, in the package's other crates, its
/// library's name. None for any other start: an external crate, an item, a name a `use` brings in,
/// a path past the crate root.
pub(crate) fn walk(
	tree: &SourceTree,
	krate: usize,
	module: usize,
	segments: &[String],
) -> Option<Walk> {
	let first = segments.first()?;
	let source = &tree.crates()[krate];
	let (krate, mut current, mut consumed, into_library) = match first.as_str() {
		"crate" => (krate, 0, 1, false),
		"self" => (krate, module, 1, false),
		"super" => {
			let supers = segments
				.iter()
				.take_while(|segment| *segment == "super")
				.count();
			let mut at = module;
			for _ in 0..supers {
				at = source.module(at).parent()?;
			}
			(krate, at, supers, false)
		}
		name => match child_named(source, module, name) {
			Some(child) => (krate, child, 1, false),
			// The library's tree, from its root.
			None => (library_named(tree, krate, name)?, 0, 1, true),
		},
	};
	let mut modules = vec![current];
	while let Some(segment) = segments.get(consumed) {
		let Some(child) = child_named(&tree.crates()[krate], current, segment) else {
			break;
		};
		modules.push(child);
		current = child;
		consumed += 1;
	}
	Some(Walk {
		krate,
		modules,
		consumed,
		into_library,
	})
}

/// What `segments`, a `use` path or a path written in module `module` of crate `krate`, names: the
/// module declaring it and the name it's declared by, following the `use`s that bring it in (up to
/// 16 of them); None when that's outside the crate or can't be found. A module named whole is
/// named by the module declaring it. Segments past the item (an associated item) are left off.
pub(crate) fn resolve(
	tree: &SourceTree,
	krate: usize,
	scopes: &[ModuleScope],
	module: usize,
	segments: &[String],
) -> Option<(usize, String)> {
	resolve_from(tree, krate, scopes, module, segments, 0)
}

/// What `segments`, written in a type, an expression or a pattern of module `module`, names, as
/// [`resolve`] tells; a first segment that isn't `crate`, `self`, `super` or a child module is
/// looked up in the module's scope, as rustc does for a path outside a `use`.
pub(crate) fn resolve_written(
	tree: &SourceTree,
	krate: usize,
	scopes: &[ModuleScope],
	module: usize,
	segments: &[String],
) -> Option<(usize, String)> {
	let first = segments.first()?;
	let source = &tree.crates()[krate];
	if matches!(first.as_str(), "crate" | "self" | "super")
		|| child_named(source, module, first).is_some()
	{
		resolve(tree, krate, scopes, module, segments)
	} else {
		bound_in(tree, krate, scopes, module, first, segments, 0)
	}
}

/// The module declaring what `segments`, written in module `module` of crate `krate`, names, as
/// [`resolve`] tells.
pub(crate) fn declaring(
	tree: &SourceTree,
	krate: usize,
	scopes: &[ModuleScope],
	module: usize,
	segments: &[String],
) -> Option<usize> {
	resolve(tree, krate, scopes, module, segments).map(|(declaring, _)| declaring)
}

fn resolve_from(
	tree: &SourceTree,
	krate: usize,
	scopes: &[ModuleScope],
	module: usize,
	segments: &[String],
	depth: usize,
) -> Option<(usize, String)> {
	if depth > 16 {
		return None;
	}
	let walked = walk(tree, krate, module, segments)?;
	if walked.krate != krate {
		return None;
	}
	let source = &tree.crates()[krate];
	let at = walked.last();
	if walked.consumed == segments.len() {
		let named = source.module(at);
		return Some((named.parent()?, named.name()?.to_owned()));
	}
	bound_in(
		tree,
		krate,
		scopes,
		at,
		&segments[walked.consumed],
		segments,
		depth,
	)
}

/// What `name` names in module `at`: an item it declares, or what one of its `use`s brings in,
/// other than the one `segments`, being resolved, is.
fn bound_in(
	tree: &SourceTree,
	krate: usize,
	scopes: &[ModuleScope],
	at: usize,
	name: &str,
	segments: &[String],
	depth: usize,
) -> Option<(usize, String)> {
	let scope = &scopes[at];
	if scope.declares(name) || scope.declares_macro(name) {
		return Some((at, name.to_owned()));
	}
	scope
		.uses
		.iter()
		.flat_map(|scope_use| &scope_use.entries)
		.find(|entry| {
			entry.bound() == Some(name) && !entry.leading_colons && entry.segments != segments
		})
		.and_then(|entry| resolve_from(tree, krate, scopes, at, &entry.segments, depth + 1))
}

/// The child module of `module` named `name`.
pub(crate) fn child_named(source: &SourceCrate, module: usize, name: &str) -> Option<usize> {
	source
		.module(module)
		.children()
		.iter()
		.copied()
		.find(|&child| source.module(child).name() == Some(name))
}

/// The index of the library crate called `name` that's in the same package as `krate`, when `krate`
/// is another of its crates (a binary, a test).
fn library_named(tree: &SourceTree, krate: usize, name: &str) -> Option<usize> {
	let source = &tree.crates()[krate];
	if source.target().is_library() {
		return None;
	}
	tree.crates().iter().position(|other| {
		other.member() == source.member()
			&& other.target().is_library()
			&& other.target().name() == name
	})
}

/// The paths `module` writes outside its `use`s, attributes and visibilities, each whole (not the
/// `a::b` inside `a::b::c`): in types, expressions and patterns. Paths inside macro calls aren't
/// parsed, so they aren't here, nor are those in a module declared inside a function, which is a
/// scope of its own.
pub(crate) fn written_paths(module: &Module, file: &RustFile) -> Vec<ast::Path> {
	let mut paths = Vec::new();
	for item in module.items(file) {
		if matches!(item, ast::Item::Module(_) | ast::Item::Use(_)) {
			continue;
		}
		let mut preorder = item.syntax().preorder();
		while let Some(event) = preorder.next() {
			let WalkEvent::Enter(node) = event else {
				continue;
			};
			let kind = node.kind();
			if ast::Attr::can_cast(kind)
				|| ast::Visibility::can_cast(kind)
				|| ast::UseTree::can_cast(kind)
				|| ast::Module::can_cast(kind)
			{
				preorder.skip_subtree();
				continue;
			}
			// A whole path, not the `a::b` inside `a::b::c`; its own segments may hold paths of their
			// own (generic arguments), so the walk goes on inside it.
			if let Some(path) = ast::Path::cast(node)
				&& path.parent_path().is_none()
			{
				paths.push(path);
			}
		}
	}
	paths
}

/// The `use`s inside `module`'s items (in function bodies and other blocks), not its own, nor
/// those in a module declared inside a function.
pub(crate) fn block_uses(module: &Module, file: &RustFile) -> Vec<ast::Use> {
	let mut uses = Vec::new();
	for item in module.items(file) {
		if matches!(item, ast::Item::Module(_) | ast::Item::Use(_)) {
			continue;
		}
		let mut preorder = item.syntax().preorder();
		while let Some(event) = preorder.next() {
			let WalkEvent::Enter(node) = event else {
				continue;
			};
			if ast::Module::can_cast(node.kind()) {
				preorder.skip_subtree();
			} else if let Some(found) = ast::Use::cast(node) {
				uses.push(found);
				preorder.skip_subtree();
			}
		}
	}
	uses
}

/// The block holding `item` (a function body, say): the names its items declare, which a `use`
/// there may name without a prefix, since `self::` there would mean the module; and its `use`s.
pub(crate) fn block_scope(item: &ast::Use) -> (Vec<String>, Vec<ast::Use>) {
	use opinionate::syntax::ast::HasName;
	let Some(list) = item.syntax().ancestors().find_map(ast::StmtList::cast) else {
		return (Vec::new(), Vec::new());
	};
	let items: Vec<ast::Item> = list
		.statements()
		.filter_map(|statement| match statement {
			ast::Stmt::Item(item) => Some(item),
			_ => None,
		})
		.chain(list.items())
		.collect();
	let names = items
		.iter()
		.filter_map(|item| {
			let name = match item {
				ast::Item::Struct(it) => it.name(),
				ast::Item::Enum(it) => it.name(),
				ast::Item::Union(it) => it.name(),
				ast::Item::Trait(it) => it.name(),
				ast::Item::Fn(it) => it.name(),
				ast::Item::TypeAlias(it) => it.name(),
				ast::Item::Const(it) => it.name(),
				ast::Item::Static(it) => it.name(),
				ast::Item::Module(it) => it.name(),
				ast::Item::MacroRules(it) => it.name(),
				_ => None,
			}?;
			Some(name.text().trim_start_matches("r#").to_owned())
		})
		.collect();
	let uses = items
		.into_iter()
		.filter_map(|item| match item {
			ast::Item::Use(item) => Some(item),
			_ => None,
		})
		.collect();
	(names, uses)
}

/// The segments of `path`, each as code names it.
pub(crate) fn segments(path: &ast::Path) -> Vec<String> {
	path
		.segments()
		.map(|segment| segment_text(&segment))
		.collect()
}

/// Whether `path` starts with `::`, naming an external crate.
pub(crate) fn leading_colons(path: &ast::Path) -> bool {
	path
		.first_segment()
		.and_then(|segment| segment.coloncolon_token())
		.is_some()
}
