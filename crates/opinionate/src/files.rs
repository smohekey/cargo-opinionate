use std::{
	collections::HashMap,
	fs, io,
	path::{Path, PathBuf},
};

use super::{Error, RustFile, normalize, syntax::Edition};

/// The files read so far, each once per edition.
#[derive(Default)]
pub(crate) struct Files {
	pub(crate) list: Vec<RustFile>,
	index: HashMap<(PathBuf, Edition), usize>,
}

impl Files {
	/// The file at `path`, read and parsed in `edition`; None when there's no file there.
	pub(crate) fn get(&mut self, path: &Path, edition: Edition) -> Result<Option<usize>, Error> {
		let path = normalize(path);
		if let Some(&index) = self.index.get(&(path.clone(), edition)) {
			return Ok(Some(index));
		}
		let bytes = match fs::read(&path) {
			Ok(bytes) => bytes,
			Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
			Err(source) => return Err(Error::Read { path, source }),
		};
		let text = String::from_utf8(bytes).map_err(|_| Error::Invalid {
			path: path.clone(),
			span: None,
			message: format!("{} isn't UTF-8", path.display()),
		})?;
		let index = self.list.len();
		self.list.push(RustFile::parse(path.clone(), text, edition));
		self.index.insert((path, edition), index);
		Ok(Some(index))
	}
}
