//! The framework behind `cargo-opinionate`, an opinionated linter for rust.
//!
//! An opinion is a [`Rule`]: it looks at a [`Workspace`] and reports [`Diagnostic`]s, each of which
//! may carry a [`Fix`]. Rules are grouped into [`Ruleset`]s, and a [`Linter`] runs the rulesets a
//! binary bundles under a workspace's [`Config`] (its `opinionate.toml`): the level each rule runs
//! at, and the exceptions the project has recorded.
//!
//! A rule about Rust source reads the workspace's [`SourceTree`]: a [`SourceCrate`] for each target,
//! its [`Module`]s, and their [`RustFile`]s, parsed with rust-analyzer's parser. The framework
//! re-exports the exact version it uses as [`syntax`], so a ruleset always builds against the same
//! one; upgrading it is a breaking change to the framework.

mod config;
mod diagnostic;
mod edit;
mod error;
mod exception;
mod files;
mod findings;
mod fix;
mod level;
mod linter;
mod member;
mod module;
mod report;
mod rule;
mod ruleset;
mod rust_file;
mod source_crate;
mod source_tree;
mod span;
mod target;
mod toml_file;
mod workspace;

pub use ra_ap_syntax as syntax;

pub use self::{
	config::Config,
	diagnostic::{Diagnostic, Label},
	edit::Edit,
	error::Error,
	exception::Exception,
	findings::Findings,
	fix::{Fix, Safety},
	level::Level,
	linter::{Linter, RuleInfo},
	member::Member,
	module::Module,
	report::Report,
	rule::Rule,
	ruleset::Ruleset,
	rust_file::RustFile,
	source_crate::SourceCrate,
	source_tree::SourceTree,
	span::Span,
	target::{Target, TargetKind},
	toml_file::TomlFile,
	workspace::Workspace,
};
pub(crate) use self::{files::Files, target::targets_of, workspace::normalize};
