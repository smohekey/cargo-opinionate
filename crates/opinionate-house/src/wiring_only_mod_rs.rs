use opinionate::{
	Report, Rule, Workspace,
	syntax::{
		AstNode, SyntaxKind, TextRange,
		ast::{self, HasName},
	},
};

use crate::{UnitKind, relative, source_diagnostic};

/// A `mod.rs` holds only its module's wiring: `mod x;` declarations, `use`s (its re-exports among
/// them) and `extern crate`s, with their attributes, doc comments and comments. Anything else, an
/// inline module with a body included, belongs in a module of its own that the mod.rs declares.
/// Each such item is reported. A crate root named mod.rs isn't checked. There's no fix: moving code
/// is a refactor of its own.
pub struct WiringOnlyModRs;

impl Rule for WiringOnlyModRs {
	fn id(&self) -> &'static str {
		"wiring-only-mod-rs"
	}

	fn summary(&self) -> &'static str {
		"A mod.rs holds only `mod` and `use` wiring."
	}

	fn check(&self, workspace: &Workspace, report: &mut Report) {
		let Ok(tree) = workspace.sources() else {
			return;
		};
		for source in tree.crates() {
			for (index, module) in source.modules().iter().enumerate() {
				if UnitKind::of(tree, source, index) != UnitKind::ModRs {
					continue;
				}
				let file = tree.file_of(module);
				let shown = relative(file.path(), workspace.root());
				for item in module.items(file) {
					let Some((what, range)) = described(&item) else {
						continue;
					};
					let help = match &item {
						ast::Item::Module(it) => format!(
							"move its body into a file of its own, and declare it here with `mod {};`",
							it.name()
								.map(|name| name.text().to_string())
								.unwrap_or_default()
						),
						_ => "move it into a module of its own, and declare that here with `mod`".to_owned(),
					};
					report.emit(
						source_diagnostic(
							workspace,
							source,
							file,
							range,
							format!("`{shown}` holds {what}, but a mod.rs holds only `mod` and `use` wiring"),
						)
						.help(help),
					);
				}
			}
		}
	}
}

/// What `item` is, as a message says it, and where it's reported; None for wiring.
fn described(item: &ast::Item) -> Option<(String, TextRange)> {
	let named = |kind: &str, name: Option<ast::Name>| -> (String, TextRange) {
		match name {
			Some(name) => (
				format!("{kind} `{}`", name.text()),
				name.syntax().text_range(),
			),
			None => (format!("a {kind}"), first_line(item)),
		}
	};
	Some(match item {
		ast::Item::Module(it) if it.item_list().is_none() => return None,
		ast::Item::Use(_) | ast::Item::ExternCrate(_) => return None,
		ast::Item::Module(it) => named("the inline module", it.name()),
		ast::Item::Struct(it) => named("the struct", it.name()),
		ast::Item::Enum(it) => named("the enum", it.name()),
		ast::Item::Union(it) => named("the union", it.name()),
		ast::Item::Trait(it) => named("the trait", it.name()),
		ast::Item::Fn(it) => named("the function", it.name()),
		ast::Item::Const(it) => named("the const", it.name()),
		ast::Item::Static(it) => named("the static", it.name()),
		ast::Item::TypeAlias(it) => named("the type alias", it.name()),
		ast::Item::MacroRules(it) => named("the macro", it.name()),
		ast::Item::MacroDef(it) => named("the macro", it.name()),
		ast::Item::Impl(it) => {
			let start = it
				.impl_token()
				.map_or(first_line(item).start(), |token| token.text_range().start());
			let end = it
				.self_ty()
				.map_or(first_line(item).end(), |ty| ty.syntax().text_range().end());
			let shown = it
				.self_ty()
				.map(|ty| format!("an impl of `{}`", ty.syntax()))
				.unwrap_or_else(|| "an impl".to_owned());
			(shown, TextRange::new(start, end))
		}
		ast::Item::MacroCall(it) => match it.path() {
			Some(path) => (
				format!("a call of `{}!`", path.syntax()),
				path.syntax().text_range(),
			),
			None => ("a macro call".to_owned(), first_line(item)),
		},
		ast::Item::ExternBlock(_) => ("an `extern` block".to_owned(), first_line(item)),
		_ => ("an item".to_owned(), first_line(item)),
	})
}

/// The first line of `item`, from its first token after its attributes and doc comments.
fn first_line(item: &ast::Item) -> TextRange {
	let mut tokens = item
		.syntax()
		.descendants_with_tokens()
		.filter_map(|element| element.into_token())
		.skip_while(|token| {
			matches!(token.kind(), SyntaxKind::COMMENT | SyntaxKind::WHITESPACE)
				|| token
					.parent_ancestors()
					.any(|node| node.kind() == SyntaxKind::ATTR)
		});
	let Some(first) = tokens.next() else {
		return item.syntax().text_range();
	};
	let mut end = first.text_range().end();
	for token in tokens {
		if token.text().contains('\n') {
			break;
		}
		end = token.text_range().end();
	}
	TextRange::new(first.text_range().start(), end)
}
