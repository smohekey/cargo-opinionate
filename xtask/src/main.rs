mod archive;
mod rehearsal;
mod report;
mod smoke;

use std::{
	fs,
	path::Path,
	process::{Command, ExitCode},
};

use anyhow::{Result, ensure};
use clap::{Parser, Subcommand};
use toml_edit::DocumentMut;

use self::report::Report;

const CRATES: [&str; 4] = [
	"opinionate",
	"opinionate-cli",
	"opinionate-house",
	"cargo-opinionate",
];
const CARGO: &str = env!("CARGO");

#[derive(Parser)]
struct Args {
	#[command(subcommand)]
	command: Task,
}

#[derive(Subcommand)]
enum Task {
	/// Verify the four release archives and run the binary built from them.
	VerifyRelease {
		/// Use only packages already in the Cargo cache.
		#[arg(long)]
		offline: bool,
		/// Allow package contents from an uncommitted checkout.
		#[arg(long)]
		allow_dirty: bool,
	},
}

fn main() -> ExitCode {
	let Task::VerifyRelease {
		offline,
		allow_dirty,
	} = Args::parse().command;
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
	let result =
		Report::new(&root.join("target/release-verification/report.txt")).and_then(|mut report| {
			let result = verify(root, offline, allow_dirty, &mut report);
			report.note(&match &result {
				Ok(()) => "Extracted archive verification passed".into(),
				Err(error) => format!("Extracted archive verification failed: {error:#}"),
			})?;
			result
		});
	match result {
		Ok(()) => ExitCode::SUCCESS,
		Err(error) => {
			eprintln!("{error:#}");
			ExitCode::FAILURE
		}
	}
}

fn verify(root: &Path, offline: bool, allow_dirty: bool, report: &mut Report) -> Result<()> {
	report.note(&format!(
		"Host: {} {}",
		std::env::consts::OS,
		std::env::consts::ARCH
	))?;
	report.command(
		Command::new("git")
			.current_dir(root)
			.args(["rev-parse", "HEAD"]),
	)?;
	let status = report.command(Command::new("git").current_dir(root).args([
		"status",
		"--porcelain=v1",
		"--untracked-files=all",
	]))?;
	let dirty = !status.stdout.is_empty();
	report.note(&format!("Dirty source tree: {dirty}"))?;
	ensure!(
		allow_dirty || !dirty,
		"commit changes first or pass --allow-dirty for a development run"
	);
	for (program, flag) in [
		(CARGO, "--version"),
		("rustc", "-vV"),
		("git", "--version"),
		("rustfmt", "--version"),
	] {
		report.command(Command::new(program).current_dir(root).arg(flag))?;
	}

	let manifest = fs::read_to_string(root.join("Cargo.toml"))?.parse::<DocumentMut>()?;
	let package = &manifest["workspace"]["package"];
	let version = package["version"].as_str().unwrap();
	let msrv = package["rust-version"].as_str().unwrap();
	let scratch = tempfile::tempdir()?;
	let stage = scratch.path().join("archives");
	let extracted = scratch.path().join("extracted");
	fs::create_dir(&extracted)?;
	let mut command = Command::new(CARGO);
	command
		.current_dir(root)
		.args(["package", "--locked", "--no-verify"])
		.arg("--target-dir")
		.arg(&stage);
	for name in CRATES {
		command.args(["-p", name]);
	}
	if offline {
		command.arg("--offline");
	}
	if allow_dirty {
		command.arg("--allow-dirty");
	}
	report.note("Generating archives for independent verification")?;
	report.command(&mut command)?;
	for name in CRATES {
		archive::audit(
			root,
			&stage.join("package"),
			&extracted,
			name,
			version,
			msrv,
			report,
		)?;
	}
	let program = rehearsal::build(&extracted, scratch.path(), version, offline, report)?;
	smoke::run(&program, scratch.path(), version, report)
}
