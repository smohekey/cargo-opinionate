//! The subcommands.

mod check_args;
mod fix_args;
mod rules_args;

pub(crate) use self::{check_args::CheckArgs, fix_args::FixArgs, rules_args::RulesArgs};
