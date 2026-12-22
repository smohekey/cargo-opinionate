use std::{
	fs, io,
	ops::Range,
	path::{Path, PathBuf},
};

use toml_edit::{Document, DocumentMut, Table};

use super::{Edit, Error, Span};

/// A TOML file as read: its text, and the document parsed from it with the spans diagnostics point
/// at. Fixes are made by editing a copy ([`TomlFile::edit`]), which keeps the file's formatting.
#[derive(Clone, Debug)]
pub struct TomlFile {
	path: PathBuf,
	document: Document<String>,
}

impl TomlFile {
	/// Read and parse the file at `path`.
	pub fn read(path: impl Into<PathBuf>) -> Result<Self, Error> {
		let path = path.into();
		match Self::read_if_exists(path.clone())? {
			Some(file) => Ok(file),
			None => Err(Error::Read {
				path,
				source: io::ErrorKind::NotFound.into(),
			}),
		}
	}

	/// Read and parse the file at `path`, or None if there's no such file.
	pub fn read_if_exists(path: impl Into<PathBuf>) -> Result<Option<Self>, Error> {
		let path = path.into();
		match fs::read_to_string(&path) {
			Ok(text) => Self::parse(path, text).map(Some),
			Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
			Err(source) => Err(Error::Read { path, source }),
		}
	}

	/// Parse `text` as the content of the file at `path`.
	pub fn parse(path: impl Into<PathBuf>, text: String) -> Result<Self, Error> {
		let path = path.into();
		match Document::parse(text) {
			Ok(document) => Ok(Self { path, document }),
			Err(error) => Err(Error::Invalid {
				path,
				span: error.span(),
				message: format!("invalid TOML: {}", error.message()),
			}),
		}
	}

	pub fn path(&self) -> &Path {
		&self.path
	}

	pub fn text(&self) -> &str {
		self.document.raw()
	}

	/// The parsed document, whose items carry their spans in [`TomlFile::text`].
	pub fn document(&self) -> &Document<String> {
		&self.document
	}

	/// The document's root table.
	pub fn table(&self) -> &Table {
		self.document.as_table()
	}

	/// The span of `range` in this file, for a diagnostic.
	pub fn span(&self, range: Option<Range<usize>>) -> Option<Span> {
		range.map(|range| Span::new(&self.path, range))
	}

	/// The edit that makes `change` to the file: `change` gets an editable copy of the document,
	/// and the edit replaces only the text that rendering it changes. None if nothing changed.
	pub fn edit(&self, change: impl FnOnce(&mut DocumentMut)) -> Option<Edit> {
		let mut document = self.document.clone().into_mut();
		change(&mut document);
		let old = self.text();
		let mut new = document.to_string();
		// toml_edit can emit LF even when the original used CRLF. Restore the original line
		// endings before calculating byte offsets so an edit doesn't rewrite untouched lines.
		if old.contains("\r\n")
			&& old
				.split_inclusive('\n')
				.all(|line| !line.ends_with('\n') || line.ends_with("\r\n"))
		{
			let mut crlf = String::with_capacity(new.len());
			for line in new.split_inclusive('\n') {
				if let Some(text) = line.strip_suffix('\n').filter(|text| !text.ends_with('\r')) {
					crlf.push_str(text);
					crlf.push_str("\r\n");
				} else {
					crlf.push_str(line);
				}
			}
			new = crlf;
		}
		Edit::between(&self.path, old, &new)
	}
}
