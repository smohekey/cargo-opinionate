//! The house ruleset for `cargo-opinionate`: the opinions it ships with.
//!
//! [`ruleset`] bundles them all; each rule is also public, so a binary can bundle a selection
//! alongside its own.

mod dependency_spec;
mod inherit_workspace_package;
mod lint_level;
mod required_clippy_lints;
mod toml_support;
mod versioned_internal_dependencies;
mod workspace_dependencies;
mod workspace_lints;

use opinionate::Ruleset;

pub(crate) use self::{
	dependency_spec::{DependencySpec, workspace_entry},
	lint_level::LintLevel,
	toml_support::{
		dependency_tables, entry_span, inherited, inherits, new_table, normalize, position_after,
		relative, replace, same_item, show, sorted, table_at, table_at_mut,
	},
};
pub use self::{
	inherit_workspace_package::InheritWorkspacePackage, required_clippy_lints::RequiredClippyLints,
	versioned_internal_dependencies::VersionedInternalDependencies,
	workspace_dependencies::WorkspaceDependencies, workspace_lints::WorkspaceLints,
};

/// The `house` ruleset, with every house rule.
pub fn ruleset() -> Ruleset {
	Ruleset::new("house")
		.with(InheritWorkspacePackage)
		.with(WorkspaceLints)
		.with(WorkspaceDependencies)
		.with(VersionedInternalDependencies)
		.with(RequiredClippyLints)
}
