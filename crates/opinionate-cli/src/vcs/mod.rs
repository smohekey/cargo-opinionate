//! Whether the work tree is clean, read with the installed Git.

mod git;
mod index;
mod inspection;
mod paths;
mod status;

pub(crate) use self::inspection::state;
use self::{
	git::Git,
	index::Index,
	paths::{display_path, nul_records, path_from_bytes},
	status::Status,
};
