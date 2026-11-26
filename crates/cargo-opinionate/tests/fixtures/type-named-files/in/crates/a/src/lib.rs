mod graphql;
mod helpers;
mod http_server;
mod kind;
mod object_kind;
mod vcs;
mod wired;
mod worktree;

/// A crate root isn't named after a type.
pub struct RootType;

impl RootType {}

/// Nor is an inline module.
mod inline {
	pub struct Whatever;

	impl Whatever {}
}
