//! The framework behind `cargo-opinionate`, an opinionated linter for rust.
//!
//! An opinion is a [`Rule`]: it looks at a [`Workspace`] and reports [`Diagnostic`]s, each of which
//! may carry a [`Fix`]. Rules are grouped into [`Ruleset`]s, and a [`Linter`] runs the rulesets a
//! binary bundles under a workspace's [`Config`] (its `opinionate.toml`): the level each rule runs
//! at, and the exceptions the project has recorded.

mod config;
mod diagnostic;
mod edit;
mod error;
mod exception;
mod findings;
mod fix;
mod level;
mod linter;
mod member;
mod report;
mod rule;
mod ruleset;
mod span;
mod toml_file;
mod workspace;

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
	report::Report,
	rule::Rule,
	ruleset::Ruleset,
	span::Span,
	toml_file::TomlFile,
	workspace::Workspace,
};
