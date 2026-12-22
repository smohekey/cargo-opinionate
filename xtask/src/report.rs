use std::{
	fs::{self, File},
	io::Write,
	path::Path,
	process::{Command, Output},
};

use anyhow::{Context, Result, ensure};

pub(crate) struct Report(File);

impl Report {
	pub(crate) fn new(path: &Path) -> Result<Self> {
		fs::create_dir_all(path.parent().unwrap())?;
		println!("Release verification report: {}", path.display());
		Ok(Self(File::create(path)?))
	}

	pub(crate) fn note(&mut self, message: &str) -> Result<()> {
		println!("{message}");
		writeln!(self.0, "{message}")?;
		Ok(())
	}

	pub(crate) fn command(&mut self, command: &mut Command) -> Result<Output> {
		self.expect(command, 0)
	}

	pub(crate) fn expect(&mut self, command: &mut Command, code: i32) -> Result<Output> {
		let invocation = format!("{:?} {:?}", command.get_program(), command.get_args());
		self.note(&format!("$ {invocation}"))?;
		let output = command
			.output()
			.with_context(|| format!("couldn't start {invocation}"))?;
		writeln!(self.0, "Exit: {} (expected {code})", output.status)?;
		self.0.write_all(&output.stdout)?;
		self.0.write_all(&output.stderr)?;
		writeln!(self.0)?;
		ensure!(
			output.status.code() == Some(code),
			"{invocation} exited with {}: {}",
			output.status,
			String::from_utf8_lossy(&output.stderr).trim()
		);
		Ok(output)
	}
}
