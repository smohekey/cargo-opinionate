use std::collections::BTreeMap;

use opinionate::{
	Edit, Fix, Report, Rule, RustFile, Safety, SourceCrate, Workspace,
	syntax::{
		AstNode,
		ast::{self, HasAttrs, HasVisibility},
	},
};

use crate::{
	UseEntry, block_uses, byte_range, entries, has_comment, leaf_text, line_range, prefix_text,
	scopes, source_diagnostic, trailing_comment, use_range,
};

/// The imports from one module are one `use`: `use std::io::{Read, Write};`, not a `use` for
/// each. Modules are told apart as rustfmt's `imports_granularity = "Module"` tells them: a
/// path's module is all but its last segment, or all of it for `a::{self}` and `a::*`. `use`s
/// only group when they're in the same scope, with the same visibility and the same attributes
/// and doc comments, so a `pub use` and a `pub(crate) use` from one module, or a
/// `#[cfg(unix)]` and a `#[cfg(windows)]` one, stay apart. Merging them into the first changes
/// nothing a module can name, so the fix is safe; it's offered only when each is a single
/// module's `use` and no comment would be lost.
pub struct GroupedImports;

impl Rule for GroupedImports {
	fn id(&self) -> &'static str {
		"grouped-imports"
	}

	fn summary(&self) -> &'static str {
		"The imports from one module are one `use`, not a `use` for each."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let Ok(tree) = workspace.sources() else {
			return;
		};
		for (krate, source) in tree.crates().iter().enumerate() {
			let scopes = scopes(tree, krate);
			for (index, module) in source.modules().iter().enumerate() {
				let file = tree.file_of(module);
				let uses: Vec<Grouped> = scopes[index]
					.uses
					.iter()
					.map(|scope_use| Grouped::new(&scope_use.item, scope_use.entries.clone()))
					.collect();
				check_scope(workspace, source, file, &uses, report);
				// Each block's own `use`s, apart from the module's and each other's.
				let mut blocks: BTreeMap<usize, Vec<Grouped>> = BTreeMap::new();
				for item in block_uses(module, file) {
					let Some(list) = item.syntax().ancestors().find_map(ast::StmtList::cast) else {
						continue;
					};
					let entries = entries(&item);
					blocks
						.entry(usize::from(list.syntax().text_range().start()))
						.or_default()
						.push(Grouped::new(&item, entries));
				}
				for uses in blocks.values() {
					check_scope(workspace, source, file, uses, report);
				}
			}
		}
	}
}

/// A `use`, with what it's grouped by.
struct Grouped {
	item: ast::Use,
	entries: Vec<UseEntry>,
	visibility: String,
	attrs: Vec<String>,
}

impl Grouped {
	fn new(item: &ast::Use, entries: Vec<UseEntry>) -> Self {
		let squeeze = |text: String| -> String { text.split_whitespace().collect() };
		Self {
			item: item.clone(),
			entries,
			visibility: item
				.visibility()
				.map(|visibility| squeeze(visibility.syntax().to_string()))
				.unwrap_or_default(),
			attrs: item
				.attrs_with_doc()
				.map(|attr| squeeze(attr.syntax().to_string()))
				.collect(),
		}
	}
}

/// What `use`s group by: visibility, attributes, a leading `::`, and the module path.
type Key = (String, Vec<String>, bool, Vec<String>);

/// Report the `use`s among `uses`, all in one scope of `file`, that import from the same module.
fn check_scope(
	workspace: &Workspace,
	source: &SourceCrate,
	file: &RustFile,
	uses: &[Grouped],
	report: &mut Report,
) {
	let mut groups: Vec<(Key, Vec<usize>)> = Vec::new();
	for (index, grouped) in uses.iter().enumerate() {
		for entry in &grouped.entries {
			let path = entry.module_path();
			// `use a; use b;` aren't merged into `use {a, b};`.
			if path.is_empty() {
				continue;
			}
			let key = (
				grouped.visibility.clone(),
				grouped.attrs.clone(),
				entry.leading_colons,
				path.to_vec(),
			);
			match groups.iter_mut().find(|(other, _)| *other == key) {
				Some((_, members)) => {
					if members.last() != Some(&index) {
						members.push(index);
					}
				}
				None => groups.push((key, vec![index])),
			}
		}
	}
	for ((_, _, leading, path), members) in groups {
		if members.len() < 2 {
			continue;
		}
		let shown = format!("{}{}", if leading { "::" } else { "" }, path.join("::"));
		let first = &uses[members[0]];
		let mut diagnostic = source_diagnostic(
			workspace,
			source,
			file,
			use_range(&uses[members[1]].item),
			format!(
				"the imports from `{shown}` are split across {} `use`s",
				members.len()
			),
		)
		.label(file.span(use_range(&first.item)), "the first");
		for &other in &members[2..] {
			diagnostic = diagnostic.label(file.span(use_range(&uses[other].item)), "and another");
		}
		diagnostic = diagnostic.help(format!("merge them into one `use {shown}::{{…}};`"));
		match merge(file, uses, &members, &path) {
			Ok(fix) => diagnostic = diagnostic.fix(Some(fix)),
			Err(why) => diagnostic = diagnostic.note(format!("no fix is offered, as {why}")),
		}
		report.emit(diagnostic);
	}
}

/// The fix merging the `use`s at `members` into the first, when each imports only from `path` and
/// no comment would be lost; else why not.
fn merge(
	file: &RustFile,
	uses: &[Grouped],
	members: &[usize],
	path: &[String],
) -> Result<Fix, &'static str> {
	let single = |grouped: &Grouped| {
		grouped
			.entries
			.iter()
			.all(|entry| entry.module_path() == path)
	};
	if !members.iter().all(|&index| single(&uses[index])) {
		return Err("one of them imports from other modules too");
	}
	let lost = "a comment in or beside one of them would be lost";
	let first = &uses[members[0]];
	let first_tree = first.item.use_tree().ok_or(lost)?;
	if has_comment(first_tree.syntax()) {
		return Err(lost);
	}
	for &other in &members[1..] {
		let node = uses[other].item.syntax();
		if has_comment(node) || trailing_comment(node) {
			return Err(lost);
		}
	}
	let mut leaves: Vec<String> = Vec::new();
	for &index in members {
		for entry in &uses[index].entries {
			let leaf = leaf_text(entry);
			if !leaves.contains(&leaf) {
				leaves.push(leaf);
			}
		}
	}
	let prefix = prefix_text(first.entries.first().ok_or(lost)?, path.len());
	let merged = match leaves.as_slice() {
		[leaf] if leaf != "self" => format!("{prefix}::{leaf}"),
		_ => format!("{prefix}::{{{}}}", leaves.join(", ")),
	};
	let mut edits = vec![Edit::new(
		file.path(),
		byte_range(first_tree.syntax().text_range()),
		merged,
	)];
	for &other in &members[1..] {
		let range = byte_range(uses[other].item.syntax().text_range());
		edits.push(Edit::new(file.path(), line_range(file.text(), range), ""));
	}
	Ok(Fix::new(
		Safety::Safe,
		"merge the `use`s into the first",
		edits,
	))
}
