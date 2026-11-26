use opinionate::syntax::ast;

/// How far an item or a `use` is visible, as the import rules tell them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ItemVisibility {
	/// No `pub`: its own module, and the modules inside it.
	Private,
	/// `pub(crate)`, or `pub(in crate)`.
	Crate,
	/// `pub`.
	Public,
	/// `pub(super)`, `pub(self)` or `pub(in …)` elsewhere.
	Restricted,
}

impl ItemVisibility {
	pub(crate) fn of(visibility: Option<ast::Visibility>) -> Self {
		match visibility.map(|visibility| visibility.kind()) {
			None => Self::Private,
			Some(ast::VisibilityKind::Pub) => Self::Public,
			Some(ast::VisibilityKind::PubCrate) => Self::Crate,
			Some(_) => Self::Restricted,
		}
	}

	/// The visibility as written before `use`: `pub `, `pub(crate) `, or nothing.
	pub(crate) fn prefix(self) -> &'static str {
		match self {
			Self::Public => "pub ",
			Self::Crate => "pub(crate) ",
			Self::Private | Self::Restricted => "",
		}
	}
}
