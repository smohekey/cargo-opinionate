//! The house ruleset for `cargo-opinionate`: the opinions it ships with.
//!
//! [`ruleset`] bundles them all; each rule is also public, so a binary can bundle a selection
//! alongside its own.

mod dependency_spec;
mod foreign_reexports;
mod grouped_imports;
mod inherit_workspace_package;
mod item_visibility;
mod lint_level;
mod module_scope;
mod parent_reexports;
mod prefixed_imports;
mod reexported_paths;
mod required_clippy_lints;
mod source_paths;
mod source_support;
mod toml_support;
mod use_entry;
mod versioned_internal_dependencies;
mod workspace_dependencies;
mod workspace_lints;

use opinionate::Ruleset;

pub(crate) use self::{
	dependency_spec::{DependencySpec, workspace_entry},
	item_visibility::ItemVisibility,
	lint_level::LintLevel,
	module_scope::{DeclaredItem, ModuleScope, Reexport, same_cfg},
	source_paths::{
		block_scope, block_uses, child_named, declaring, leading_colons, segments, walk, written_paths,
	},
	source_support::{
		Site, SiteKind, after_line, byte_range, has_comment, indent_at, is_external, is_within,
		leaf_text, line_range, prefix_text, publicly_reachable, scopes, sites, source_diagnostic,
		trailing_comment, use_range,
	},
	toml_support::{
		dependency_tables, entry_span, inherited, inherits, new_table, normalize, position_after,
		relative, replace, same_item, show, sorted, table_at, table_at_mut,
	},
	use_entry::{UseEntry, entries, segment_text},
};
pub use self::{
	foreign_reexports::ForeignReexports, grouped_imports::GroupedImports,
	inherit_workspace_package::InheritWorkspacePackage, parent_reexports::ParentReexports,
	prefixed_imports::PrefixedImports, reexported_paths::ReexportedPaths,
	required_clippy_lints::RequiredClippyLints,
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
		.with(PrefixedImports)
		.with(GroupedImports)
		.with(ParentReexports)
		.with(ReexportedPaths)
		.with(ForeignReexports)
}
