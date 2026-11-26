//! What the source-organisation rules know about a crate's types: where each is declared, its
//! impls, the types using it, and the files naming it; and from those, where it belongs.

use std::collections::{BTreeMap, BTreeSet};

use opinionate::{
	SourceTree,
	syntax::{
		AstNode, SyntaxNode, TextRange, WalkEvent,
		ast::{self, HasName, HasVisibility},
	},
};

use crate::{
	ItemVisibility, ModuleScope, entries, leading_colons, resolve, resolve_written, segments,
};

/// A crate's structs, enums, unions and traits, declared as module items (not in function bodies,
/// nor by macros), with what the source-organisation rules need to know about each. Paths are
/// resolved within the crate, as far as the syntax and its `use`s show: names a glob brings in,
/// or a macro makes, aren't seen.
pub(crate) struct CrateTypes {
	types: Vec<TypeInfo>,
	by_key: BTreeMap<(usize, String), usize>,
}

/// One of a crate's types. A name declared more than once in a module (`cfg` alternatives) is one
/// type.
pub(crate) struct TypeInfo {
	/// The index of the module declaring it.
	pub(crate) module: usize,
	/// The index of that module's file in the source tree.
	pub(crate) file: usize,
	pub(crate) name: String,
	pub(crate) is_trait: bool,
	/// Where its name is written, at each of its declarations.
	pub(crate) names: Vec<TextRange>,
	/// Its `impl` blocks, anywhere in the crate: each one's file, and its header's range there.
	pub(crate) impls: Vec<(usize, TextRange)>,
	/// The types using it, in their definitions or in their impls' signatures, each with the files
	/// those are in.
	pub(crate) users: BTreeMap<usize, BTreeSet<usize>>,
	/// The files naming it, in a path or a `use`, bodies included; re-exports (a `use` with a
	/// visibility) aren't counted, since `parent-reexports` asks for them.
	pub(crate) named_in: BTreeSet<usize>,
}

/// Where a type belongs.
pub(crate) enum Placement {
	/// In a file of its own, for the reason given.
	Own(Why),
	/// In the file of `user`, the one type using it, or beside an impl of `user` that uses it: it
	/// has no impls of its own.
	Ancillary { user: usize },
	/// Where it is: it has no impls, no type uses it, and only its own file names it, a helper of
	/// that file's functions.
	FileHelper,
}

/// Why a type needs a file of its own.
pub(crate) enum Why {
	Trait,
	/// It has impls of its own; the first is in file `file`, its header at `range`.
	Impl {
		file: usize,
		range: TextRange,
	},
	/// More than one type uses it.
	Users(Vec<usize>),
	/// No type uses it, but file `file`, another than its own, names it.
	NamedIn(usize),
}

impl CrateTypes {
	/// The types of crate `krate`, `scopes` being its modules' scopes.
	pub(crate) fn read(tree: &SourceTree, krate: usize, scopes: &[ModuleScope]) -> Self {
		let source = &tree.crates()[krate];
		let mut this = Self {
			types: Vec::new(),
			by_key: BTreeMap::new(),
		};
		let mut items = Vec::new();
		for (index, module) in source.modules().iter().enumerate() {
			let module_items = module.items(tree.file_of(module));
			for item in &module_items {
				let (name, is_trait) = match item {
					ast::Item::Struct(it) => (it.name(), false),
					ast::Item::Enum(it) => (it.name(), false),
					ast::Item::Union(it) => (it.name(), false),
					ast::Item::Trait(it) => (it.name(), true),
					_ => continue,
				};
				let Some(name) = name else {
					continue;
				};
				let text = name.text().trim_start_matches("r#").to_owned();
				let next = this.types.len();
				let id = *this.by_key.entry((index, text.clone())).or_insert(next);
				if id == next {
					this.types.push(TypeInfo {
						module: index,
						file: module.file(),
						name: text,
						is_trait,
						names: Vec::new(),
						impls: Vec::new(),
						users: BTreeMap::new(),
						named_in: BTreeSet::new(),
					});
				}
				this.types[id].names.push(name.syntax().text_range());
			}
			items.push(module_items);
		}
		// Impls, and the types each type's definition and impls use.
		for (index, module_items) in items.iter().enumerate() {
			let file = source.module(index).file();
			for item in module_items {
				let name = match item {
					ast::Item::Struct(it) => it.name(),
					ast::Item::Enum(it) => it.name(),
					ast::Item::Union(it) => it.name(),
					ast::Item::Trait(it) => it.name(),
					ast::Item::Impl(_) => None,
					_ => continue,
				};
				let (paths, skip) = signature(item.syntax());
				let owner = match item {
					ast::Item::Impl(it) => {
						let Some(owner) = it
							.self_ty()
							.and_then(|ty| type_path(&ty))
							.and_then(|path| this.written(tree, krate, scopes, index, &path, &skip))
						else {
							continue;
						};
						this.types[owner].impls.push((file, header(it)));
						owner
					}
					_ => {
						let Some(owner) = name.and_then(|name| {
							let text = name.text().trim_start_matches("r#").to_owned();
							this.by_key.get(&(index, text)).copied()
						}) else {
							continue;
						};
						owner
					}
				};
				for path in &paths {
					if let Some(used) = this.written(tree, krate, scopes, index, path, &skip)
						&& used != owner
					{
						this.types[used]
							.users
							.entry(owner)
							.or_default()
							.insert(file);
					}
				}
			}
		}
		// The files naming each type: in the modules' own `use`s, then in one walk of their items, the
		// `use`s in blocks and the paths written in types, expressions and patterns.
		for (index, module) in source.modules().iter().enumerate() {
			let file = module.file();
			let mut named = |found: Option<(usize, String)>| {
				if let Some(&id) = found.and_then(|key| this.by_key.get(&key)) {
					this.types[id].named_in.insert(file);
				}
			};
			for entry in scopes[index]
				.uses
				.iter()
				.filter(|scope_use| scope_use.visibility == ItemVisibility::Private)
				.flat_map(|scope_use| &scope_use.entries)
			{
				if !entry.leading_colons {
					named(resolve(tree, krate, scopes, index, &entry.segments));
				}
			}
			for item in &items[index] {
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
						|| ast::Module::can_cast(kind)
					{
						preorder.skip_subtree();
					} else if let Some(block_use) = ast::Use::cast(node.clone()) {
						if block_use.visibility().is_some() {
							preorder.skip_subtree();
							continue;
						}
						for entry in entries(&block_use) {
							if !entry.leading_colons {
								named(resolve(tree, krate, scopes, index, &entry.segments));
							}
						}
						preorder.skip_subtree();
					} else if let Some(path) = ast::Path::cast(node)
						&& path.parent_path().is_none()
						&& !leading_colons(&path)
					{
						named(resolve_written(
							tree,
							krate,
							scopes,
							index,
							&segments(&path),
						));
					}
				}
			}
		}
		this
	}

	pub(crate) fn get(&self, id: usize) -> &TypeInfo {
		&self.types[id]
	}

	/// The types module `module` declares, in the order they're first declared.
	pub(crate) fn declared_in(&self, module: usize) -> Vec<usize> {
		(0..self.types.len())
			.filter(|&id| self.types[id].module == module)
			.collect()
	}

	/// Where type `id` belongs.
	pub(crate) fn placement(&self, id: usize) -> Placement {
		let info = &self.types[id];
		if info.is_trait {
			return Placement::Own(Why::Trait);
		}
		if let Some(&(file, range)) = info.impls.first() {
			return Placement::Own(Why::Impl { file, range });
		}
		match info.users.len() {
			0 => {}
			1 => {
				return Placement::Ancillary {
					user: *info.users.keys().next().expect("one user"),
				};
			}
			_ => return Placement::Own(Why::Users(info.users.keys().copied().collect())),
		}
		match info.named_in.iter().find(|&&file| file != info.file) {
			Some(&file) => Placement::Own(Why::NamedIn(file)),
			None => Placement::FileHelper,
		}
	}

	/// Of `own`, types needing files of their own that share a module, the one that keeps it: the
	/// one named after `stem`, the file's name, when there is one; else one named after it but for
	/// underscores (`WorkTree` in `worktree.rs`); else the first.
	pub(crate) fn staying(&self, own: &[usize], stem: Option<&str>) -> Option<usize> {
		let named = |loose: bool| {
			let stem = stem?;
			own.iter().copied().find(|&id| {
				let name = snake_case(&self.types[id].name);
				name == stem || loose && name.replace('_', "") == stem.replace('_', "")
			})
		};
		named(false)
			.or_else(|| named(true))
			.or_else(|| own.first().copied())
	}

	/// How a message names type `id`: by its name, or by its path when another of `among` has the
	/// same name.
	pub(crate) fn shown(
		&self,
		tree: &SourceTree,
		krate: usize,
		id: usize,
		among: &[usize],
	) -> String {
		let info = &self.types[id];
		if among
			.iter()
			.any(|&other| other != id && self.types[other].name == info.name)
		{
			let module = tree.crates()[krate].module(info.module).display_path();
			format!("{module}::{}", info.name)
		} else {
			info.name.clone()
		}
	}

	/// The type `path`, written in module `module`, names: None for a generic parameter (`skip`),
	/// `Self`, or what isn't one of the crate's types.
	fn written(
		&self,
		tree: &SourceTree,
		krate: usize,
		scopes: &[ModuleScope],
		module: usize,
		path: &ast::Path,
		skip: &BTreeSet<String>,
	) -> Option<usize> {
		let segments = segments(path);
		let first = segments.first()?;
		if first == "Self" || skip.contains(first) {
			return None;
		}
		let key = resolve_written(tree, krate, scopes, module, &segments)?;
		self.by_key.get(&key).copied()
	}
}

/// A type's name as its file's name: `ObjectKind` as `object_kind`, splitting an acronym from the
/// word after it (`HTTPServer` as `http_server`) and a word from the digits before it
/// (`V0Request` as `v0_request`), as heck does.
pub(crate) fn snake_case(name: &str) -> String {
	let chars: Vec<char> = name.trim_start_matches("r#").chars().collect();
	let mut out = String::new();
	for (at, &ch) in chars.iter().enumerate() {
		if ch == '_' {
			if !out.is_empty() && !out.ends_with('_') {
				out.push('_');
			}
			continue;
		}
		if ch.is_uppercase() && at > 0 {
			let before = chars[at - 1];
			let next_lower = chars.get(at + 1).is_some_and(|next| next.is_lowercase());
			if (before.is_lowercase() || before.is_ascii_digit() || before.is_uppercase() && next_lower)
				&& !out.ends_with('_')
			{
				out.push('_');
			}
		}
		out.extend(ch.to_lowercase());
	}
	out
}

/// The path naming the type an impl is for: `T` in `impl T`, `impl Tr for T`, `impl Tr for &T`.
fn type_path(ty: &ast::Type) -> Option<ast::Path> {
	match ty {
		ast::Type::PathType(it) => it.path(),
		ast::Type::RefType(it) => type_path(&it.ty()?),
		ast::Type::PtrType(it) => type_path(&it.ty()?),
		ast::Type::ParenType(it) => type_path(&it.ty()?),
		_ => None,
	}
}

/// Where an impl is reported: from its `impl` keyword to the end of the type it's for.
fn header(item: &ast::Impl) -> TextRange {
	let whole = item.syntax().text_range();
	let start = item
		.impl_token()
		.map_or(whole.start(), |token| token.text_range().start());
	let end = item
		.self_ty()
		.map_or(whole.end(), |ty| ty.syntax().text_range().end());
	TextRange::new(start, end)
}

/// The whole paths in an item's signature, and the names of the generic type and const parameters
/// it declares, which those paths may name: a type's fields, variants, generics and where clauses;
/// a trait's supertraits and its items' signatures; an impl's header and its items' signatures.
/// Bodies and other expressions, attributes, visibilities and macro calls are left out.
fn signature(node: &SyntaxNode) -> (Vec<ast::Path>, BTreeSet<String>) {
	let mut paths = Vec::new();
	let mut generics = BTreeSet::new();
	let mut preorder = node.preorder();
	while let Some(event) = preorder.next() {
		let WalkEvent::Enter(node) = event else {
			continue;
		};
		let kind = node.kind();
		if ast::Expr::can_cast(kind)
			|| ast::Attr::can_cast(kind)
			|| ast::Visibility::can_cast(kind)
			|| ast::MacroCall::can_cast(kind)
		{
			preorder.skip_subtree();
			continue;
		}
		let param = ast::TypeParam::cast(node.clone())
			.and_then(|param| param.name())
			.or_else(|| ast::ConstParam::cast(node.clone()).and_then(|param| param.name()));
		if let Some(name) = param {
			generics.insert(name.text().to_string());
		}
		// A whole path, not the `a::b` inside `a::b::c`; its generic arguments may hold paths of
		// their own, so the walk goes on inside it.
		if let Some(path) = ast::Path::cast(node)
			&& path.parent_path().is_none()
		{
			paths.push(path);
		}
	}
	(paths, generics)
}

#[cfg(test)]
mod tests {
	use super::snake_case;

	#[test]
	fn snake_case_splits_words_as_heck_does() {
		assert_eq!(snake_case("ObjectKind"), "object_kind");
		assert_eq!(snake_case("Error"), "error");
		assert_eq!(snake_case("HTTPServer"), "http_server");
		assert_eq!(snake_case("GraphQLState"), "graph_ql_state");
		assert_eq!(snake_case("IOError"), "io_error");
		assert_eq!(snake_case("V0Request"), "v0_request");
		assert_eq!(snake_case("Sha256Hash"), "sha256_hash");
		assert_eq!(snake_case("ABC"), "abc");
		assert_eq!(snake_case("r#Type"), "type");
		assert_eq!(snake_case("Foo_Bar"), "foo_bar");
	}
}
