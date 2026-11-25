//! Reading and building the TOML the house rules look at.

use std::{
	ops::Range,
	path::{Component, Path, PathBuf},
};

use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, TableLike, Value};

/// The tables of dependencies a manifest can have, by key.
const DEPENDENCY_KINDS: &[&str] = &[
	"dependencies",
	"dev-dependencies",
	"dev_dependencies",
	"build-dependencies",
	"build_dependencies",
];

/// The table-like item at `path` under `table`.
pub(crate) fn table_at<'a>(table: &'a Table, path: &[&str]) -> Option<&'a dyn TableLike> {
	let mut current: &dyn TableLike = table;
	for key in path {
		current = current.get(key)?.as_table_like()?;
	}
	Some(current)
}

/// The table-like item at `path` in `document`, for editing.
pub(crate) fn table_at_mut<'a>(
	document: &'a mut DocumentMut,
	path: &[String],
) -> Option<&'a mut dyn TableLike> {
	let mut current: &mut dyn TableLike = document.as_table_mut();
	for key in path {
		current = current.get_mut(key)?.as_table_like_mut()?;
	}
	Some(current)
}

/// The paths of every dependency table in a manifest: `[dependencies]` and the other kinds, and
/// each of them under `[target.<cfg>]`.
pub(crate) fn dependency_tables(manifest: &Table) -> Vec<Vec<String>> {
	let mut paths = Vec::new();
	for kind in DEPENDENCY_KINDS {
		if manifest.get(kind).is_some_and(Item::is_table_like) {
			paths.push(vec![(*kind).to_owned()]);
		}
	}
	if let Some(targets) = manifest.get("target").and_then(Item::as_table_like) {
		for (target, item) in targets.iter() {
			let Some(target_table) = item.as_table_like() else {
				continue;
			};
			for kind in DEPENDENCY_KINDS {
				if target_table.get(kind).is_some_and(Item::is_table_like) {
					paths.push(vec!["target".into(), target.to_owned(), (*kind).to_owned()]);
				}
			}
		}
	}
	paths
}

/// Whether `item` inherits from the workspace: `x.workspace = true`, or `x = { workspace = true, … }`.
pub(crate) fn inherits(item: &Item) -> bool {
	item
		.as_table_like()
		.and_then(|table| table.get("workspace"))
		.and_then(Item::as_bool)
		== Some(true)
}

/// The item that inherits from the workspace, with `features` and `optional` where given:
/// `x.workspace = true` when there's nothing else, else `x = { workspace = true, … }`.
pub(crate) fn inherited(features: &[String], optional: bool) -> Item {
	let mut table = InlineTable::new();
	table.insert("workspace", true.into());
	if !features.is_empty() {
		table.insert("features", Value::Array(features.iter().collect::<Array>()));
	}
	if optional {
		table.insert("optional", true.into());
	}
	if table.len() == 1 {
		table.set_dotted(true);
	}
	Item::Value(Value::InlineTable(table))
}

/// Put `item` under `key` in `table`. An existing entry keeps the comments above it and after it;
/// only the value changes.
pub(crate) fn replace(table: &mut dyn TableLike, key: &str, mut item: Item) {
	let Some((mut key, existing)) = table.get_key_value_mut(key) else {
		table.insert(key, item);
		return;
	};
	let value_decor = existing.as_value().map(|value| value.decor().clone());
	match &mut item {
		// A dotted `x.workspace = true` renders the comments above it from its inner key, and the
		// comment after it from its inner value, so the old entry's comments go there.
		Item::Value(Value::InlineTable(inline)) if inline.is_dotted() => {
			let leaf = key.leaf_decor().clone();
			key.leaf_decor_mut().clear();
			if let Some((mut inner_key, inner_value)) = inline.get_key_value_mut("workspace") {
				*inner_key.leaf_decor_mut() = leaf;
				if let (Some(decor), Some(value)) = (value_decor, inner_value.as_value_mut()) {
					*value.decor_mut() = decor;
				}
			}
		}
		Item::Value(value) => {
			if let Some(decor) = value_decor {
				*value.decor_mut() = decor;
			}
		}
		_ => {}
	}
	*existing = item;
}

/// An empty standard table, set off from what's before it by a blank line.
pub(crate) fn new_table() -> Table {
	let mut table = Table::new();
	table.decor_mut().set_prefix("\n");
	table
}

/// The position after `table` and every table under it, for a new table that should follow them.
pub(crate) fn position_after(table: &Table) -> Option<isize> {
	let mut last = table.position();
	for (_, item) in table.iter() {
		if let Some(child) = item.as_table()
			&& let Some(position) = position_after(child)
		{
			last = Some(last.map_or(position, |last| last.max(position)));
		}
	}
	last
}

/// The span of a whole `key = value` entry in `table`: from the key to the end of the value.
pub(crate) fn entry_span(table: &dyn TableLike, key: &str) -> Option<Range<usize>> {
	let (key, item) = table.get_key_value(key)?;
	let start = key.span()?.start;
	let end = item.span().map_or(key.span()?.end, |span| span.end);
	Some(start..end.max(start))
}

/// Whether two items hold the same TOML value, whatever their formatting.
pub(crate) fn same_item(a: &Item, b: &Item) -> bool {
	match (a.as_value(), b.as_value()) {
		(Some(a), Some(b)) => same_value(a, b),
		_ => match (a.as_table_like(), b.as_table_like()) {
			(Some(a), Some(b)) => same_table(a, b),
			_ => false,
		},
	}
}

fn same_value(a: &Value, b: &Value) -> bool {
	match (a, b) {
		(Value::String(a), Value::String(b)) => a.value() == b.value(),
		(Value::Integer(a), Value::Integer(b)) => a.value() == b.value(),
		(Value::Float(a), Value::Float(b)) => a.value() == b.value(),
		(Value::Boolean(a), Value::Boolean(b)) => a.value() == b.value(),
		(Value::Datetime(a), Value::Datetime(b)) => a.value() == b.value(),
		(Value::Array(a), Value::Array(b)) => {
			a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| same_value(a, b))
		}
		(Value::InlineTable(a), Value::InlineTable(b)) => same_table(a, b),
		_ => false,
	}
}

fn same_table(a: &dyn TableLike, b: &dyn TableLike) -> bool {
	a.len() == b.len()
		&& a
			.iter()
			.all(|(key, item)| b.get(key).is_some_and(|other| same_item(item, other)))
}

/// An item's value as TOML, without its formatting, for showing in a message.
pub(crate) fn show(item: &Item) -> String {
	match item.as_value() {
		Some(value) => {
			let mut value = value.clone();
			value.decor_mut().clear();
			value.to_string()
		}
		None => item.to_string().trim().to_owned(),
	}
}

/// Whether a table's keys are in sorted order, so a new key should be sorted in too.
pub(crate) fn sorted(table: &dyn TableLike) -> bool {
	let keys: Vec<&str> = table.iter().map(|(key, _)| key).collect();
	keys.windows(2).all(|pair| pair[0] <= pair[1])
}

/// `path` relative to `base`, both absolute and normalized, as a manifest writes a path (with `/`).
pub(crate) fn relative(path: &Path, base: &Path) -> String {
	let path: Vec<Component> = path.components().collect();
	let base: Vec<Component> = base.components().collect();
	let common = path.iter().zip(&base).take_while(|(a, b)| a == b).count();
	let mut parts: Vec<String> = base[common..].iter().map(|_| "..".to_owned()).collect();
	parts.extend(
		path[common..]
			.iter()
			.map(|component| component.as_os_str().to_string_lossy().into_owned()),
	);
	if parts.is_empty() {
		".".to_owned()
	} else {
		parts.join("/")
	}
}

/// `path` with `.` dropped and each `..` taking off the part before it, without touching the
/// filesystem.
pub(crate) fn normalize(path: &Path) -> PathBuf {
	let mut normal = PathBuf::new();
	for component in path.components() {
		match component {
			Component::CurDir => {}
			Component::ParentDir => {
				if !normal.pop() {
					normal.push("..");
				}
			}
			other => normal.push(other),
		}
	}
	normal
}

#[cfg(test)]
mod tests {
	use std::path::Path;

	use toml_edit::{DocumentMut, Item};

	use super::{inherited, new_table, position_after, relative, replace, same_item};

	#[test]
	fn relative_walks_up_and_down() {
		assert_eq!(
			relative(Path::new("/w/crates/a"), Path::new("/w")),
			"crates/a"
		);
		assert_eq!(relative(Path::new("/x/a"), Path::new("/w/b")), "../../x/a");
		assert_eq!(relative(Path::new("/w"), Path::new("/w")), ".");
	}

	#[test]
	fn same_item_ignores_formatting() {
		let a: DocumentMut = "x = { version = \"1\" , features = [\"a\"] }"
			.parse()
			.unwrap();
		let b: DocumentMut = "x = {features=['a'],version='1'}".parse().unwrap();
		assert!(same_item(&a["x"], &b["x"]));
		let c: DocumentMut = "x = { version = \"2\", features = [\"a\"] }"
			.parse()
			.unwrap();
		assert!(!same_item(&a["x"], &c["x"]));
	}

	#[test]
	fn replace_keeps_comments() {
		let mut document: DocumentMut = "[d]\n# why\nx = \"7\" # pinned\ny = 1\n".parse().unwrap();
		replace(
			document["d"].as_table_like_mut().unwrap(),
			"x",
			inherited(&[], false),
		);
		assert_eq!(
			document.to_string(),
			"[d]\n# why\nx.workspace = true # pinned\ny = 1\n"
		);
		replace(
			document["d"].as_table_like_mut().unwrap(),
			"y",
			inherited(&["f".into()], false),
		);
		assert_eq!(
			document.to_string(),
			"[d]\n# why\nx.workspace = true # pinned\ny = { workspace = true, features = [\"f\"] }\n"
		);
	}

	#[test]
	fn new_table_follows_the_one_it_is_placed_after() {
		let mut document: DocumentMut =
			"[package]\nname = \"a\"\n\n[package.metadata.x]\ny = 1\n\n[dependencies]\nz = \"1\"\n"
				.parse()
				.unwrap();
		let mut lints = new_table();
		lints.set_position(position_after(document["package"].as_table().unwrap()));
		lints["workspace"] = toml_edit::value(true);
		document.insert("lints", Item::Table(lints));
		assert_eq!(
			document.to_string(),
			"[package]\nname = \"a\"\n\n[package.metadata.x]\ny = 1\n\n[lints]\nworkspace = true\n\n[dependencies]\nz = \"1\"\n"
		);
	}

	#[test]
	fn inherited_is_dotted_when_bare() {
		let mut document = DocumentMut::new();
		document["a"] = inherited(&[], false);
		document["b"] = inherited(&["x".into()], true);
		assert_eq!(
			document.to_string(),
			"a.workspace = true\nb = { workspace = true, features = [\"x\"], optional = true }\n"
		);
	}
}
