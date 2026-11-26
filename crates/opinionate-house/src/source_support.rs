//! What the source rules share: each module's scope, every path a crate writes, and where in the
//! text a diagnostic or an edit goes.

use std::ops::Range;

use opinionate::{
	Diagnostic, RustFile, SourceCrate, SourceTree, Target, Workspace,
	syntax::{
		AstNode, SyntaxKind, SyntaxNode, TextRange,
		ast::{self, HasVisibility},
	},
};

use crate::{ModuleScope, UseEntry, block_uses, entries, leading_colons, segments, written_paths};

/// A path a crate writes, and where: an entry of a `use`, or a path in a type, an expression or a
/// pattern.
#[derive(Clone, Debug)]
pub(crate) struct Site {
	/// The index of the module it's written in.
	pub(crate) module: usize,
	pub(crate) segments: Vec<String>,
	/// Each segment's node.
	pub(crate) nodes: Vec<ast::PathSegment>,
	pub(crate) leading_colons: bool,
	pub(crate) kind: SiteKind,
}

#[derive(Clone, Debug)]
pub(crate) enum SiteKind {
	/// An entry of a `use`: one of the module's own, at its `use` and entry index in the module's
	/// scope, or one in a block (`at` None).
	Use {
		entry: UseEntry,
		at: Option<(usize, usize)>,
	},
	/// A path in a type, an expression or a pattern.
	Written,
}

/// Each module's scope in crate `krate`, in module order.
pub(crate) fn scopes(tree: &SourceTree, krate: usize) -> Vec<ModuleScope> {
	tree.crates()[krate]
		.modules()
		.iter()
		.map(|module| ModuleScope::read(module, tree.file_of(module)))
		.collect()
}

/// Every path crate `krate` writes that the syntax shows, `scopes` being its modules' scopes.
pub(crate) fn sites(tree: &SourceTree, krate: usize, scopes: &[ModuleScope]) -> Vec<Site> {
	let source = &tree.crates()[krate];
	let mut sites = Vec::new();
	for (index, module) in source.modules().iter().enumerate() {
		let file = tree.file_of(module);
		for (use_index, scope_use) in scopes[index].uses.iter().enumerate() {
			for (entry_index, entry) in scope_use.entries.iter().enumerate() {
				sites.push(entry_site(
					index,
					entry.clone(),
					Some((use_index, entry_index)),
				));
			}
		}
		for item in block_uses(module, file) {
			for entry in entries(&item) {
				sites.push(entry_site(index, entry, None));
			}
		}
		for path in written_paths(module, file) {
			sites.push(Site {
				module: index,
				segments: segments(&path),
				nodes: path.segments().collect(),
				leading_colons: leading_colons(&path),
				kind: SiteKind::Written,
			});
		}
	}
	sites
}

fn entry_site(module: usize, entry: UseEntry, at: Option<(usize, usize)>) -> Site {
	Site {
		module,
		segments: entry.segments.clone(),
		nodes: entry.nodes.clone(),
		leading_colons: entry.leading_colons,
		kind: SiteKind::Use { entry, at },
	}
}

/// Whether `name`, as a path's first segment in a module with scope `scope`, may be an external
/// crate: one the target depends on, its package's library, one an `extern crate` declares there
/// or at the crate root, or one of the crates rustc provides.
pub(crate) fn is_external(
	name: &str,
	target: &Target,
	root: &ModuleScope,
	scope: &ModuleScope,
) -> bool {
	matches!(name, "std" | "core" | "alloc" | "proc_macro" | "test")
		|| target.externs().contains(name)
		|| root.externs.contains(name)
		|| scope.externs.contains(name)
}

/// A diagnostic at `range` in `file`, for `source`'s package.
pub(crate) fn source_diagnostic(
	workspace: &Workspace,
	source: &SourceCrate,
	file: &RustFile,
	range: TextRange,
	message: impl Into<String>,
) -> Diagnostic {
	Diagnostic::new(message)
		.at(Some(file.span(range)))
		.package(workspace.members()[source.member()].name())
}

/// Where a `use` is reported: from its visibility, or its `use` keyword, to its end. Its attributes
/// and the comments above it aren't part.
pub(crate) fn use_range(item: &ast::Use) -> TextRange {
	let whole = item.syntax().text_range();
	let start = item
		.visibility()
		.map(|visibility| visibility.syntax().text_range().start())
		.or_else(|| item.use_token().map(|token| token.text_range().start()))
		.unwrap_or(whole.start());
	TextRange::new(start, whole.end())
}

pub(crate) fn byte_range(range: TextRange) -> Range<usize> {
	usize::from(range.start())..usize::from(range.end())
}

/// What removing `range` from `text` takes: its whole lines, newline included, when nothing else
/// is on them; else just `range`.
pub(crate) fn line_range(text: &str, range: Range<usize>) -> Range<usize> {
	let line_start = text[..range.start].rfind('\n').map_or(0, |at| at + 1);
	let rest = &text[range.end..];
	let line_end = rest.find('\n').map(|at| range.end + at + 1);
	match line_end {
		Some(end)
			if text[line_start..range.start].trim().is_empty()
				&& text[range.end..end].trim().is_empty() =>
		{
			line_start..end
		}
		None if text[line_start..range.start].trim().is_empty() && rest.trim().is_empty() => {
			line_start..text.len()
		}
		_ => range,
	}
}

/// The whitespace starting the line `offset` is on.
pub(crate) fn indent_at(text: &str, offset: usize) -> &str {
	let line_start = text[..offset].rfind('\n').map_or(0, |at| at + 1);
	let line = &text[line_start..];
	&line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// Where to add a line after `end`: at the end of its line when only whitespace or a comment
/// follows there, else at `end`.
pub(crate) fn after_line(text: &str, end: usize) -> usize {
	let rest = &text[end..];
	let line = rest.find('\n').map_or(rest, |at| &rest[..at]);
	let trimmed = line.trim();
	if trimmed.is_empty() || trimmed.starts_with("//") {
		end + line.len()
	} else {
		end
	}
}

/// Whether a comment other than a doc comment is inside `node`. Doc comments are tokens of their
/// own kinds.
pub(crate) fn has_comment(node: &SyntaxNode) -> bool {
	node
		.descendants_with_tokens()
		.filter_map(|element| element.into_token())
		.any(|token| token.kind() == SyntaxKind::COMMENT)
}

/// Whether a comment follows `node` on the line it ends on.
pub(crate) fn trailing_comment(node: &SyntaxNode) -> bool {
	let mut token = node.last_token().and_then(|token| token.next_token());
	while let Some(next) = token {
		match next.kind() {
			SyntaxKind::WHITESPACE if !next.text().contains('\n') => token = next.next_token(),
			SyntaxKind::COMMENT => return true,
			_ => return false,
		}
	}
	false
}

/// Whether module `module` is `ancestor` or inside it.
pub(crate) fn is_within(source: &SourceCrate, module: usize, ancestor: usize) -> bool {
	std::iter::successors(Some(module), |&at| source.module(at).parent()).any(|at| at == ancestor)
}

/// Whether module `module` and every module above it are `pub`, so what it re-exports with `pub`
/// is the crate's public API.
pub(crate) fn publicly_reachable(source: &SourceCrate, module: usize) -> bool {
	std::iter::successors(Some(module), |&at| source.module(at).parent())
		.all(|at| source.module(at).is_public())
}

/// The text of a `use` entry's leaf as written, its rename included: `X as Y`, `self`, `*`.
pub(crate) fn leaf_text(entry: &UseEntry) -> String {
	let leaf = if entry.glob {
		"*".to_owned()
	} else if entry.self_leaf {
		"self".to_owned()
	} else {
		entry
			.nodes
			.last()
			.map(|node| node.syntax().to_string())
			.unwrap_or_default()
	};
	match entry.tree.rename() {
		Some(rename) => format!("{leaf} {}", rename.syntax()),
		None => leaf,
	}
}

/// The text of the first `count` segments of a `use` entry's path, as written, a leading `::`
/// kept.
pub(crate) fn prefix_text(entry: &UseEntry, count: usize) -> String {
	let joined = entry.nodes[..count]
		.iter()
		.map(|node| node.syntax().to_string())
		.collect::<Vec<_>>()
		.join("::");
	if entry.leading_colons {
		format!("::{joined}")
	} else {
		joined
	}
}
