use std::{
	collections::{BTreeMap, BTreeSet},
	path::{Path, PathBuf},
};

use toml_edit::{InlineTable, Item, Value};

use crate::{normalize, relative, show};

/// What a dependency entry asks cargo for, in a form two entries can be compared in: where the
/// crate comes from, its default features, and the features and optionality a member adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DependencySpec {
	/// The source keys (`version`, `path`, `git`, `rev`, `package`, …) and their values, with a
	/// path resolved to an absolute, normalized one.
	source: BTreeMap<String, String>,
	default_features: bool,
	features: Vec<String>,
	optional: bool,
}

impl DependencySpec {
	/// The spec in `item`, an entry in a manifest whose folder is `dir`; None if it isn't a
	/// dependency entry cargo would accept.
	pub(crate) fn parse(item: &Item, dir: &Path) -> Option<Self> {
		let mut spec = Self {
			source: BTreeMap::new(),
			default_features: true,
			features: Vec::new(),
			optional: false,
		};
		if let Some(value) = item.as_value().filter(|value| value.is_str()) {
			spec.source.insert("version".into(), canonical(value));
			return Some(spec);
		}
		for (key, value) in item.as_table_like()?.iter() {
			match key {
				"workspace" => {}
				"features" => {
					spec.features = value
						.as_array()?
						.iter()
						.map(|feature| feature.as_str().map(str::to_owned))
						.collect::<Option<_>>()?;
				}
				"optional" => spec.optional = value.as_bool()?,
				"default-features" | "default_features" => spec.default_features = value.as_bool()?,
				"path" => {
					let path = normalize(&dir.join(value.as_str()?));
					spec
						.source
						.insert("path".into(), path.to_string_lossy().into_owned());
				}
				other => {
					spec.source.insert(
						other.to_owned(),
						value.as_value().map_or_else(|| show(value), canonical),
					);
				}
			}
		}
		Some(spec)
	}

	/// The path the entry points at, if it's a path dependency.
	pub(crate) fn path(&self) -> Option<PathBuf> {
		self.source.get("path").map(PathBuf::from)
	}

	pub(crate) fn features(&self) -> &[String] {
		&self.features
	}

	pub(crate) fn optional(&self) -> bool {
		self.optional
	}

	/// Whether this member entry asks for exactly what inheriting `workspace` (an entry in
	/// `[workspace.dependencies]`) would give it, once its own features are added.
	pub(crate) fn served_by(&self, workspace: &Self) -> bool {
		let features: BTreeSet<&String> = self.features.iter().collect();
		self.source == workspace.source
			&& self.default_features == workspace.default_features
			&& workspace
				.features
				.iter()
				.all(|feature| features.contains(feature))
	}

	/// The features this member entry adds to what `workspace` already enables.
	pub(crate) fn extra_features(&self, workspace: &Self) -> Vec<String> {
		self
			.features
			.iter()
			.filter(|feature| !workspace.features.contains(feature))
			.cloned()
			.collect()
	}

	/// What differs between this member entry and `workspace`, for a note.
	pub(crate) fn differences(&self, workspace: &Self) -> Vec<String> {
		let mut differences = Vec::new();
		let keys: BTreeSet<&String> = self.source.keys().chain(workspace.source.keys()).collect();
		for key in keys {
			match (self.source.get(key), workspace.source.get(key)) {
				(a, b) if a == b => {}
				(Some(a), Some(b)) => {
					differences.push(format!("`{key}` is {a} here, but {b} in the workspace"));
				}
				(Some(a), None) => {
					differences.push(format!("`{key}` is {a} here, and unset in the workspace"));
				}
				(None, Some(b)) => {
					differences.push(format!("`{key}` is unset here, but {b} in the workspace"));
				}
				(None, None) => {}
			}
		}
		if self.default_features != workspace.default_features {
			differences.push(format!(
				"`default-features` is {} here, but {} in the workspace",
				self.default_features, workspace.default_features
			));
		}
		let missing: Vec<&String> = workspace
			.features
			.iter()
			.filter(|feature| !self.features.contains(feature))
			.collect();
		if !missing.is_empty() {
			differences.push(format!(
				"the workspace also enables {}",
				missing
					.iter()
					.map(|feature| format!("`{feature}`"))
					.collect::<Vec<_>>()
					.join(", ")
			));
		}
		differences
	}
}

/// `value` as TOML in one form whatever form it was written in, so that `'1.0'` and `"1.0"` compare
/// equal, and read the same in a message.
fn canonical(value: &Value) -> String {
	match value {
		Value::String(string) => Value::from(string.value().as_str()).to_string(),
		Value::Array(array) => format!(
			"[{}]",
			array.iter().map(canonical).collect::<Vec<_>>().join(", ")
		),
		other => {
			let mut other = other.clone();
			other.decor_mut().clear();
			other.to_string()
		}
	}
}

/// The `[workspace.dependencies]` entry for a member's dependency `item`, from a manifest in
/// `dir`, in a workspace whose root is `root`: the same source and default features, with a path
/// rewritten from the root. Features and `optional` stay with the member.
pub(crate) fn workspace_entry(item: &Item, dir: &Path, root: &Path) -> Option<Value> {
	if let Some(version) = item.as_str() {
		return Some(Value::from(version));
	}
	let mut entry = InlineTable::new();
	for (key, value) in item.as_table_like()?.iter() {
		match key {
			"features" | "optional" | "workspace" => {}
			"path" => {
				let path = normalize(&dir.join(value.as_str()?));
				entry.insert("path", relative(&path, root).into());
			}
			other => {
				let mut value = value.as_value()?.clone();
				value.decor_mut().clear();
				entry.insert(other, value);
			}
		}
	}
	if entry.len() == 1
		&& let Some(version) = entry.get("version").and_then(Value::as_str)
	{
		return Some(Value::from(version));
	}
	Some(Value::InlineTable(entry))
}

#[cfg(test)]
mod tests {
	use std::path::Path;

	use toml_edit::DocumentMut;

	use super::DependencySpec;

	fn spec(entry: &str) -> DependencySpec {
		let document: DocumentMut = format!("x = {entry}").parse().unwrap();
		DependencySpec::parse(&document["x"], Path::new("/w")).unwrap()
	}

	#[test]
	fn a_version_string_is_the_same_spec_as_a_version_table() {
		assert!(spec("{ version = \"1.0\", optional = true }").served_by(&spec("\"1.0\"")));
		assert!(spec("\"1.0\"").served_by(&spec("{ version = \"1.0\" }")));
	}

	#[test]
	fn a_different_version_is_not_served() {
		let member = spec("{ version = \"1.1\" }");
		let workspace = spec("\"1.0\"");
		assert!(!member.served_by(&workspace));
		assert_eq!(
			member.differences(&workspace),
			["`version` is \"1.1\" here, but \"1.0\" in the workspace"]
		);
	}
}
