use opinionate::syntax::{
	AstNode,
	ast::{self, HasName},
};

/// One name a `use` brings in, its tree flattened: `use a::{b::C, d as E};` has `a::b::C`, and
/// `a::d` as `E`.
#[derive(Clone, Debug)]
pub(crate) struct UseEntry {
	/// The path's segments as written, `r#` taken off, with `crate`, `self` and `super` among them. A
	/// `self` leaf (`a::{self}`) is dropped, so the path names the module.
	pub(crate) segments: Vec<String>,
	/// Whether it starts with `::`, naming an external crate.
	pub(crate) leading_colons: bool,
	/// Each segment's node, wherever in the tree it's written.
	pub(crate) nodes: Vec<ast::PathSegment>,
	/// The name it's renamed to (`as E`), `_` included.
	pub(crate) alias: Option<String>,
	/// Whether it's a glob (`a::*`), `segments` then being the module.
	pub(crate) glob: bool,
	/// Whether its leaf is `self` (`a::{self}`), `segments` then being the module.
	pub(crate) self_leaf: bool,
	/// The innermost tree, the entry's own.
	pub(crate) tree: ast::UseTree,
}

impl UseEntry {
	/// The name it binds in its module: its alias, else its last segment; None for a glob or
	/// `as _`.
	pub(crate) fn bound(&self) -> Option<&str> {
		if self.glob {
			return None;
		}
		match self.alias.as_deref() {
			Some("_") => None,
			Some(alias) => Some(alias),
			None => self.segments.last().map(String::as_str),
		}
	}

	/// The module path it's grouped under, as rustfmt's `imports_granularity = "Module"` groups:
	/// its segments but the last, or all of them for a glob or a `self` leaf, so
	/// `use a::b::{self, c};` is one group, and `use a::b;` is in `a`'s.
	pub(crate) fn module_path(&self) -> &[String] {
		if self.glob || self.self_leaf {
			&self.segments
		} else {
			&self.segments[..self.segments.len().saturating_sub(1)]
		}
	}
}

/// The entries of `item`'s tree, in the order they're written.
pub(crate) fn entries(item: &ast::Use) -> Vec<UseEntry> {
	let mut entries = Vec::new();
	if let Some(tree) = item.use_tree() {
		// A tree's own `::` is the one before its list (`a::{…}`); it leads only when there's no
		// path before it (`::{…}`). `::a::b` has it on the path's first segment.
		let leading = tree.path().is_none() && tree.coloncolon_token().is_some();
		flatten(&tree, &[], &[], leading, &mut entries);
	}
	entries
}

fn flatten(
	tree: &ast::UseTree,
	prefix: &[String],
	prefix_nodes: &[ast::PathSegment],
	leading: bool,
	entries: &mut Vec<UseEntry>,
) {
	let mut segments = prefix.to_vec();
	let mut nodes = prefix_nodes.to_vec();
	let mut leading = leading;
	if let Some(path) = tree.path() {
		if prefix.is_empty()
			&& path
				.first_segment()
				.and_then(|segment| segment.coloncolon_token())
				.is_some()
		{
			leading = true;
		}
		for segment in path.segments() {
			segments.push(segment_text(&segment));
			nodes.push(segment);
		}
	}
	if let Some(list) = tree.use_tree_list() {
		for child in list.use_trees() {
			flatten(&child, &segments, &nodes, leading, entries);
		}
		return;
	}
	let glob = tree.star_token().is_some();
	let self_leaf = !glob && segments.len() > 1 && segments.last().is_some_and(|last| last == "self");
	if self_leaf {
		segments.pop();
		nodes.pop();
	}
	let alias = tree.rename().map(|rename| {
		rename
			.name()
			.map(|name| name.text().trim_start_matches("r#").to_owned())
			.unwrap_or_else(|| "_".to_owned())
	});
	entries.push(UseEntry {
		segments,
		leading_colons: leading,
		nodes,
		alias,
		glob,
		self_leaf,
		tree: tree.clone(),
	});
}

/// A segment as code names it: its name with `r#` taken off, or `crate`, `self`, `super`, `Self`.
pub(crate) fn segment_text(segment: &ast::PathSegment) -> String {
	match segment.kind() {
		Some(ast::PathSegmentKind::Name(name)) => name.text().trim_start_matches("r#").to_owned(),
		Some(ast::PathSegmentKind::SelfKw) => "self".to_owned(),
		Some(ast::PathSegmentKind::SuperKw) => "super".to_owned(),
		Some(ast::PathSegmentKind::CrateKw) => "crate".to_owned(),
		Some(ast::PathSegmentKind::SelfTypeKw) => "Self".to_owned(),
		_ => segment.syntax().text().to_string(),
	}
}

#[cfg(test)]
mod tests {
	use opinionate::syntax::{
		Edition, SourceFile,
		ast::{self, HasModuleItem},
	};

	use super::entries;

	fn flattened(text: &str) -> Vec<(String, Option<String>, bool, bool)> {
		let item = SourceFile::parse(text, Edition::Edition2024)
			.tree()
			.items()
			.find_map(|item| match item {
				ast::Item::Use(item) => Some(item),
				_ => None,
			})
			.expect("a use in the text");
		entries(&item)
			.into_iter()
			.map(|entry| {
				(
					entry.segments.join("::"),
					entry.alias.clone(),
					entry.glob,
					entry.leading_colons,
				)
			})
			.collect()
	}

	#[test]
	fn flattens_a_tree_into_its_entries() {
		assert_eq!(
			flattened("use crate::a::{self, b::C as D, e::*, r#f};"),
			[
				("crate::a".to_owned(), None, false, false),
				(
					"crate::a::b::C".to_owned(),
					Some("D".to_owned()),
					false,
					false
				),
				("crate::a::e".to_owned(), None, true, false),
				("crate::a::f".to_owned(), None, false, false),
			]
		);
		assert_eq!(
			flattened("use ::std::io;"),
			[("std::io".to_owned(), None, false, true)]
		);
		assert_eq!(
			flattened("use {a::B, c as _};"),
			[
				("a::B".to_owned(), None, false, false),
				("c".to_owned(), Some("_".to_owned()), false, false),
			]
		);
	}
}
