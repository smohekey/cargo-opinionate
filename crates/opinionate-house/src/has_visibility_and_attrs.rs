use opinionate::syntax::ast::{self, HasAttrs, HasVisibility};

/// An item's visibility and attributes, whatever kind of item it is.
pub(crate) trait HasVisibilityAndAttrs {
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
