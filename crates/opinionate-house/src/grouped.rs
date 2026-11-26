use opinionate::syntax::{
	AstNode,
	ast::{self, HasAttrs, HasVisibility},
};

use crate::UseEntry;

/// A `use`, with what it's grouped by.
pub(crate) struct Grouped {
	pub(crate) item: ast::Use,
	pub(crate) entries: Vec<UseEntry>,
	pub(crate) visibility: String,
	pub(crate) attrs: Vec<String>,
}

impl Grouped {
	pub(crate) fn new(item: &ast::Use, entries: Vec<UseEntry>) -> Self {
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
