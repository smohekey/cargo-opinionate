use std::{io, ops::Range, path::PathBuf};

/// Why a workspace or its config couldn't be loaded.
#[derive(Debug, thiserror::Error)]
pub enum Error {
	/// `cargo metadata` failed: there's no workspace here, or cargo rejects a manifest. The source
	/// says why.
	#[error("couldn't load the workspace")]
	Metadata(#[from] cargo_metadata::Error),
	#[error("couldn't read {}: {source}", path.display())]
	Read {
		path: PathBuf,
		#[source]
		source: io::Error,
	},
	/// A file that should be TOML isn't, or a config that doesn't say what it should; `span` is
	/// where in the file, when there's a place to point at.
	#[error("{message}")]
	Invalid {
		path: PathBuf,
		span: Option<Range<usize>>,
		message: String,
	},
}
