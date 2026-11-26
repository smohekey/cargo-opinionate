use std::{
	collections::HashMap,
	fs, io,
	path::{Path, PathBuf},
};

use super::{
	Error, Module, RustFile, SourceCrate, Target, Workspace,
	syntax::{
		AstNode, Edition,
		ast::{self, HasAttrs, HasName, HasVisibility},
	},
};

/// The workspace's Rust source: a crate for each of its members' targets, with its module tree, and
/// each file read and parsed once (a `tests/support/mod.rs` many test crates share, say).
#[derive(Clone, Debug)]
pub struct SourceTree {
	crates: Vec<SourceCrate>,
	files: Vec<RustFile>,
}

impl SourceTree {
	/// Read every target's crate root and the modules it declares, as rustc finds them: `mod x;` is
	/// `x.rs` or `x/mod.rs` beside a crate root, a `mod.rs` or a file a `#[path]` loads, and under
	/// `foo/` beside any other `foo.rs`; a `#[path]` is relative to the file's folder, or, inside an
	/// inline module, to where that module's children are. Every `mod` counts, whatever its `cfg`;
	/// one whose file isn't there is left out, as rustc would fail on it anyway. Modules a macro
	/// generates aren't seen. Edition 2015 crates are left out: their `use` paths mean something
	/// else.
	pub(crate) fn load(workspace: &Workspace) -> Result<Self, Error> {
		let mut files = Files::default();
		let mut crates = Vec::new();
		for (index, member) in workspace.members().iter().enumerate() {
			for target in member.targets() {
				if target.edition() == Edition::Edition2015 {
					continue;
				}
				if let Some(modules) = modules(&mut files, target)? {
					crates.push(SourceCrate::new(index, target.clone(), modules));
				}
			}
		}
		Ok(Self {
			crates,
			files: files.list,
		})
	}

	/// Every target's crate, in member order and then `cargo metadata`'s target order.
	pub fn crates(&self) -> &[SourceCrate] {
		&self.crates
	}

	/// Every file read, each once per edition.
	pub fn files(&self) -> &[RustFile] {
		&self.files
	}

	pub fn file(&self, index: usize) -> &RustFile {
		&self.files[index]
	}

	/// The file `module` is in.
	pub fn file_of(&self, module: &Module) -> &RustFile {
		&self.files[module.file()]
	}
}

/// The files read so far, each once per edition.
#[derive(Default)]
struct Files {
	list: Vec<RustFile>,
	index: HashMap<(PathBuf, Edition), usize>,
}

impl Files {
	/// The file at `path`, read and parsed in `edition`; None when there's no file there.
	fn get(&mut self, path: &Path, edition: Edition) -> Result<Option<usize>, Error> {
		let path = super::normalize(path);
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

/// Where a module's children are found: `mod x;` under `children`, and a `#[path]` relative to
/// `children` inside an inline module, else to `file_dir`, its file's folder.
struct Place {
	module: usize,
	children: PathBuf,
	file_dir: PathBuf,
	inline: bool,
}

/// `target`'s module tree, its crate root first; None when its root file isn't there.
fn modules(files: &mut Files, target: &Target) -> Result<Option<Vec<Module>>, Error> {
	let edition = target.edition();
	let Some(root) = files.get(target.src_path(), edition)? else {
		return Ok(None);
	};
	let (cfg, test_only) = cfg_of(files.list[root].tree().attrs());
	let dir = parent_dir(files.list[root].path());
	let mut modules = vec![Module::new(
		Vec::new(),
		root,
		None,
		None,
		None,
		true,
		cfg,
		test_only,
	)];
	let mut pending = vec![Place {
		module: 0,
		children: dir.clone(),
		file_dir: dir,
		inline: false,
	}];
	while let Some(place) = pending.pop() {
		let parent = modules[place.module].clone();
		for item in parent.items(&files.list[parent.file()]) {
			let ast::Item::Module(declared) = item else {
				continue;
			};
			let Some(name) = declared
				.name()
				.map(|name| name.text().trim_start_matches("r#").to_owned())
			else {
				continue;
			};
			let outer: Vec<ast::Attr> = declared.attrs().collect();
			let (mut cfg, mut test_only) = cfg_of(outer.iter().cloned());
			test_only |= parent.is_test_only();
			let public = matches!(
				declared.visibility().map(|visibility| visibility.kind()),
				Some(ast::VisibilityKind::Pub)
			);
			let mut path = parent.path().to_vec();
			path.push(name.clone());
			let declaration = Some((parent.file(), declared.syntax().text_range()));
			let index = modules.len();
			if let Some(list) = declared.item_list() {
				modules.push(Module::new(
					path,
					parent.file(),
					Some(list.syntax().text_range()),
					declaration,
					Some(place.module),
					public,
					cfg,
					test_only,
				));
				modules[place.module].add_child(index);
				pending.push(Place {
					module: index,
					children: place.children.join(&name),
					file_dir: place.file_dir.clone(),
					inline: true,
				});
				continue;
			}
			let (candidates, loaded_by_path) = match path_attribute(&outer) {
				Some(relative) => {
					let base = if place.inline {
						&place.children
					} else {
						&place.file_dir
					};
					(vec![base.join(relative)], true)
				}
				None => (
					vec![
						place.children.join(format!("{name}.rs")),
						place.children.join(&name).join("mod.rs"),
					],
					false,
				),
			};
			let Some(found) = candidates.into_iter().find(|candidate| candidate.is_file()) else {
				continue;
			};
			let Some(file) = files.get(&found, edition)? else {
				continue;
			};
			// A `#[path]` back to a file on the way down would never end.
			if ancestors(&modules, place.module).any(|module| modules[module].file() == file) {
				continue;
			}
			let (inner_cfg, inner_test) = cfg_of(files.list[file].tree().attrs());
			cfg.extend(inner_cfg);
			test_only |= inner_test;
			let file_dir = parent_dir(files.list[file].path());
			let mod_rs = loaded_by_path || found.file_name().is_some_and(|name| name == "mod.rs");
			let children = if mod_rs {
				file_dir.clone()
			} else {
				file_dir.join(&name)
			};
			modules.push(Module::new(
				path,
				file,
				None,
				declaration,
				Some(place.module),
				public,
				cfg,
				test_only,
			));
			modules[place.module].add_child(index);
			pending.push(Place {
				module: index,
				children,
				file_dir,
				inline: false,
			});
		}
	}
	Ok(Some(modules))
}

/// `module` and the modules above it, up to the crate root.
fn ancestors(modules: &[Module], module: usize) -> impl Iterator<Item = usize> + '_ {
	std::iter::successors(Some(module), |&index| modules[index].parent())
}

fn parent_dir(path: &Path) -> PathBuf {
	path.parent().unwrap_or(Path::new("")).to_path_buf()
}

/// The `cfg` predicates among `attrs`, as written, and whether one makes it test-only.
fn cfg_of(attrs: impl Iterator<Item = ast::Attr>) -> (Vec<String>, bool) {
	let mut cfg = Vec::new();
	let mut test_only = false;
	for attr in attrs {
		if let Some(ast::Meta::CfgMeta(meta)) = attr.meta() {
			let text = meta.syntax().to_string();
			test_only |= is_test_only(&text);
			cfg.push(text);
		}
	}
	(cfg, test_only)
}

/// Whether `cfg` holds only when testing: `cfg(test)`, or `cfg(all(…))` with `test` among its
/// predicates. `cfg(any(test, …))` doesn't.
pub(crate) fn is_test_only(cfg: &str) -> bool {
	let cfg: String = cfg.split_whitespace().collect();
	let Some(predicate) = cfg
		.strip_prefix("cfg(")
		.and_then(|rest| rest.strip_suffix(')'))
	else {
		return false;
	};
	if predicate == "test" {
		return true;
	}
	let Some(all) = predicate
		.strip_prefix("all(")
		.and_then(|rest| rest.strip_suffix(')'))
	else {
		return false;
	};
	let mut depth = 0;
	let mut start = 0;
	let mut parts = Vec::new();
	for (at, character) in all.char_indices() {
		match character {
			'(' => depth += 1,
			')' => depth -= 1,
			',' if depth == 0 => {
				parts.push(&all[start..at]);
				start = at + 1;
			}
			_ => {}
		}
	}
	parts.push(&all[start..]);
	parts.contains(&"test")
}

/// The file a `#[path = "…"]` among `attrs` names, if there's one.
fn path_attribute(attrs: &[ast::Attr]) -> Option<String> {
	attrs.iter().find_map(|attr| {
		let ast::Meta::KeyValueMeta(meta) = attr.meta()? else {
			return None;
		};
		if meta.path()?.syntax().text() != "path" {
			return None;
		}
		let ast::Expr::Literal(literal) = meta.expr()? else {
			return None;
		};
		let text = literal.syntax().to_string();
		Some(text.trim_matches('"').to_owned())
	})
}

#[cfg(test)]
mod tests {
	use std::{
		fs,
		path::{Path, PathBuf},
	};

	use super::is_test_only;
	use crate::Workspace;

	/// A folder of its own in the temporary directory, removed when it's dropped.
	struct Scratch(PathBuf);

	impl Scratch {
		fn new(name: &str) -> Self {
			let dir = std::env::temp_dir().join(format!("opinionate-{name}-{}", std::process::id()));
			let _ = fs::remove_dir_all(&dir);
			fs::create_dir_all(&dir).unwrap();
			Self(dir.canonicalize().unwrap())
		}

		fn write(&self, path: &str, text: &str) {
			let path = self.0.join(path);
			fs::create_dir_all(path.parent().unwrap()).unwrap();
			fs::write(path, text).unwrap();
		}
	}

	impl Drop for Scratch {
		fn drop(&mut self) {
			let _ = fs::remove_dir_all(&self.0);
		}
	}

	#[test]
	fn finds_modules_where_rustc_does() {
		let scratch = Scratch::new("modules");
		scratch.write(
			"Cargo.toml",
			"[package]\nname = \"m\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
		);
		scratch.write(
			"src/lib.rs",
			r#"
mod a;
mod b;
mod inline {
	mod deep;
	#[path = "elsewhere.rs"]
	mod moved;
}
#[path = "other/place.rs"]
mod placed;
#[cfg(test)]
mod tests;
#[cfg(all(unix, test))]
mod unix_tests;
#[cfg(any(test, unix))]
mod either;
mod missing;
"#,
		);
		// `a.rs` isn't a mod-rs file, so its children are in `a/`; `b/mod.rs` is, so they're beside
		// it; and so is a file a `#[path]` loads.
		scratch.write("src/a.rs", "mod child;\n");
		scratch.write("src/a/child.rs", "#![cfg(unix)]\n");
		scratch.write("src/b/mod.rs", "mod child;\n");
		scratch.write("src/b/child.rs", "");
		scratch.write("src/inline/deep.rs", "");
		scratch.write("src/inline/elsewhere.rs", "");
		scratch.write("src/other/place.rs", "mod sub;\n");
		scratch.write("src/other/sub.rs", "");
		scratch.write("src/tests.rs", "mod helper;\n");
		scratch.write("src/tests/helper.rs", "");
		scratch.write("src/unix_tests.rs", "");
		scratch.write("src/either.rs", "");
		// The binary shares `a` and its child with the library: each file is read once.
		scratch.write("src/main.rs", "mod a;\n\nfn main() {}\n");

		let workspace = Workspace::load(Some(&scratch.0.join("Cargo.toml"))).unwrap();
		let tree = workspace.sources().unwrap();
		let modules = |library: bool| {
			let source = tree
				.crates()
				.iter()
				.find(|source| source.target().is_library() == library)
				.unwrap();
			let mut found: Vec<(String, String, bool, Vec<String>, bool)> = source
				.modules()
				.iter()
				.map(|module| {
					let file = tree.file_of(module).path();
					(
						module.display_path(),
						file.strip_prefix(&scratch.0).unwrap().display().to_string(),
						module.is_inline(),
						module.cfg().to_vec(),
						module.is_test_only(),
					)
				})
				.collect();
			found.sort();
			found
		};
		let row = |path: &str, file: &str, inline: bool, cfg: &[&str], test_only: bool| {
			(
				path.to_owned(),
				file.to_owned(),
				inline,
				cfg.iter().map(|cfg| (*cfg).to_owned()).collect::<Vec<_>>(),
				test_only,
			)
		};
		assert_eq!(
			modules(true),
			[
				row("crate", "src/lib.rs", false, &[], false),
				row("crate::a", "src/a.rs", false, &[], false),
				row(
					"crate::a::child",
					"src/a/child.rs",
					false,
					&["cfg(unix)"],
					false
				),
				row("crate::b", "src/b/mod.rs", false, &[], false),
				row("crate::b::child", "src/b/child.rs", false, &[], false),
				row(
					"crate::either",
					"src/either.rs",
					false,
					&["cfg(any(test, unix))"],
					false
				),
				row("crate::inline", "src/lib.rs", true, &[], false),
				row(
					"crate::inline::deep",
					"src/inline/deep.rs",
					false,
					&[],
					false
				),
				row(
					"crate::inline::moved",
					"src/inline/elsewhere.rs",
					false,
					&[],
					false
				),
				row("crate::placed", "src/other/place.rs", false, &[], false),
				row("crate::placed::sub", "src/other/sub.rs", false, &[], false),
				row("crate::tests", "src/tests.rs", false, &["cfg(test)"], true),
				row(
					"crate::tests::helper",
					"src/tests/helper.rs",
					false,
					&[],
					true
				),
				row(
					"crate::unix_tests",
					"src/unix_tests.rs",
					false,
					&["cfg(all(unix, test))"],
					true
				),
			]
		);
		assert_eq!(
			modules(false),
			[
				row("crate", "src/main.rs", false, &[], false),
				row("crate::a", "src/a.rs", false, &[], false),
				row(
					"crate::a::child",
					"src/a/child.rs",
					false,
					&["cfg(unix)"],
					false
				),
			]
		);
		assert_eq!(tree.files().len(), 14);
		assert!(
			tree
				.files()
				.iter()
				.all(|file| file.path().starts_with(Path::new(&scratch.0)))
		);
	}

	#[test]
	fn tells_test_only_cfg_apart() {
		assert!(is_test_only("cfg(test)"));
		assert!(is_test_only("cfg(all(test, unix))"));
		assert!(is_test_only("cfg(all(unix,test))"));
		assert!(!is_test_only("cfg(any(test,unix))"));
		assert!(!is_test_only("cfg(unix)"));
		assert!(!is_test_only("cfg(all(not(test),unix))"));
	}
}
