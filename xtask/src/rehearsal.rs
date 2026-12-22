use std::{
	collections::BTreeSet,
	fs,
	path::{Path, PathBuf},
	process::Command,
};

use anyhow::{Context, Result, ensure};
use cargo_metadata::Metadata;
use toml_edit::{DocumentMut, Item, value};

use super::{CARGO, CRATES, Report};

pub(crate) fn build(
	extracted: &Path,
	scratch: &Path,
	version: &str,
	offline: bool,
	report: &mut Report,
) -> Result<PathBuf> {
	let binary = extracted.join(format!("cargo-opinionate-{version}"));
	let config = scratch.join("archive-patches.toml");
	let mut patches = DocumentMut::new();
	for name in CRATES {
		let path = extracted.join(format!("{name}-{version}"));
		patches["patch"]["crates-io"][name]["path"] =
			value(path.to_str().context("extraction path isn't UTF-8")?);
	}
	fs::write(&config, patches.to_string())?;

	let examples = scratch.join("consumer");
	fs::create_dir_all(examples.join("src/bin"))?;
	let mut manifest = "[package]\nname = \"archive-consumer\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[dependencies]\n".to_owned();
	for name in ["opinionate", "opinionate-cli", "opinionate-house"] {
		let readme = fs::read_to_string(extracted.join(format!("{name}-{version}/README.md")))?;
		let example = readme
			.split_once("```rust\n")
			.and_then(|(_, example)| example.split_once("\n```"))
			.with_context(|| format!("no Rust example in {name} README"))?
			.0;
		fs::write(examples.join(format!("src/bin/{name}.rs")), example)?;
		manifest.push_str(&format!("{name} = \"={version}\"\n"));
	}
	fs::write(
		examples.join("src/bin/custom.rs"),
		r#"
fn main() -> std::process::ExitCode {
	let custom = opinionate::Ruleset::new("custom").with(opinionate_house::WorkspaceLints);
	opinionate_cli::main([custom])
}
"#,
	)?;
	fs::write(examples.join("Cargo.toml"), manifest)?;
	fs::copy(binary.join("Cargo.lock"), examples.join("Cargo.lock"))?;

	let original = registry_entries(&binary.join("Cargo.lock"))?;
	for source in [&binary, &examples] {
		let manifest = source.join("Cargo.toml");
		if !offline {
			report.command(
				cargo(scratch, &config, "fetch")
					.arg("--manifest-path")
					.arg(&manifest),
			)?;
		} else {
			report.command(
				cargo(scratch, &config, "metadata")
					.args(["--format-version", "1", "--offline"])
					.arg("--manifest-path")
					.arg(&manifest),
			)?;
		}
		let resolved = report.command(
			cargo(scratch, &config, "metadata")
				.args(["--format-version", "1", "--locked", "--offline"])
				.arg("--manifest-path")
				.arg(&manifest),
		)?;
		let resolved: Metadata = serde_json::from_slice(&resolved.stdout)?;
		let mut first_party = BTreeSet::new();
		for package in &resolved.packages {
			let name = package.name.as_str();
			if CRATES.contains(&name) {
				let expected = extracted.join(format!("{name}-{version}"));
				check_package_path(package.manifest_path.as_std_path(), &expected)?;
				ensure!(
					package.source.is_none() && package.version.to_string() == version,
					"wrong source or version for {name}"
				);
				first_party.insert(name);
			}
		}
		let expected: BTreeSet<_> = CRATES
			.into_iter()
			.filter(|name| source == &binary || *name != "cargo-opinionate")
			.collect();
		ensure!(
			first_party == expected,
			"incomplete first-party package graph: {first_party:?}"
		);
		let current = registry_entries(&source.join("Cargo.lock"))?;
		ensure!(
			current.is_subset(&original),
			"third-party dependency changed in {}",
			source.display()
		);
		if source == &binary {
			ensure!(
				current == original,
				"packaged binary lost locked registry dependencies"
			);
		}
	}

	report.command(
		cargo(scratch, &config, "check")
			.args(["--locked", "--offline", "--bins"])
			.arg("--manifest-path")
			.arg(examples.join("Cargo.toml")),
	)?;
	let install = scratch.join("install");
	report.command(
		cargo(scratch, &config, "install")
			.args(["--locked", "--offline", "--path"])
			.arg(&binary)
			.arg("--root")
			.arg(&install),
	)?;
	ensure!(
		registry_entries(&binary.join("Cargo.lock"))? == original,
		"install changed the scratch lock"
	);
	Ok(
		install
			.join("bin")
			.join(format!("cargo-opinionate{}", std::env::consts::EXE_SUFFIX)),
	)
}

fn cargo(scratch: &Path, config: &Path, operation: &str) -> Command {
	let mut command = Command::new(CARGO);
	command
		.current_dir(scratch)
		.arg("--config")
		.arg(config)
		.arg(operation)
		.env("CARGO_TARGET_DIR", scratch.join("build"));
	command
}

fn registry_entries(path: &Path) -> Result<BTreeSet<(String, String, String, String)>> {
	let lock = fs::read_to_string(path)?.parse::<DocumentMut>()?;
	let mut entries = BTreeSet::new();
	for package in lock["package"]
		.as_array_of_tables()
		.context("missing lockfile packages")?
	{
		let field = |key: &str| {
			package
				.get(key)
				.and_then(Item::as_str)
				.map(str::to_owned)
				.with_context(|| format!("missing {key} in {}", path.display()))
		};
		let name = field("name")?;
		if CRATES.contains(&name.as_str()) || name == "archive-consumer" {
			continue;
		}
		let source = field("source")?;
		ensure!(
			source == "registry+https://github.com/rust-lang/crates.io-index",
			"unexpected source for {name}: {source}"
		);
		entries.insert((name, field("version")?, source, field("checksum")?));
	}
	Ok(entries)
}

fn check_package_path(manifest: &Path, expected: &Path) -> Result<()> {
	ensure!(
		manifest.canonicalize()? == expected.join("Cargo.toml").canonicalize()?,
		"first-party dependency resolved outside its extracted archive: {}",
		manifest.display()
	);
	Ok(())
}

#[cfg(test)]
mod tests {
	use std::fs;

	use super::check_package_path;

	#[test]
	fn rejects_a_manifest_outside_the_extracted_package() {
		let scratch = tempfile::tempdir().unwrap();
		let expected = scratch.path().join("extracted");
		fs::create_dir(&expected).unwrap();
		let manifest = expected.join("Cargo.toml");
		fs::write(&manifest, "").unwrap();
		check_package_path(&manifest, &expected).unwrap();
		let outside = scratch.path().join("Cargo.toml");
		fs::write(&outside, "").unwrap();
		assert!(
			check_package_path(&outside, &expected)
				.unwrap_err()
				.to_string()
				.contains("outside")
		);
	}
}
