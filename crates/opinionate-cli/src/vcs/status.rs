use std::path::PathBuf;

use anyhow::{Context, Result, ensure};

use super::{display_path, nul_records, path_from_bytes};

/// Porcelain v1 records, with untracked paths retained separately for coverage checks.
pub(super) struct Status {
	pub(super) changes: Vec<String>,
	pub(super) untracked: Vec<PathBuf>,
}

impl Status {
	pub(super) fn parse(bytes: &[u8]) -> Result<Self> {
		let mut status = Self {
			changes: Vec::new(),
			untracked: Vec::new(),
		};
		let mut records = nul_records(bytes)?;
		while let Some(record) = records.next() {
			ensure!(
				record.len() > 3
					&& record[2] == b' '
					&& record[..2].iter().all(|byte| b" MTADRCU?!".contains(byte)),
				"invalid Git status record"
			);
			let xy = std::str::from_utf8(&record[..2])?;
			let bytes = &record[3..];
			let path = path_from_bytes(bytes)?;
			let description = if record[..2].iter().any(|byte| matches!(*byte, b'R' | b'C')) {
				let original = records
					.next()
					.context("Git returned a rename without its original path")?;
				path_from_bytes(original)?;
				format!("{} -> {}", display_path(original), display_path(bytes))
			} else {
				display_path(bytes)
			};
			status.changes.push(format!("{xy} {description}"));
			if xy == "??" {
				status.untracked.push(path);
			}
		}
		Ok(status)
	}
}

#[cfg(test)]
mod tests {
	use super::Status;

	#[test]
	fn malformed_records_cannot_be_treated_as_a_clean_status() {
		for bytes in [
			b"\0".as_slice(),
			b" M file",
			b"R  destination\0",
			b"?? \0",
			b" M file\0\0",
			b"?? file\0garbage\0",
		] {
			assert!(Status::parse(bytes).is_err(), "{bytes:?}");
		}
	}

	#[test]
	fn copies_consume_the_original_path_and_leave_following_records_intact() {
		let status = Status::parse(b"C  copy\0original\0?? next\0").unwrap();
		assert_eq!(status.changes, ["C  original -> copy", "?? next"]);
		assert_eq!(status.untracked, [std::path::PathBuf::from("next")]);
	}

	#[cfg(unix)]
	#[test]
	fn non_utf8_paths_are_preserved_and_control_characters_are_escaped() {
		use std::os::unix::ffi::OsStrExt;
		let status = Status::parse(b"?? note\xff\t\n.txt\0").unwrap();
		assert_eq!(
			status.untracked[0].as_os_str().as_bytes(),
			b"note\xff\t\n.txt"
		);
		assert_eq!(status.changes, ["?? \"note\\xff\\t\\n.txt\""]);
	}
}
