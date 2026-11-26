use opinionate::syntax::TextRange;

use crate::ItemVisibility;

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
