use std::collections::BTreeSet;

use opinionate::{
	Module, RustFile, SourceTree,
	syntax::{
		AstNode, TextRange,
		ast::{self, HasAttrs, HasName, HasVisibility},
	},
};

use crate::{ItemVisibility, UseEntry, entries, walk};

/// An item a module declares: a struct, enum, union, trait, function, type alias, const, static or
/// macro.
#[derive(Clone, Debug)]
pub(crate) struct DeclaredItem {
	pub(crate) name: String,
	pub(crate) visibility: ItemVisibility,
	/// Its `cfg` predicates, as written.
	pub(crate) cfg: Vec<String>,
	/// Whether it's a macro, which isn't in the module's namespace for `self::` to name.
	pub(crate) macro_def: bool,
	/// Where its name is written.
	pub(crate) range: TextRange,
}

/// One of a module's `use`s, flattened.
#[derive(Clone, Debug)]
pub(crate) struct ScopeUse {
	pub(crate) item: ast::Use,
	pub(crate) entries: Vec<UseEntry>,
	pub(crate) visibility: ItemVisibility,
	/// Its attributes and doc comments as written, spaces taken out: two `use`s merge only when these
	/// are the same.
	pub(crate) attrs: Vec<String>,
	/// Its `cfg` predicates, as written.
	pub(crate) cfg: Vec<String>,
}

/// A re-export of one of a module's children's items, `pub use self::child::Item;`, or of all of
/// them, `pub use self::child::*;`.
#[derive(Clone, Debug)]
pub(crate) struct Reexport {
	/// The child module's index.
	pub(crate) child: usize,
	/// The item's name in the child; None for a glob.
	pub(crate) item: Option<String>,
	/// The name it's re-exported as; None for a glob.
	pub(crate) name: Option<String>,
	pub(crate) visibility: ItemVisibility,
	/// The `cfg`s the `use` is under, as written.
	pub(crate) cfg: Vec<String>,
	/// Which of the module's `use`s it is, and which of that `use`'s entries.
	pub(crate) at: (usize, usize),
}

/// What a module declares and brings in, read from its own items (not those of its functions'
/// bodies).
#[derive(Clone, Debug, Default)]
pub(crate) struct ModuleScope {
	pub(crate) items: Vec<DeclaredItem>,
	pub(crate) uses: Vec<ScopeUse>,
	/// The names its `extern crate` items declare, renames included.
	pub(crate) externs: BTreeSet<String>,
}

impl ModuleScope {
	/// The scope of `module`, whose file is `file`.
	pub(crate) fn read(module: &Module, file: &RustFile) -> Self {
		let mut scope = Self::default();
		for item in module.items(file) {
			let declared =
				|name: Option<ast::Name>, macro_def: bool, item: &dyn HasVisibilityAndAttrs| {
					name.map(|name| DeclaredItem {
						name: name.text().trim_start_matches("r#").to_owned(),
						visibility: ItemVisibility::of(item.visibility_node()),
						cfg: cfg_of(item.attr_nodes()),
						macro_def,
						range: name.syntax().text_range(),
					})
				};
			let found = match &item {
				ast::Item::Struct(it) => declared(it.name(), false, it),
				ast::Item::Enum(it) => declared(it.name(), false, it),
				ast::Item::Union(it) => declared(it.name(), false, it),
				ast::Item::Trait(it) => declared(it.name(), false, it),
				ast::Item::Fn(it) => declared(it.name(), false, it),
				ast::Item::TypeAlias(it) => declared(it.name(), false, it),
				ast::Item::Const(it) => declared(it.name(), false, it),
				ast::Item::Static(it) => declared(it.name(), false, it),
				ast::Item::MacroRules(it) => declared(it.name(), true, it),
				ast::Item::MacroDef(it) => declared(it.name(), true, it),
				ast::Item::ExternCrate(it) => {
					let name = it
						.rename()
						.and_then(|rename| rename.name())
						.map(|name| name.text().to_string())
						.or_else(|| it.name_ref().map(|name| name.text().to_string()));
					scope.externs.extend(name);
					None
				}
				ast::Item::Use(it) => {
					scope.uses.push(ScopeUse {
						item: it.clone(),
						entries: entries(it),
						visibility: ItemVisibility::of(it.visibility()),
						attrs: it
							.attrs_with_doc()
							.map(|attr| attr.syntax().to_string().split_whitespace().collect())
							.collect(),
						cfg: cfg_of(it.attrs().collect()),
					});
					None
				}
				_ => None,
			};
			scope.items.extend(found);
		}
		scope
	}

	/// Whether it declares an item named `name` that `self::` can name (not a macro).
	pub(crate) fn declares(&self, name: &str) -> bool {
		self
			.items
			.iter()
			.any(|item| !item.macro_def && item.name == name)
	}

	/// Whether it declares a macro named `name`.
	pub(crate) fn declares_macro(&self, name: &str) -> bool {
		self
			.items
			.iter()
			.any(|item| item.macro_def && item.name == name)
	}

	/// Its `pub` and `pub(crate)` re-exports of its children's items, `module` being its index in
	/// crate `krate`.
	pub(crate) fn reexports(&self, tree: &SourceTree, krate: usize, module: usize) -> Vec<Reexport> {
		let source = &tree.crates()[krate];
		let mut reexports = Vec::new();
		for (use_index, scope_use) in self.uses.iter().enumerate() {
			if !matches!(
				scope_use.visibility,
				ItemVisibility::Public | ItemVisibility::Crate
			) {
				continue;
			}
			for (entry_index, entry) in scope_use.entries.iter().enumerate() {
				if entry.leading_colons {
					continue;
				}
				let Some(walked) = walk(tree, krate, module, &entry.segments) else {
					continue;
				};
				if walked.krate != krate || source.module(walked.last()).parent() != Some(module) {
					continue;
				}
				let child = walked.last();
				let (item, name) = if entry.glob {
					if walked.consumed != entry.segments.len() {
						continue;
					}
					(None, None)
				} else {
					if walked.consumed + 1 != entry.segments.len() {
						continue;
					}
					(
						entry.segments.last().cloned(),
						entry.bound().map(str::to_owned),
					)
				};
				reexports.push(Reexport {
					child,
					item,
					name,
					visibility: scope_use.visibility,
					cfg: scope_use.cfg.clone(),
					at: (use_index, entry_index),
				});
			}
		}
		reexports
	}
}

/// An item's visibility and attributes, whatever kind of item it is.
trait HasVisibilityAndAttrs {
	fn visibility_node(&self) -> Option<ast::Visibility>;
	fn attr_nodes(&self) -> Vec<ast::Attr>;
}

impl<T: HasVisibility + HasAttrs> HasVisibilityAndAttrs for T {
	fn visibility_node(&self) -> Option<ast::Visibility> {
		self.visibility()
	}

	fn attr_nodes(&self) -> Vec<ast::Attr> {
		self.attrs().collect()
	}
}

/// The `cfg` predicates among `attrs`, as written.
fn cfg_of(attrs: Vec<ast::Attr>) -> Vec<String> {
	attrs
		.into_iter()
		.filter_map(|attr| match attr.meta()? {
			ast::Meta::CfgMeta(meta) => Some(meta.syntax().to_string()),
			_ => None,
		})
		.collect()
}

/// `cfg` predicates compared as sets, spaces taken out.
pub(crate) fn same_cfg(a: &[String], b: &[String]) -> bool {
	let normal = |cfg: &[String]| -> BTreeSet<String> {
		cfg
			.iter()
			.map(|cfg| cfg.split_whitespace().collect())
			.collect()
	};
	normal(a) == normal(b)
}
