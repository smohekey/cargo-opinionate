//! The house ruleset for `cargo-opinionate`: the opinions it ships with.
//!
//! [`ruleset`] bundles them all; each rule is also public, so a binary can bundle a selection
//! alongside its own.

mod ancillary_types;
mod context;
mod crate_types;
mod declared_item;
mod dependency_spec;
mod foreign_reexports;
mod grouped;
mod grouped_imports;
mod has_visibility_and_attrs;
mod inherit_workspace_package;
mod item_visibility;
mod lint_level;
mod module_scope;
mod one_type_per_file;
mod parent_reexports;
mod prefixed_imports;
mod reexport;
mod reexported_paths;
mod required_clippy_lints;
mod source_paths;
mod source_support;
mod toml_support;
mod type_named_files;
mod unit_kind;
mod use_entry;
mod versioned_internal_dependencies;
mod walk;
mod wiring_only_mod_rs;
mod workspace_dependencies;
mod workspace_lints;

use opinionate::Ruleset;

pub use self::{
	ancillary_types::AncillaryTypes, foreign_reexports::ForeignReexports,
	grouped_imports::GroupedImports, inherit_workspace_package::InheritWorkspacePackage,
	one_type_per_file::OneTypePerFile, parent_reexports::ParentReexports,
	prefixed_imports::PrefixedImports, reexported_paths::ReexportedPaths,
	required_clippy_lints::RequiredClippyLints, type_named_files::TypeNamedFiles,
	versioned_internal_dependencies::VersionedInternalDependencies,
	wiring_only_mod_rs::WiringOnlyModRs, workspace_dependencies::WorkspaceDependencies,
	workspace_lints::WorkspaceLints,
};
pub(crate) use self::{
	context::{Context, Site, SiteKind},
	crate_types::{CrateTypes, Placement, Why, snake_case},
	declared_item::DeclaredItem,
	dependency_spec::{DependencySpec, workspace_entry},
	grouped::Grouped,
	has_visibility_and_attrs::HasVisibilityAndAttrs,
	item_visibility::ItemVisibility,
	lint_level::LintLevel,
	module_scope::{ModuleScope, same_cfg},
	reexport::Reexport,
	source_paths::{
		block_scope, block_uses, child_named, declaring, leading_colons, resolve, resolve_written,
		segments, walk, written_paths,
	},
	source_support::{
		after_line, byte_range, has_comment, indent_at, is_external, is_within, leaf_text, line_range,
		prefix_text, publicly_reachable, scopes, sites, source_diagnostic, trailing_comment, use_range,
	},
	toml_support::{
		dependency_tables, entry_span, inherited, inherits, new_table, normalize, position_after,
		relative, replace, same_item, show, sorted, table_at, table_at_mut,
	},
	unit_kind::{UnitKind, is_mod_rs},
	use_entry::{UseEntry, entries, segment_text},
	walk::Walk,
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
		.with(OneTypePerFile)
		.with(AncillaryTypes)
		.with(TypeNamedFiles)
		.with(WiringOnlyModRs)
}
