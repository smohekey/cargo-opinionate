use crate::ItemVisibility;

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
