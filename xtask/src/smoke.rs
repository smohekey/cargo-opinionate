use std::{fs, path::Path, process::Command};

use anyhow::{Result, ensure};
use serde_json::Value;

use super::{CARGO, Report};

const RULE: &str = "house::prefixed-imports";
const CONFIG: &str = "[rules]\n\"house::prefixed-imports\" = \"deny\"\n";
const EXCEPTION: &str = "[[exceptions]]\nrule = \"house::prefixed-imports\"\npackage = \"member\"\nreason = \"Deliberate in this smoke fixture\"\n";
const MEMBER: &str = "[package]\nname = \"member\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const SOURCE: &str = "pub mod widget { pub struct Widget; }\nuse widget::Widget;\npub fn make() -> Widget { Widget }\n";

pub(crate) fn run(
	program: &Path,
	scratch: &Path,
	version: &str,
	report: &mut Report,
) -> Result<()> {
	let dir = scratch.join("smoke");
	let member = dir.join("member");
	let manifest = member.join("Cargo.toml");
	let source = member.join("src/lib.rs");
	let config = dir.join("opinionate.toml");
	let git_config = scratch.join("empty-git-config");
	fs::create_dir_all(member.join("src"))?;
	fs::write(&git_config, "")?;
	fs::write(
		dir.join("Cargo.toml"),
		"[workspace]\nmembers = [\"member\"]\nresolver = \"3\"\n[workspace.package]\nedition = \"2024\"\n",
	)?;
	fs::write(&manifest, MEMBER)?;
	fs::write(&source, SOURCE)?;

	// Use the exact installed binary with the arguments Cargo passes to its subcommand.
	let run = |args: &[&str]| {
		let mut command = Command::new(program);
		command
			.current_dir(&dir)
			.arg("opinionate")
			.args(args)
			.env("CARGO", CARGO)
			.env("GIT_CONFIG_GLOBAL", &git_config)
			.env("GIT_CONFIG_NOSYSTEM", "1")
			.env("NO_COLOR", "1");
		command
	};
	let output = report.command(&mut run(&["--version"]))?;
	ensure!(
		String::from_utf8_lossy(&output.stdout)
			.split_whitespace()
			.last()
			== Some(version),
		"unexpected installed version"
	);
	let output = report.command(&mut run(&["rules"]))?;
	ensure!(
		String::from_utf8_lossy(&output.stdout)
			.lines()
			.any(|line| line.starts_with(RULE)),
		"missing installed rule"
	);
	let output = report.command(&mut run(&["check"]))?;
	ensure!(
		String::from_utf8_lossy(&output.stderr).contains(RULE),
		"expected a warning-only finding"
	);

	fs::write(&config, CONFIG)?;
	let output = report.expect(&mut run(&["check", "--message-format", "json"]), 1)?;
	let diagnostics = std::str::from_utf8(&output.stdout)?
		.lines()
		.map(serde_json::from_str::<Value>)
		.collect::<serde_json::Result<Vec<_>>>()?;
	ensure!(
		diagnostics
			.iter()
			.any(|d| d["code"]["code"] == RULE && d["level"] == "error"),
		"missing deny-level JSON diagnostic"
	);
	fs::write(&config, format!("{CONFIG}\n{EXCEPTION}"))?;
	let output = report.command(&mut run(&["check"]))?;
	ensure!(
		!String::from_utf8_lossy(&output.stderr).contains(RULE),
		"reasoned exception didn't suppress the finding"
	);
	fs::write(&config, CONFIG)?;

	let git = |args: &[&str]| {
		let mut command = Command::new("git");
		command
			.current_dir(&dir)
			.args([
				"-c",
				"user.name=Release smoke test",
				"-c",
				"user.email=smoke@example.invalid",
				"-c",
				"commit.gpgsign=false",
				"-c",
				"core.autocrlf=false",
			])
			.args(args)
			.env("GIT_CONFIG_GLOBAL", &git_config)
			.env("GIT_CONFIG_NOSYSTEM", "1");
		command
	};
	report.command(&mut git(&["init", "-q"]))?;
	report.command(&mut git(&["add", "-A"]))?;
	report.command(&mut git(&["commit", "-qm", "fixture"]))?;
	let draft = dir.join("draft.txt");
	fs::write(&draft, "dirty\n")?;
	let output = report.expect(&mut run(&["fix"]), 2)?;
	ensure!(
		String::from_utf8_lossy(&output.stderr).contains("draft.txt"),
		"fix didn't identify the dirty file"
	);
	ensure!(
		fs::read_to_string(&manifest)? == MEMBER && fs::read_to_string(&source)? == SOURCE,
		"refused fix wrote to the fixture"
	);
	fs::remove_file(draft)?;
	report.command(&mut run(&["fix"]))?;
	ensure!(
		fs::read_to_string(&manifest)?.contains("edition.workspace = true"),
		"missing safe manifest fix"
	);
	ensure!(
		fs::read_to_string(&source)?.contains("use self::widget::Widget;"),
		"missing safe source fix"
	);
	report.command(&mut run(&["check"]))?;
	Ok(())
}
