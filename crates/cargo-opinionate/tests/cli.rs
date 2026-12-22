//! `cargo opinionate`, run end to end on fixture workspaces.
//!
//! Each fixture in `tests/fixtures/<case>/in` is copied to a temporary folder and checked and fixed
//! there. The expected results sit beside it: `check.stderr`; `fix.stderr` and the TOML and Rust
//! files after `fix` in `safe/`; and `fix-unsafe.stderr` and the files after `fix --unsafe-fixes` in
//! `unsafe/`.
//! Run with `SNAPSHOTS=overwrite` to update them, and review the diff.

use std::{
	fs,
	path::{Path, PathBuf},
	process::Command as StdCommand,
};

use snapbox::{Assert, Data, Redactions, cmd::Command, dir::DirRoot, str};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

fn assert() -> Assert {
	Assert::new().action_env(snapbox::assert::DEFAULT_ACTION_ENV)
}

/// A temporary copy of fixture `case`.
fn workspace(case: &str) -> DirRoot {
	let template = Path::new(FIXTURES).join(case).join("in");
	DirRoot::mutable_temp()
		.unwrap()
		.with_template(&template)
		.unwrap()
}

fn root(dir: &DirRoot) -> &Path {
	dir.path().unwrap()
}

/// `cargo opinionate <args>` in `dir`, without the machine's git config, with `dir` shown as
/// `[ROOT]` in what's compared.
fn opinionate(dir: &Path, args: &[&str]) -> Command {
	let mut redactions = Redactions::new();
	redactions.insert("[ROOT]", dir.to_path_buf()).unwrap();
	if let Ok(canonical) = dir.canonicalize() {
		redactions.insert("[ROOT]", canonical).unwrap();
	}
	Command::new(snapbox::cargo_bin!("cargo-opinionate"))
		.with_assert(assert().redact_with(redactions))
		.arg("opinionate")
		.args(args)
		.current_dir(dir)
		.env("NO_COLOR", "1")
		.env("GIT_CONFIG_NOSYSTEM", "1")
		.env("GIT_CONFIG_GLOBAL", empty_git_config())
}

fn empty_git_config() -> &'static Path {
	Path::new(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/tests/fixtures/empty.gitconfig"
	))
}

fn expected(case: &str, name: &str) -> Data {
	Data::read_from(&Path::new(FIXTURES).join(case).join(name), None)
}

/// Compare every TOML and Rust file in `dir` with its snapshot in `<case>/<snapshot>/`, and check
/// the snapshot has no file that `dir` doesn't.
fn assert_files(case: &str, snapshot: &str, dir: &Path) {
	let files: Vec<PathBuf> = compared_files(dir)
		.into_iter()
		.map(|file| file.strip_prefix(dir).unwrap().to_path_buf())
		.collect();
	for relative in &files {
		assert().eq(
			fs::read_to_string(dir.join(relative)).unwrap(),
			expected(case, &format!("{snapshot}/{}", relative.display())),
		);
	}
	let snapshots = Path::new(FIXTURES).join(case).join(snapshot);
	for file in compared_files(&snapshots) {
		let relative = file.strip_prefix(&snapshots).unwrap();
		assert!(
			files.iter().any(|left| left == relative),
			"{case}/{snapshot}/{} has no matching file after the fix",
			relative.display()
		);
	}
}

/// The TOML and Rust files under `dir`, outside `target`.
fn compared_files(dir: &Path) -> Vec<PathBuf> {
	let mut files = Vec::new();
	let Ok(entries) = fs::read_dir(dir) else {
		return files;
	};
	for entry in entries {
		let path = entry.unwrap().path();
		if path.is_dir() {
			if path.file_name().is_some_and(|name| name != "target") {
				files.extend(compared_files(&path));
			}
		} else if path
			.extension()
			.is_some_and(|extension| extension == "toml" || extension == "rs")
		{
			files.push(path);
		}
	}
	files.sort();
	files
}

/// Check fixture `case`, fix a copy safely and another with unsafe fixes too, and compare each
/// result with its snapshots.
fn rule_case(case: &str) {
	let dir = workspace(case);
	opinionate(root(&dir), &["check"])
		.assert()
		.success()
		.stderr_eq(expected(case, "check.stderr"));
	opinionate(root(&dir), &["fix", "--allow-no-vcs"])
		.assert()
		.success()
		.stderr_eq(expected(case, "fix.stderr"));
	assert_files(case, "safe", root(&dir));

	let dir = workspace(case);
	opinionate(root(&dir), &["fix", "--allow-no-vcs", "--unsafe-fixes"])
		.assert()
		.success()
		.stderr_eq(expected(case, "fix-unsafe.stderr"));
	assert_files(case, "unsafe", root(&dir));
}

/// Check fixture `case`, whose rules offer no fix, and compare what it reports with its snapshot.
fn report_case(case: &str) {
	let dir = workspace(case);
	opinionate(root(&dir), &["check"])
		.assert()
		.success()
		.stderr_eq(expected(case, "check.stderr"));
}

#[test]
fn a_clean_workspace_has_nothing_to_report() {
	let dir = workspace("clean");
	opinionate(root(&dir), &["check"])
		.assert()
		.success()
		.stdout_eq("")
		.stderr_eq("");
}

#[test]
fn inherit_workspace_package() {
	rule_case("inherit-workspace-package");
}

#[test]
fn workspace_lints() {
	rule_case("workspace-lints");
}

#[test]
fn workspace_dependencies() {
	rule_case("workspace-dependencies");
}

#[test]
fn versioned_internal_dependencies() {
	rule_case("versioned-internal-dependencies");
}

#[test]
fn required_clippy_lints() {
	rule_case("required-clippy-lints");
}

#[test]
fn inherit_workspace_package_paths() {
	rule_case("inherit-paths");
}

#[test]
fn prefixed_imports() {
	rule_case("prefixed-imports");
}

#[test]
fn grouped_imports() {
	rule_case("grouped-imports");
}

#[test]
fn parent_reexports() {
	rule_case("parent-reexports");
}

#[test]
fn reexported_paths() {
	rule_case("reexported-paths");
}

#[test]
fn foreign_reexports() {
	rule_case("foreign-reexports");
}

/// The fixes stay, unformatted, and a warning names each file rustfmt couldn't format.
#[test]
fn one_type_per_file() {
	report_case("one-type-per-file");
}

#[test]
fn ancillary_types() {
	report_case("ancillary-types");
}

#[test]
fn type_named_files() {
	report_case("type-named-files");
}

#[test]
fn wiring_only_mod_rs() {
	report_case("wiring-only-mod-rs");
}

#[test]
fn fix_warns_when_rustfmt_is_missing() {
	let case = "grouped-imports";
	let dir = workspace(case);
	opinionate(root(&dir), &["fix", "--allow-no-vcs"])
		.env("RUSTFMT", "/nonexistent/rustfmt")
		.assert()
		.success()
		.stderr_eq(expected(case, "fix-no-rustfmt.stderr"));
}

/// A source rule can't run without the source, so the check is incomplete: it fails as a config
/// error does.
#[test]
fn a_source_file_that_isnt_utf8_fails_the_check() {
	let dir = workspace("clean");
	fs::write(root(&dir).join("crates/a/src/lib.rs"), [0xff, 0xfe, b'\n']).unwrap();
	opinionate(root(&dir), &["check"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: [ROOT]/crates/a/src/lib.rs isn't UTF-8

"#]]);
}

#[test]
fn rules_lists_every_rule_with_its_level() {
	let dir = workspace("versioned-internal-dependencies");
	opinionate(root(&dir), &["rules"])
		.assert()
		.success()
		.stdout_eq(str![[r#"
house::inherit-workspace-package        warn   Members inherit each field [workspace.package] defines, instead of setting or omitting it.
house::workspace-lints                  warn   Members take the workspace's lints with `[lints] workspace = true`.
house::workspace-dependencies           allow (default warn)  Members take each dependency from [workspace.dependencies] with `dep.workspace = true`.
house::versioned-internal-dependencies  warn   A path dependency on a workspace member also states the member's version.
house::required-clippy-lints            warn   The workspace enables the clippy lints that check house conventions, and bans #[async_trait].
house::prefixed-imports                 warn   A `use` of something in the crate starts with `self::`, `super::` or `crate::`.
house::grouped-imports                  warn   The imports from one module are one `use`, not a `use` for each.
house::parent-reexports                 warn   A module re-exports the `pub` items of the private modules it declares, and the `pub(crate)` ones used outside them.
house::reexported-paths                 warn   A path reaches an item through its parent's re-export, not through the child declaring it.
house::foreign-reexports                warn   A module re-exports only its own items and what its own child modules declare or re-export.
house::one-type-per-file                warn   A type that needs a file of its own doesn't share one with another such type.
house::ancillary-types                  warn   A type without impls that only one type uses lives in that type's file.
house::type-named-files                 warn   A file holding a type that needs a file of its own is named after it.
house::wiring-only-mod-rs               warn   A mod.rs holds only `mod` and `use` wiring.

"#]]);
}

#[test]
fn a_rule_at_deny_fails_the_check() {
	let dir = workspace("inherit-workspace-package");
	fs::write(
		root(&dir).join("opinionate.toml"),
		"[rules]\n\"house::inherit-workspace-package\" = \"deny\"\n",
	)
	.unwrap();
	opinionate(root(&dir), &["check"])
		.assert()
		.code(1)
		.stderr_eq(expected("inherit-workspace-package", "deny.stderr"));
}

#[test]
fn a_rule_at_allow_does_not_run() {
	let dir = workspace("inherit-workspace-package");
	fs::write(
		root(&dir).join("opinionate.toml"),
		"[rules]\n\"house::inherit-workspace-package\" = \"allow\"\n",
	)
	.unwrap();
	opinionate(root(&dir), &["check"])
		.assert()
		.success()
		.stderr_eq("");
}

#[test]
fn an_exception_that_matches_nothing_is_reported() {
	let dir = workspace("clean");
	fs::write(
		root(&dir).join("opinionate.toml"),
		"[[exceptions]]\nrule = \"house::workspace-lints\"\npackage = \"a\"\nreason = \"Once needed its own lints.\"\n",
	)
	.unwrap();
	opinionate(root(&dir), &["check"])
		.assert()
		.success()
		.stderr_eq(str![[r#"
warning: the exception to `house::workspace-lints` for `a` matched nothing
 --> opinionate.toml:1:1
  |
1 | [[exceptions]]
  | ^^^^^^^^^^^^^^
  |
  = note: its reason: Once needed its own lints.
  = help: remove it if it's no longer needed


"#]]);
}

#[test]
fn config_mistakes_are_errors() {
	let cases = [
		(
			"[rules]\n\"house::no-such-rule\" = \"deny\"\n",
			str![[r#"
error: unknown rule `house::no-such-rule`: `cargo opinionate rules` lists the rules there are
 --> opinionate.toml:2:1
  |
2 | "house::no-such-rule" = "deny"
  | ^^^^^^^^^^^^^^^^^^^^^

"#]],
		),
		(
			"[rules]\n\"house::workspace-lints\" = \"loud\"\n",
			str![[r#"
error: `loud` isn't a level: use allow, warn or deny
 --> opinionate.toml:2:28
  |
2 | "house::workspace-lints" = "loud"
  |                            ^^^^^^

"#]],
		),
		(
			"[[exceptions]]\nrule = \"house::workspace-lints\"\npackage = \"a\"\n",
			str![[r#"
error: an exception needs a `reason` saying why it's deliberate
 --> opinionate.toml:1:1
  |
1 | [[exceptions]]
  | ^^^^^^^^^^^^^^

"#]],
		),
		(
			"[levels]\n",
			str![[r#"
error: unknown key `levels`: opinionate.toml has `rules` and `exceptions`
 --> opinionate.toml:1:2
  |
1 | [levels]
  |  ^^^^^^

"#]],
		),
	];
	for (config, expected) in cases {
		let dir = workspace("clean");
		fs::write(root(&dir).join("opinionate.toml"), config).unwrap();
		opinionate(root(&dir), &["check"])
			.assert()
			.code(2)
			.stderr_eq(expected);
	}
}

#[test]
fn json_output_is_rustc_diagnostics() {
	let dir = workspace("workspace-dependencies");
	let output = opinionate(root(&dir), &["check", "--message-format", "json"])
		.output()
		.unwrap();
	assert!(output.status.success());
	assert!(output.stderr.is_empty(), "JSON mode writes only JSON");
	let diagnostics: Vec<cargo_metadata::diagnostic::Diagnostic> = String::from_utf8(output.stdout)
		.unwrap()
		.lines()
		.map(|line| serde_json::from_str(line).unwrap())
		.collect();
	assert_eq!(diagnostics.len(), 5);
	for diagnostic in &diagnostics {
		let code = diagnostic.code.as_ref().unwrap();
		assert_eq!(code.code, "house::workspace-dependencies");
		assert!(Path::new(&diagnostic.spans[0].file_name).ends_with("crates/a/Cargo.toml"));
		let suggestion = diagnostic
			.children
			.iter()
			.flat_map(|child| &child.spans)
			.find(|span| span.suggested_replacement.is_some());
		assert!(suggestion.is_some(), "each finding here has a fix");
	}
}

/// Run git in `dir`, without the machine's config.
fn git(dir: &Path, args: &[&str]) {
	let status = StdCommand::new("git")
		.args([
			"-c",
			"user.name=Test",
			"-c",
			"user.email=test@example.com",
			"-c",
			"commit.gpgsign=false",
			"-c",
			"init.defaultBranch=main",
			"-c",
			"core.autocrlf=false",
		])
		.args(args)
		.current_dir(dir)
		.env("GIT_CONFIG_NOSYSTEM", "1")
		.env("GIT_CONFIG_GLOBAL", empty_git_config())
		.status()
		.unwrap();
	assert!(status.success(), "git {args:?} failed");
}

/// A copy of fixture `case`, committed to a new git repository.
fn committed(case: &str) -> DirRoot {
	let dir = workspace(case);
	git(root(&dir), &["init", "-q"]);
	git(root(&dir), &["add", "-A"]);
	git(root(&dir), &["commit", "-q", "-m", "fixture"]);
	dir
}

fn manifest_of_a(dir: &DirRoot) -> String {
	fs::read_to_string(root(dir).join("crates/a/Cargo.toml")).unwrap()
}

#[test]
fn fix_refuses_a_workspace_outside_version_control() {
	let dir = workspace("inherit-workspace-package");
	let before = manifest_of_a(&dir);
	opinionate(root(&dir), &["fix"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: no git repository holds the workspace at [ROOT]
 |
 = note: `fix` rewrites files, so it wants them in version control first; pass `--allow-no-vcs` to fix anyway

"#]]);
	assert_eq!(manifest_of_a(&dir), before);
}

#[test]
fn fix_writes_to_a_clean_work_tree() {
	let dir = committed("inherit-workspace-package");
	opinionate(root(&dir), &["fix"]).assert().success();
	assert!(manifest_of_a(&dir).contains("edition.workspace = true"));
}

#[test]
fn fix_refuses_a_work_tree_with_changes() {
	let dir = committed("inherit-workspace-package");
	fs::write(root(&dir).join("crates/b/src/lib.rs"), "// changed\n").unwrap();
	fs::write(root(&dir).join("notes.txt"), "new\n").unwrap();
	let before = manifest_of_a(&dir);
	opinionate(root(&dir), &["fix"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: the work tree has uncommitted changes
 |
 = note: `fix` rewrites files, so it wants the work tree clean first; commit or stash the changes, or pass `--allow-dirty` to fix anyway
 = note: changed:  M crates/b/src/lib.rs
 = note: changed: ?? notes.txt

"#]]);
	assert_eq!(manifest_of_a(&dir), before);
	opinionate(root(&dir), &["fix", "--allow-dirty"])
		.assert()
		.success();
	assert!(manifest_of_a(&dir).contains("edition.workspace = true"));
}

#[test]
fn rules_reports_a_workspace_that_fails_to_load() {
	let dir = workspace("clean");
	fs::write(
		root(&dir).join("Cargo.toml"),
		"[workspace]\nmembers = [\"missing\"]\nresolver = \"3\"\n",
	)
	.unwrap();
	opinionate(root(&dir), &["rules"])
		.assert()
		.code(2)
		.stdout_eq("")
		.stderr_eq(str![[r#"
error: couldn't load the workspace
...
"#]]);
}

#[test]
fn rules_outside_a_workspace_lists_the_defaults() {
	let dir = DirRoot::mutable_temp().unwrap();
	opinionate(root(&dir), &["rules"])
		.assert()
		.success()
		.stdout_eq(str![[r#"
house::inherit-workspace-package        warn   Members inherit each field [workspace.package] defines, instead of setting or omitting it.
...
"#]]);
}

/// A workspace in `top/outer` whose one member, `member`, is a git submodule: `sub`, or with
/// `nested`, `sub/inner`, a submodule of the submodule `sub`. All committed, and checked out as
/// `git submodule update --init --recursive` leaves them. Returns the workspace root and the
/// member's manifest.
fn workspace_in_submodule(top: &Path, nested: bool) -> (PathBuf, PathBuf) {
	let package = top.join("package-origin");
	fs::create_dir_all(package.join("src")).unwrap();
	fs::write(
		package.join("Cargo.toml"),
		"[package]\nname = \"member\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
	)
	.unwrap();
	fs::write(package.join("src/lib.rs"), "").unwrap();
	git(&package, &["init", "-q"]);
	git(&package, &["add", "-A"]);
	git(&package, &["commit", "-q", "-m", "member"]);
	let add = |dir: &Path, url: &str, path: &str| {
		git(
			dir,
			&[
				"-c",
				"protocol.file.allow=always",
				"submodule",
				"add",
				"-q",
				url,
				path,
			],
		);
	};
	let (origin, member) = if nested {
		let sub = top.join("sub-origin");
		fs::create_dir_all(&sub).unwrap();
		fs::write(sub.join("README"), "sub\n").unwrap();
		git(&sub, &["init", "-q"]);
		add(&sub, "../package-origin", "inner");
		git(&sub, &["add", "-A"]);
		git(&sub, &["commit", "-q", "-m", "sub"]);
		("../sub-origin", "sub/inner")
	} else {
		("../package-origin", "sub")
	};
	let outer = top.join("outer");
	fs::create_dir_all(&outer).unwrap();
	fs::write(
		outer.join("Cargo.toml"),
		format!(
			"[workspace]\nmembers = [\"{member}\"]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2024\"\n"
		),
	)
	.unwrap();
	git(&outer, &["init", "-q"]);
	add(&outer, origin, "sub");
	git(
		&outer,
		&[
			"-c",
			"protocol.file.allow=always",
			"submodule",
			"update",
			"-q",
			"--init",
			"--recursive",
		],
	);
	git(&outer, &["add", "-A"]);
	git(&outer, &["commit", "-q", "-m", "outer"]);
	let manifest = outer.join(member).join("Cargo.toml");
	(outer, manifest)
}

fn fixed(manifest: &Path) -> bool {
	fs::read_to_string(manifest)
		.unwrap()
		.contains("edition.workspace = true")
}

#[test]
fn fix_writes_to_a_member_in_a_clean_git_submodule() {
	for nested in [false, true] {
		let dir = DirRoot::mutable_temp().unwrap();
		let (outer, manifest) = workspace_in_submodule(root(&dir), nested);
		opinionate(&outer, &["fix"]).assert().success();
		assert!(fixed(&manifest), "nested: {nested}");
	}
}

#[test]
fn fix_refuses_a_member_in_a_dirty_git_submodule() {
	for nested in [false, true] {
		for (what, file) in [("modified", "src/lib.rs"), ("untracked", "notes.txt")] {
			let dir = DirRoot::mutable_temp().unwrap();
			let (outer, manifest) = workspace_in_submodule(root(&dir), nested);
			// The submodule's content shows as `sub` changed, however deep it is, as in git.
			fs::write(manifest.with_file_name(file), "// draft\n").unwrap();
			let before = fs::read_to_string(&manifest).unwrap();
			opinionate(&outer, &["fix"])
				.assert()
				.code(2)
				.stderr_eq(str![[r#"
error: the work tree has uncommitted changes
 |
 = note: `fix` rewrites files, so it wants the work tree clean first; commit or stash the changes, or pass `--allow-dirty` to fix anyway
 = note: changed:  M sub

"#]]);
			assert_eq!(
				fs::read_to_string(&manifest).unwrap(),
				before,
				"nested: {nested}, {what}"
			);
			opinionate(&outer, &["fix", "--allow-dirty"])
				.assert()
				.success();
			assert!(fixed(&manifest), "nested: {nested}, {what}");
		}
	}
}

#[test]
fn fix_honours_a_submodule_s_ignore_setting_as_git_status_does() {
	let dir = DirRoot::mutable_temp().unwrap();
	let (outer, manifest) = workspace_in_submodule(root(&dir), false);
	git(
		&outer,
		&[
			"config",
			"-f",
			".gitmodules",
			"submodule.sub.ignore",
			"dirty",
		],
	);
	git(&outer, &["commit", "-q", "-am", "ignore sub's content"]);
	// `git status` doesn't show this, so `fix` doesn't refuse it.
	fs::write(manifest.with_file_name("src/lib.rs"), "// draft\n").unwrap();
	opinionate(&outer, &["fix"]).assert().success();
	assert!(fixed(&manifest));
}

#[test]
fn fix_prints_git_s_warnings_about_gitmodules() {
	let dir = DirRoot::mutable_temp().unwrap();
	let (outer, manifest) = workspace_in_submodule(root(&dir), false);
	git(
		&outer,
		&[
			"config",
			"-f",
			".gitmodules",
			"submodule.sub.ignore",
			"bogus",
		],
	);
	git(&outer, &["commit", "-q", "-am", "a bad ignore"]);
	opinionate(&outer, &["fix"])
		.assert()
		.success()
		.stderr_eq(str![[r#"
warning: Invalid parameter 'bogus' for config option 'submodule.sub.ignore'
...
"#]]);
	assert!(fixed(&manifest));
}

#[test]
fn fix_refuses_a_member_in_a_repository_nested_in_a_submodule() {
	let dir = DirRoot::mutable_temp().unwrap();
	let (outer, _) = workspace_in_submodule(root(&dir), false);
	// `sub/nested` is a repository of its own, which `sub` ignores: not one of its submodules.
	let nested = outer.join("sub/nested");
	fs::create_dir_all(nested.join("src")).unwrap();
	fs::write(
		nested.join("Cargo.toml"),
		"[package]\nname = \"nested\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
	)
	.unwrap();
	fs::write(nested.join("src/lib.rs"), "").unwrap();
	git(&nested, &["init", "-q"]);
	let exclude = outer.join(".git/modules/sub/info/exclude");
	fs::create_dir_all(exclude.parent().unwrap()).unwrap();
	fs::write(&exclude, "/nested/\n").unwrap();
	fs::write(
		outer.join("Cargo.toml"),
		"[workspace]\nmembers = [\"sub\", \"sub/nested\"]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2024\"\n",
	)
	.unwrap();
	let before = fs::read_to_string(nested.join("Cargo.toml")).unwrap();
	opinionate(&outer, &["fix"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: part of the workspace is outside the git work tree `fix` checks
 |
 = note: `fix` wants every file it rewrites in a clean work tree first; pass `--allow-dirty` to fix anyway
 = note: in another repository: sub/nested

"#]]);
	assert_eq!(
		fs::read_to_string(nested.join("Cargo.toml")).unwrap(),
		before
	);
}

/// A workspace in `top/root`, committed, whose one member is at `member` (relative to `top`) with a
/// `package.workspace` pointing back at the root.
fn workspace_with_member_at(top: &Path, member: &str) -> PathBuf {
	let root = top.join("root");
	let member_dir = top.join(member);
	fs::create_dir_all(member_dir.join("src")).unwrap();
	fs::create_dir_all(&root).unwrap();
	let to_root = std::iter::repeat_n("..", Path::new(member).components().count())
		.chain(["root"])
		.collect::<Vec<_>>()
		.join("/");
	let to_member = std::iter::once("..")
		.chain([member])
		.collect::<Vec<_>>()
		.join("/");
	fs::write(
		member_dir.join("Cargo.toml"),
		format!(
			"[package]\nname = \"member\"\nversion = \"0.1.0\"\nedition = \"2024\"\nworkspace = \"{to_root}\"\n"
		),
	)
	.unwrap();
	fs::write(member_dir.join("src/lib.rs"), "").unwrap();
	fs::write(
		root.join("Cargo.toml"),
		format!(
			"[workspace]\nmembers = [\"{to_member}\"]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2024\"\n"
		),
	)
	.unwrap();
	git(&root, &["init", "-q"]);
	git(&root, &["add", "-A"]);
	git(&root, &["commit", "-q", "-m", "root"]);
	member_dir.join("Cargo.toml")
}

#[test]
fn fix_refuses_a_member_outside_the_work_tree() {
	let dir = DirRoot::mutable_temp().unwrap();
	let manifest = workspace_with_member_at(root(&dir), "elsewhere");
	let before = fs::read_to_string(&manifest).unwrap();
	opinionate(&root(&dir).join("root"), &["fix"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: part of the workspace is outside the git work tree `fix` checks
 |
 = note: `fix` wants every file it rewrites in a clean work tree first; pass `--allow-dirty` to fix anyway
 = note: outside: ../elsewhere

"#]]);
	assert_eq!(fs::read_to_string(&manifest).unwrap(), before);
	opinionate(&root(&dir).join("root"), &["fix", "--allow-dirty"])
		.assert()
		.success();
	assert!(
		fs::read_to_string(&manifest)
			.unwrap()
			.contains("edition.workspace = true")
	);
}

/// Copy the folder `from`, and everything in it, to `to`.
fn copy_tree(from: &Path, to: &Path) {
	fs::create_dir_all(to).unwrap();
	for entry in fs::read_dir(from).unwrap() {
		let path = entry.unwrap().path();
		let target = to.join(path.file_name().unwrap());
		if path.is_dir() {
			copy_tree(&path, &target);
		} else {
			fs::copy(&path, &target).unwrap();
		}
	}
}

/// A workspace in a folder its repository ignores (a copy under another project's `target/`, say)
/// is as good as outside version control: the repository's own changes don't stop `fix`, but
/// `--allow-no-vcs` is wanted, as with no repository at all.
#[test]
fn fix_treats_a_workspace_the_repository_ignores_as_outside_version_control() {
	let dir = DirRoot::mutable_temp().unwrap();
	let top = root(&dir);
	fs::write(top.join(".gitignore"), "/ignored/\n").unwrap();
	git(top, &["init", "-q"]);
	git(top, &["add", "-A"]);
	git(top, &["commit", "-q", "-m", "top"]);
	fs::write(top.join("notes.txt"), "uncommitted\n").unwrap();
	let workspace = top.join("ignored/ws");
	copy_tree(
		&Path::new(FIXTURES).join("inherit-workspace-package/in"),
		&workspace,
	);
	let manifest = workspace.join("crates/a/Cargo.toml");
	let before = fs::read_to_string(&manifest).unwrap();
	let args = ["fix", "--manifest-path", "ignored/ws/Cargo.toml"];
	opinionate(top, &args).assert().code(2).stderr_eq(str![[r#"
error: the git repository at [ROOT] ignores the workspace at [ROOT]/ignored/ws
 |
 = note: `fix` rewrites files, so it wants them in version control first; pass `--allow-no-vcs` to fix anyway

"#]]);
	assert_eq!(fs::read_to_string(&manifest).unwrap(), before);
	opinionate(top, &[&args[..], &["--allow-no-vcs"]].concat())
		.assert()
		.success();
	assert!(
		fs::read_to_string(&manifest)
			.unwrap()
			.contains("edition.workspace = true")
	);
}

#[test]
fn fix_refuses_a_member_the_repository_ignores() {
	let dir = DirRoot::mutable_temp().unwrap();
	let top = root(&dir);
	// The root is tracked; its member is in a folder it ignores.
	let manifest = workspace_with_member_at(top, "root/vendored");
	fs::write(top.join("root/.gitignore"), "/vendored/\n").unwrap();
	git(
		&top.join("root"),
		&["rm", "-r", "-q", "--cached", "vendored"],
	);
	git(&top.join("root"), &["add", "-A"]);
	git(
		&top.join("root"),
		&["commit", "-q", "-m", "ignore vendored"],
	);
	let before = fs::read_to_string(&manifest).unwrap();
	opinionate(&top.join("root"), &["fix"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: part of the workspace is outside the git work tree `fix` checks
 |
 = note: `fix` wants every file it rewrites in a clean work tree first; pass `--allow-dirty` to fix anyway
 = note: ignored by the repository: vendored

"#]]);
	assert_eq!(fs::read_to_string(&manifest).unwrap(), before);
}

#[test]
fn fix_refuses_a_member_in_a_nested_repository() {
	let dir = DirRoot::mutable_temp().unwrap();
	let top = root(&dir);
	// The member is in its own repository inside the root's work tree, which ignores it.
	let manifest = workspace_with_member_at(top, "root/nested");
	git(&top.join("root/nested"), &["init", "-q"]);
	fs::write(top.join("root/.gitignore"), "/nested/\n").unwrap();
	git(&top.join("root"), &["rm", "-r", "-q", "--cached", "nested"]);
	git(&top.join("root"), &["add", "-A"]);
	git(&top.join("root"), &["commit", "-q", "-m", "ignore nested"]);
	let before = fs::read_to_string(&manifest).unwrap();
	opinionate(&top.join("root"), &["fix"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: part of the workspace is outside the git work tree `fix` checks
 |
 = note: `fix` wants every file it rewrites in a clean work tree first; pass `--allow-dirty` to fix anyway
 = note: in another repository: nested

"#]]);
	assert_eq!(fs::read_to_string(&manifest).unwrap(), before);
}

#[test]
fn fix_refuses_a_bad_diff_ignore_submodules_as_git_status_does() {
	let dir = committed("inherit-workspace-package");
	git(root(&dir), &["config", "diff.ignoreSubmodules", "bogus"]);
	let before = manifest_of_a(&dir);
	opinionate(root(&dir), &["fix"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: couldn't read the git status of the work tree
 |
 = note: git status failed ([..]): fatal: bad --ignore-submodules argument: bogus
 = note: pass `--allow-dirty` to fix anyway

"#]]);
	assert_eq!(manifest_of_a(&dir), before);
	opinionate(root(&dir), &["fix", "--allow-dirty"])
		.assert()
		.success();
	assert!(manifest_of_a(&dir).contains("edition.workspace = true"));
}

#[test]
fn fix_supports_sparse_indexes_and_refuses_dirty_sparse_checkouts() {
	for dirty in [false, true] {
		let dir = committed("inherit-workspace-package");
		fs::create_dir_all(root(&dir).join("docs")).unwrap();
		fs::write(root(&dir).join("docs/notes.md"), "notes\n").unwrap();
		git(root(&dir), &["add", "-A"]);
		git(root(&dir), &["commit", "-q", "-m", "docs"]);
		git(
			root(&dir),
			&[
				"sparse-checkout",
				"set",
				"--cone",
				"--sparse-index",
				"crates",
			],
		);
		let before = manifest_of_a(&dir);
		if dirty {
			fs::write(root(&dir).join("crates/b/src/lib.rs"), "// draft\n").unwrap();
			opinionate(root(&dir), &["fix"])
				.assert()
				.code(2)
				.stderr_eq(str![[r#"
...
error: the work tree has uncommitted changes
...
"#]]);
			assert_eq!(manifest_of_a(&dir), before);
		} else {
			opinionate(root(&dir), &["fix"]).assert().success();
			assert!(manifest_of_a(&dir).contains("edition.workspace = true"));
		}
	}
}

#[test]
fn fix_refuses_staged_changes_even_with_a_clean_working_directory() {
	let dir = committed("inherit-workspace-package");
	fs::write(root(&dir).join("crates/b/src/lib.rs"), "// staged\n").unwrap();
	git(root(&dir), &["add", "crates/b/src/lib.rs"]);
	let before = manifest_of_a(&dir);
	opinionate(root(&dir), &["fix"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: the work tree has uncommitted changes
...
 = note: changed: M  crates/b/src/lib.rs

"#]]);
	assert_eq!(manifest_of_a(&dir), before);
}

#[test]
fn fix_reports_staged_renames() {
	let dir = committed("inherit-workspace-package");
	fs::write(root(&dir).join("original.txt"), "tracked\n").unwrap();
	git(root(&dir), &["add", "original.txt"]);
	git(root(&dir), &["commit", "-q", "-m", "note"]);
	git(root(&dir), &["mv", "original.txt", "renamed note.txt"]);
	let before = manifest_of_a(&dir);
	opinionate(root(&dir), &["fix"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: the work tree has uncommitted changes
...
 = note: changed: R  original.txt -> "renamed note.txt"

"#]]);
	assert_eq!(manifest_of_a(&dir), before);
}

#[test]
fn fix_reports_untracked_files_even_when_git_status_hides_them() {
	let dir = committed("inherit-workspace-package");
	git(root(&dir), &["config", "status.showUntrackedFiles", "no"]);
	git(root(&dir), &["config", "color.status", "always"]);
	fs::write(root(&dir).join("draft.txt"), "draft\n").unwrap();
	let before = manifest_of_a(&dir);
	opinionate(root(&dir), &["fix"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: the work tree has uncommitted changes
...
 = note: changed: ?? draft.txt

"#]]);
	assert_eq!(manifest_of_a(&dir), before);
}

#[test]
fn fix_uses_the_workspace_repository_and_index_despite_inherited_git_variables() {
	let dir = committed("inherit-workspace-package");
	let other = committed("clean");
	fs::write(root(&dir).join("crates/b/src/lib.rs"), "// staged\n").unwrap();
	git(root(&dir), &["add", "crates/b/src/lib.rs"]);
	let before = manifest_of_a(&dir);
	opinionate(root(&dir), &["fix"])
		.env("GIT_DIR", root(&other).join(".git"))
		.env("GIT_WORK_TREE", root(&other))
		.env("GIT_INDEX_FILE", root(&other).join(".git/index"))
		.env("GIT_CEILING_DIRECTORIES", root(&dir).join("crates"))
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: the work tree has uncommitted changes
...
 = note: changed: M  crates/b/src/lib.rs

"#]]);
	assert_eq!(manifest_of_a(&dir), before);
}

#[test]
fn fix_supports_linked_worktrees() {
	let dir = DirRoot::mutable_temp().unwrap();
	let repository = root(&dir).join("repository");
	let linked = root(&dir).join("linked");
	copy_tree(
		&Path::new(FIXTURES).join("inherit-workspace-package/in"),
		&repository,
	);
	git(&repository, &["init", "-q"]);
	git(&repository, &["add", "-A"]);
	git(&repository, &["commit", "-q", "-m", "fixture"]);
	git(
		&repository,
		&[
			"worktree",
			"add",
			"--detach",
			"-q",
			linked.to_str().unwrap(),
		],
	);
	assert!(linked.join(".git").is_file());
	opinionate(&linked, &["fix"]).assert().success();
	assert!(fixed(&linked.join("crates/a/Cargo.toml")));
	assert!(!fixed(&repository.join("crates/a/Cargo.toml")));
}

#[test]
fn fix_supports_sha256_repositories() {
	let dir = workspace("inherit-workspace-package");
	git(root(&dir), &["init", "-q", "--object-format=sha256"]);
	git(root(&dir), &["add", "-A"]);
	git(root(&dir), &["commit", "-q", "-m", "fixture"]);
	opinionate(root(&dir), &["fix"]).assert().success();
	assert!(manifest_of_a(&dir).contains("edition.workspace = true"));
}

#[test]
fn a_corrupt_git_file_is_not_treated_as_no_version_control() {
	let dir = workspace("inherit-workspace-package");
	fs::write(root(&dir).join(".git"), "gitdir: missing\n").unwrap();
	let before = manifest_of_a(&dir);
	opinionate(root(&dir), &["fix", "--allow-no-vcs"])
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: couldn't read the git status of the work tree
...
 = note: git rev-parse failed ([..]): [..]
...
"#]]);
	assert_eq!(manifest_of_a(&dir), before);
}

#[cfg(unix)]
#[test]
fn fix_quotes_control_characters_in_filenames() {
	let dir = committed("inherit-workspace-package");
	let name = "note\t\n.txt";
	fs::write(root(&dir).join(name), "tracked\n").unwrap();
	git(root(&dir), &["add", "-A"]);
	git(root(&dir), &["commit", "-q", "-m", "odd filename"]);
	fs::write(root(&dir).join(name), "modified\n").unwrap();
	let before = manifest_of_a(&dir);
	opinionate(root(&dir), &["fix"])
		.with_assert(assert().normalize_paths(false))
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: the work tree has uncommitted changes
...
 = note: changed:  M "note\t\n.txt"

"#]]);
	assert_eq!(manifest_of_a(&dir), before);
}

#[test]
fn check_and_rules_work_without_git_but_fix_reports_the_missing_program() {
	let dir = committed("inherit-workspace-package");
	let tools = DirRoot::mutable_temp().unwrap();
	// Cargo and rustc remain available by absolute path; this PATH contains no Git or rustup shims.
	let cargo = Path::new(env!("CARGO"));
	let run = |args: &[&str]| {
		opinionate(root(&dir), args)
			.env("PATH", root(&tools))
			.env("CARGO", cargo)
			.env(
				"RUSTC",
				cargo
					.parent()
					.unwrap()
					.join(format!("rustc{}", std::env::consts::EXE_SUFFIX)),
			)
	};
	run(&["check"]).assert().success();
	run(&["rules"]).assert().success();
	let before = manifest_of_a(&dir);
	run(&["fix"]).assert().code(2).stderr_eq(str![[r#"
error: couldn't read the git status of the work tree
...
 = note: couldn't run Git; install Git and make sure `git` is on PATH: [..]
...
"#]]);
	assert_eq!(manifest_of_a(&dir), before);
	run(&["fix", "--allow-dirty", "--allow-no-vcs"])
		.assert()
		.success();
	assert!(manifest_of_a(&dir).contains("edition.workspace = true"));
}

#[test]
fn a_failed_git_process_refuses_to_write_even_with_allow_no_vcs() {
	let dir = committed("inherit-workspace-package");
	let tools = DirRoot::mutable_temp().unwrap();
	let program = root(&tools).join(format!("git{}", std::env::consts::EXE_SUFFIX));
	let fixture = root(&tools).join("failing_git.rs");
	fs::write(
		&fixture,
		r#"fn main() {
		eprintln!("Git unavailable for this test");
		std::process::exit(42);
	}"#,
	)
	.unwrap();
	let status = StdCommand::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
		.arg(&fixture)
		.arg("-o")
		.arg(&program)
		.status()
		.unwrap();
	assert!(status.success());
	let path = std::env::join_paths(
		std::iter::once(root(&tools).to_path_buf())
			.chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
	)
	.unwrap();
	let before = manifest_of_a(&dir);
	opinionate(root(&dir), &["fix", "--allow-no-vcs"])
		.env("PATH", path)
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: couldn't read the git status of the work tree
...
 = note: git rev-parse failed ([..]): Git unavailable for this test
...
"#]]);
	assert_eq!(manifest_of_a(&dir), before);
}

#[test]
fn fix_reports_unicode_paths_with_spaces() {
	let dir = committed("inherit-workspace-package");
	fs::write(root(&dir).join("café draft.txt"), "draft\n").unwrap();
	let before = manifest_of_a(&dir);
	opinionate(root(&dir), &["fix"])
		.with_assert(assert().normalize_paths(false))
		.assert()
		.code(2)
		.stderr_eq(str![[r#"
error: the work tree has uncommitted changes
...
 = note: changed: ?? "caf\xc3\xa9 draft.txt"

"#]]);
	assert_eq!(manifest_of_a(&dir), before);
}

#[test]
fn fix_preserves_crlf_in_toml_manifests() {
	let dir = workspace("inherit-workspace-package");
	let manifest = root(&dir).join("crates/a/Cargo.toml");
	let before = manifest_of_a(&dir).replace('\n', "\r\n");
	fs::write(&manifest, &before).unwrap();
	opinionate(root(&dir), &["fix", "--allow-no-vcs"])
		.assert()
		.success();
	let expected = before.replace("edition = \"2024\"", "edition.workspace = true");
	assert_ne!(before, expected);
	assert_eq!(fs::read_to_string(manifest).unwrap(), expected);
}
