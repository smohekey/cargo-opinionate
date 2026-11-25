use std::{ops::Range, path::PathBuf};

/// A replacement of a range of text in one file. A file that doesn't exist yet reads as empty, so an
/// edit at `0..0` of a missing file creates it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
	/// The file, as an absolute path.
	pub file: PathBuf,
	/// The bytes replaced, as offsets into the file's current text.
	pub range: Range<usize>,
	/// The text put in their place.
	pub replacement: String,
}

impl Edit {
	pub fn new(
		file: impl Into<PathBuf>,
		range: Range<usize>,
		replacement: impl Into<String>,
	) -> Self {
		Self {
			file: file.into(),
			range,
			replacement: replacement.into(),
		}
	}

	/// The single edit turning `old` into `new`: the lines between the lines they start with in
	/// common and the lines they end with in common. None when they're the same.
	pub fn between(file: impl Into<PathBuf>, old: &str, new: &str) -> Option<Self> {
		if old == new {
			return None;
		}
		let old_lines: Vec<&str> = old.split_inclusive('\n').collect();
		let new_lines: Vec<&str> = new.split_inclusive('\n').collect();
		let prefix = old_lines
			.iter()
			.zip(&new_lines)
			.take_while(|(a, b)| a == b)
			.count();
		let suffix = old_lines[prefix..]
			.iter()
			.rev()
			.zip(new_lines[prefix..].iter().rev())
			.take_while(|(a, b)| a == b)
			.count();
		let start: usize = old_lines[..prefix].iter().map(|line| line.len()).sum();
		let tail: usize = old_lines[old_lines.len() - suffix..]
			.iter()
			.map(|line| line.len())
			.sum();
		Some(Self::new(
			file,
			start..old.len() - tail,
			&new[start..new.len() - tail],
		))
	}

	/// Whether applying both edits to the same text would be ambiguous: their ranges intersect, or
	/// both insert at the same place.
	pub fn conflicts_with(&self, other: &Self) -> bool {
		self.file == other.file
			&& (self.range.start < other.range.end && other.range.start < self.range.end
				|| self.range.start == other.range.start)
	}
}

#[cfg(test)]
mod tests {
	use super::Edit;

	#[test]
	fn between_replaces_only_the_lines_that_changed() {
		let edit = Edit::between("f", "a = 1\nb = 2\nc = 3\n", "a = 1\nb = 9\nc = 3\n").unwrap();
		assert_eq!(edit.range, 6..12);
		assert_eq!(edit.replacement, "b = 9\n");
	}

	#[test]
	fn between_widens_a_change_inside_a_line() {
		let old = "[package]\n\n[dependencies]\n";
		let new = "[package]\n\n[lints]\nworkspace = true\n\n[dependencies]\n";
		let edit = Edit::between("f", old, new).unwrap();
		assert_eq!(edit.range, 11..11);
		assert_eq!(edit.replacement, "[lints]\nworkspace = true\n\n");
	}

	#[test]
	fn between_inserts_with_an_empty_range() {
		let edit = Edit::between("f", "a\nc\n", "a\nb\nc\n").unwrap();
		assert_eq!(edit.range.start, edit.range.end);
		assert_eq!(edit.replacement.len(), 2);
	}

	#[test]
	fn between_is_none_for_the_same_text() {
		assert!(Edit::between("f", "x", "x").is_none());
	}

	#[test]
	fn between_keeps_to_character_boundaries() {
		let edit = Edit::between("f", "é", "è").unwrap();
		assert_eq!(edit.range, 0..2);
		assert_eq!(edit.replacement, "è");
	}

	#[test]
	fn insertions_at_the_same_place_conflict() {
		let a = Edit::new("f", 3..3, "x");
		let b = Edit::new("f", 3..3, "y");
		assert!(a.conflicts_with(&b));
		assert!(!a.conflicts_with(&Edit::new("g", 3..3, "y")));
		assert!(!Edit::new("f", 0..2, "x").conflicts_with(&Edit::new("f", 2..4, "y")));
	}
}
