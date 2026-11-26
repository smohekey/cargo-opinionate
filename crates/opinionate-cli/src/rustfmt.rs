//! Formatting the Rust files a fix changed, as `cargo fmt` would format them.

use std::{
	env,
	ffi::OsString,
	fs,
	io::{self, Write},
	path::{Path, PathBuf},
	process::{Command, Stdio},
};

use opinionate::{Workspace, syntax::Edition};

/// Format each Rust file among `files` with rustfmt, in its crate's edition. Each file's text goes
/// through rustfmt on stdin, run from the file's folder: it then finds the same `rustfmt.toml` as
/// `cargo fmt` (walking up from there) and gives the same bytes, but formats only that file, where
/// given the file it would also format every module the file declares. A `rustfmt.toml` `ignore`
/// list isn't applied. `$RUSTFMT` names the rustfmt to run, as for `cargo fmt`. A file is written
/// back only when rustfmt changed it. What couldn't be formatted is returned, as warnings.
pub(crate) fn format_files<'a>(
	files: impl IntoIterator<Item = &'a PathBuf>,
	workspace: &Workspace,
) -> Vec<String> {
	let program = env::var_os("RUSTFMT").unwrap_or_else(|| OsString::from("rustfmt"));
	let mut warnings = Vec::new();
	for file in files {
		if file.extension().is_none_or(|extension| extension != "rs") {
			continue;
		}
		if let Err(reason) = format_file(&program, file, edition_of(file, workspace)) {
			let shown = file.strip_prefix(workspace.root()).unwrap_or(file);
			warnings.push(format!(
				"`{}` couldn't format {}, so it needs formatting: {reason}",
				program.to_string_lossy(),
				shown.display()
			));
		}
	}
	warnings
}

/// The edition `file` is compiled in: its crate's, from the workspace's source (the first crate's,
/// for a file several share); the newest, for a file no crate declares.
fn edition_of(file: &Path, workspace: &Workspace) -> Edition {
	workspace
		.sources()
		.ok()
		.and_then(|tree| {
			tree
				.files()
				.iter()
				.find(|source| source.path() == file)
				.map(|source| source.edition())
		})
		.unwrap_or(Edition::LATEST)
}

fn format_file(program: &OsString, file: &Path, edition: Edition) -> Result<(), String> {
	let text = fs::read(file).map_err(|error| error.to_string())?;
	let mut child = Command::new(program)
		.arg("--edition")
		.arg(edition.to_string())
		.current_dir(file.parent().unwrap_or(Path::new(".")))
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.map_err(|error| match error.kind() {
			io::ErrorKind::NotFound => "it isn't installed".to_owned(),
			_ => error.to_string(),
		})?;
	// rustfmt reads all of stdin before it writes, so writing it all first can't deadlock.
	child
		.stdin
		.take()
		.expect("stdin is piped")
		.write_all(&text)
		.map_err(|error| error.to_string())?;
	let output = child
		.wait_with_output()
		.map_err(|error| error.to_string())?;
	// rustfmt warns on stderr (about a nightly-only option, say) and still formats; only its exit
	// status says it failed.
	if !output.status.success() {
		let stderr = String::from_utf8_lossy(&output.stderr);
		let reason = stderr
			.lines()
			.find(|line| !line.trim().is_empty())
			.unwrap_or("it failed");
		return Err(reason.to_owned());
	}
	if output.stdout != text {
		fs::write(file, &output.stdout).map_err(|error| error.to_string())?;
	}
	Ok(())
}
