use std::path::PathBuf;

use anyhow::{Context, Result, ensure};

/// Git emits raw filename bytes on Unix and UTF-8 on Windows. Never use a lossy filename for
/// membership checks; a filename the platform can't represent makes the inspection fail.
pub(super) fn path_from_bytes(bytes: &[u8]) -> Result<PathBuf> {
	ensure!(
		!bytes.is_empty() && !bytes.contains(&0),
		"Git returned an invalid path"
	);
	#[cfg(unix)]
	{
		use std::{ffi::OsString, os::unix::ffi::OsStringExt};
		Ok(PathBuf::from(OsString::from_vec(bytes.to_vec())))
	}
	#[cfg(not(unix))]
	{
		Ok(PathBuf::from(
			std::str::from_utf8(bytes).context("Git returned a path that isn't UTF-8")?,
		))
	}
}

pub(super) fn nul_records(bytes: &[u8]) -> Result<impl Iterator<Item = &[u8]>> {
	let contents = if bytes.is_empty() {
		bytes
	} else {
		bytes
			.strip_suffix(b"\0")
			.context("Git returned unterminated records")?
	};
	ensure!(
		bytes.is_empty()
			|| !contents
				.split(|byte| *byte == 0)
				.any(|entry| entry.is_empty()),
		"Git returned an empty record"
	);
	Ok(
		contents
			.split(|byte| *byte == 0)
			.filter(|entry| !entry.is_empty()),
	)
}

/// Keep ordinary names readable, but quote whitespace, control characters and non-ASCII bytes.
pub(super) fn display_path(bytes: &[u8]) -> String {
	if bytes
		.iter()
		.all(|byte| byte.is_ascii_graphic() && !matches!(*byte, b'"' | b'\\'))
	{
		String::from_utf8_lossy(bytes).into_owned()
	} else {
		format!("\"{}\"", bytes.escape_ascii())
	}
}
