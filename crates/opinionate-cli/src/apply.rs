//! Applying fixes to the files they edit.

use std::{
	cmp::Reverse,
	collections::BTreeMap,
	fs, io,
	path::{Path, PathBuf},
};

use opinionate::{Diagnostic, Edit, Fix, Safety};

/// The fixes in `diagnostics` to apply in one round: the safe ones (and the unsafe ones too, with
/// `unsafe_fixes`), leaving out any that would edit the same text as one already chosen; those wait
/// for the next round, when the file has changed.
pub(crate) fn choose(diagnostics: &[Diagnostic], unsafe_fixes: bool) -> Vec<&Fix> {
	let mut chosen: Vec<&Fix> = Vec::new();
	for fix in diagnostics
		.iter()
		.filter_map(|diagnostic| diagnostic.fix.as_ref())
	{
		if fix.edits.is_empty() || fix.safety == Safety::Unsafe && !unsafe_fixes {
			continue;
		}
		let conflicts = fix.edits.iter().any(|edit| {
			chosen
				.iter()
				.flat_map(|fix| &fix.edits)
				.any(|other| other.conflicts_with(edit))
		});
		if !conflicts {
			chosen.push(fix);
		}
	}
	chosen
}

/// Apply `fixes`, which don't conflict, and say how many fixes changed each file.
pub(crate) fn apply(fixes: &[&Fix]) -> io::Result<BTreeMap<PathBuf, usize>> {
	let mut edits: BTreeMap<&Path, Vec<&Edit>> = BTreeMap::new();
	let mut counts: BTreeMap<PathBuf, usize> = BTreeMap::new();
	for fix in fixes {
		for edit in &fix.edits {
			edits.entry(&edit.file).or_default().push(edit);
		}
		let mut files: Vec<&Path> = fix.edits.iter().map(|edit| edit.file.as_path()).collect();
		files.dedup();
		for file in files {
			*counts.entry(file.to_path_buf()).or_default() += 1;
		}
	}
	for (file, mut file_edits) in edits {
		let mut text = match fs::read_to_string(file) {
			Ok(text) => text,
			Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
			Err(error) => return Err(error),
		};
		// From the end, so each edit's offsets still hold when it's made.
		file_edits.sort_by_key(|edit| Reverse(edit.range.start));
		for edit in file_edits {
			text.replace_range(edit.range.clone(), &edit.replacement);
		}
		fs::write(file, text)?;
	}
	Ok(counts)
}
