use std::{
	collections::BTreeSet,
	fs,
	io::Cursor,
	path::{Component, Path},
};

use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use toml_edit::{DocumentMut, Item};

use super::Report;

pub(crate) fn audit(
	root: &Path,
	staging: &Path,
	extracted: &Path,
	name: &str,
	version: &str,
	msrv: &str,
	report: &mut Report,
) -> Result<()> {
	let prefix = format!("{name}-{version}");
	use std::fmt::Write as _;
	let bytes = fs::read(staging.join(format!("{prefix}.crate")))?;
	let mut archive = tar::Archive::new(GzDecoder::new(Cursor::new(&bytes)));
	let mut files = BTreeSet::new();
	for entry in archive.entries()? {
		let mut entry = entry?;
		let path = entry.path()?.into_owned();
		ensure!(
			path.starts_with(&prefix) && path.components().all(|p| matches!(p, Component::Normal(_))),
			"invalid archive path: {}",
			path.display()
		);
		ensure!(
			entry.header().entry_type().is_file() && files.insert(path.clone()),
			"non-file or duplicate archive entry: {}",
			path.display()
		);
		ensure!(
			entry.unpack_in(extracted)?,
			"couldn't unpack {}",
			path.display()
		);
	}
	let package = extracted.join(&prefix);
	let checkout = root.join("crates").join(name);
	let entry = if name == "cargo-opinionate" {
		"src/main.rs"
	} else {
		"src/lib.rs"
	};
	let has = |path: &str| files.contains(&Path::new(&prefix).join(path));
	require_files(entry, has)?;
	compare_source(&checkout.join("src"), &package.join("src"))?;
	for license in ["LICENSE-APACHE", "LICENSE-MIT"] {
		ensure!(
			fs::read(package.join(license))? == fs::read(root.join(license))?,
			"wrong {license} in {name}"
		);
	}
	let readme = if name == "cargo-opinionate" {
		root.join("README.md")
	} else {
		checkout.join("README.md")
	};
	ensure!(
		fs::read(package.join("README.md"))? == fs::read(readme)?,
		"wrong README in {name}"
	);
	for file in &files {
		let path = file.strip_prefix(&prefix)?;
		ensure!(
			path.starts_with("src")
				|| matches!(
					path.to_str(),
					Some(
						"Cargo.toml"
							| "Cargo.toml.orig"
							| "Cargo.lock"
							| ".cargo_vcs_info.json"
							| "README.md"
							| "LICENSE-MIT"
							| "LICENSE-APACHE"
					)
				),
			"unexpected archive entry: {}",
			file.display()
		);
	}
	let manifest = fs::read_to_string(package.join("Cargo.toml"))?.parse::<DocumentMut>()?;
	let meta = &manifest["package"];
	for (key, value) in [
		("name", name),
		("version", version),
		("rust-version", msrv),
		("edition", "2024"),
		("license", "MIT OR Apache-2.0"),
		("readme", "README.md"),
	] {
		ensure!(
			meta.get(key).and_then(Item::as_str) == Some(value),
			"wrong {key} in {name}"
		);
	}
	ensure!(
		manifest.get("workspace").is_none()
			&& manifest.get("patch").is_none()
			&& manifest.get("replace").is_none()
			&& manifest.get("test").is_none(),
		"unexpected tables in {name}"
	);
	for key in ["bin", "example", "bench"] {
		if let Some(targets) = manifest.get(key).and_then(Item::as_array_of_tables) {
			for target in targets {
				ensure!(
					target.get("path").and_then(Item::as_str).is_some_and(has),
					"missing {key} target in {name}"
				);
			}
		}
	}
	if let Some(lib) = manifest.get("lib") {
		ensure!(
			lib.get("path").and_then(Item::as_str).is_some_and(has),
			"missing library target in {name}"
		);
	}
	check_dependencies(manifest.as_item(), version)?;
	let mut checksum = String::with_capacity(64);
	for byte in Sha256::digest(&bytes) {
		write!(checksum, "{byte:02x}")?;
	}
	report.note(&format!(
		"{prefix}.crate: {} files, {} bytes, SHA-256 {checksum}",
		files.len(),
		bytes.len()
	))
}

fn compare_source(checkout: &Path, extracted: &Path) -> Result<()> {
	for entry in fs::read_dir(checkout)? {
		let entry = entry?;
		let expected = extracted.join(entry.file_name());
		if entry.file_type()?.is_dir() {
			compare_source(&entry.path(), &expected)?;
		} else {
			ensure!(
				fs::read(entry.path())?
					== fs::read(&expected).with_context(|| format!("missing {}", expected.display()))?,
				"source differs: {}",
				expected.display()
			);
		}
	}
	Ok(())
}

fn require_files(entry: &str, has: impl Fn(&str) -> bool) -> Result<()> {
	for path in [
		"Cargo.toml",
		"Cargo.lock",
		"README.md",
		"LICENSE-MIT",
		"LICENSE-APACHE",
		entry,
	] {
		ensure!(has(path), "archive is missing {path}");
	}
	Ok(())
}

fn check_dependencies(manifest: &Item, version: &str) -> Result<()> {
	for key in ["dependencies", "build-dependencies", "dev-dependencies"] {
		if let Some(table) = manifest.get(key).and_then(Item::as_table_like) {
			for (name, dep) in table.iter() {
				let requirement = dep
					.as_str()
					.or_else(|| dep.get("version").and_then(Item::as_str));
				ensure!(
					requirement.is_some()
						&& ["path", "git", "registry", "registry-index", "workspace"]
							.iter()
							.all(|key| dep.get(key).is_none()),
					"dependency {name} doesn't resolve from crates.io"
				);
				if super::CRATES.contains(&name) {
					ensure!(
						requirement == Some(version),
						"wrong registry requirement for {name}"
					);
				}
			}
		}
	}
	if let Some(targets) = manifest.get("target").and_then(Item::as_table_like) {
		for (_, target) in targets.iter() {
			check_dependencies(target, version)?;
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::require_files;

	#[test]
	fn incomplete_archive_is_rejected() {
		let error = require_files("src/lib.rs", |path| path != "LICENSE-APACHE").unwrap_err();
		assert!(error.to_string().contains("LICENSE-APACHE"));
	}
}
