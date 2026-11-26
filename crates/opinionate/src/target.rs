use std::{
	collections::BTreeSet,
	path::{Path, PathBuf},
};

use super::syntax::Edition;

/// What a target builds, as cargo lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
	/// A library: `lib`, `rlib`, `dylib`, `cdylib` or `staticlib`.
	Lib,
	/// A procedural macro library.
	ProcMacro,
	Bin,
	Test,
	Example,
	Bench,
	/// The package's `build.rs`.
	BuildScript,
}

/// One of a member's targets: a crate cargo builds from it, as `cargo metadata` lists it.
#[derive(Clone, Debug)]
pub struct Target {
	name: String,
	kind: TargetKind,
	src_path: PathBuf,
	edition: Edition,
	externs: BTreeSet<String>,
}

impl Target {
	pub(crate) fn new(
		name: String,
		kind: TargetKind,
		src_path: PathBuf,
		edition: Edition,
		externs: BTreeSet<String>,
	) -> Self {
		Self {
			name,
			kind,
			src_path,
			edition,
			externs,
		}
	}

	/// The crate's name, as code names it (`-` made `_`).
	pub fn name(&self) -> &str {
		&self.name
	}

	pub fn kind(&self) -> TargetKind {
		self.kind
	}

	/// Whether it's a library, procedural macros included.
	pub fn is_library(&self) -> bool {
		matches!(self.kind, TargetKind::Lib | TargetKind::ProcMacro)
	}

	/// The crate root, the file cargo compiles it from.
	pub fn src_path(&self) -> &Path {
		&self.src_path
	}

	pub fn edition(&self) -> Edition {
		self.edition
	}

	/// The names of the crates its dependencies are seen by: renames, `-` made `_`, a workspace
	/// member's library name, and the package's own library for its other targets. Dev-dependencies
	/// count for every target but the build script, since `cargo test` builds them all with them;
	/// build-dependencies count only for the build script. The standard crates aren't included.
	pub fn externs(&self) -> &BTreeSet<String> {
		&self.externs
	}
}

/// The targets of `package`, the crate names its dependencies are seen by resolved with `libraries`
/// (each workspace member's folder and its library's crate name).
pub(crate) fn targets_of(
	package: &cargo_metadata::Package,
	libraries: &std::collections::HashMap<PathBuf, String>,
) -> Vec<Target> {
	use cargo_metadata::DependencyKind;

	let own_library = package
		.targets
		.iter()
		.find(|target| library_kind(target).is_some())
		.map(|target| crate_name(&target.name));
	let seen = |kinds: &[DependencyKind]| -> BTreeSet<String> {
		package
			.dependencies
			.iter()
			.filter(|dependency| kinds.contains(&dependency.kind))
			.map(|dependency| {
				let name = dependency.rename.clone().unwrap_or_else(|| {
					dependency
						.path
						.as_ref()
						.and_then(|path| libraries.get(path.as_std_path()))
						.cloned()
						.unwrap_or_else(|| dependency.name.clone())
				});
				crate_name(&name)
			})
			.collect()
	};
	let normal = seen(&[DependencyKind::Normal, DependencyKind::Development]);
	let build = seen(&[DependencyKind::Build]);
	package
		.targets
		.iter()
		.filter_map(|target| {
			let kind = target_kind(target)?;
			let mut externs = if kind == TargetKind::BuildScript {
				build.clone()
			} else {
				normal.clone()
			};
			if !matches!(kind, TargetKind::Lib | TargetKind::ProcMacro)
				&& let Some(library) = &own_library
			{
				externs.insert(library.clone());
			}
			Some(Target::new(
				crate_name(&target.name),
				kind,
				target.src_path.clone().into_std_path_buf(),
				edition(target.edition),
				externs,
			))
		})
		.collect()
}

/// The crate name `name` is seen by in code: `-` made `_`.
fn crate_name(name: &str) -> String {
	name.replace('-', "_")
}

fn library_kind(target: &cargo_metadata::Target) -> Option<TargetKind> {
	use cargo_metadata::TargetKind as Kind;
	target.kind.iter().find_map(|kind| match kind {
		Kind::ProcMacro => Some(TargetKind::ProcMacro),
		Kind::Lib | Kind::RLib | Kind::DyLib | Kind::CDyLib | Kind::StaticLib => Some(TargetKind::Lib),
		_ => None,
	})
}

fn target_kind(target: &cargo_metadata::Target) -> Option<TargetKind> {
	use cargo_metadata::TargetKind as Kind;
	library_kind(target).or_else(|| {
		target.kind.iter().find_map(|kind| match kind {
			Kind::Bin => Some(TargetKind::Bin),
			Kind::Test => Some(TargetKind::Test),
			Kind::Example => Some(TargetKind::Example),
			Kind::Bench => Some(TargetKind::Bench),
			Kind::CustomBuild => Some(TargetKind::BuildScript),
			_ => None,
		})
	})
}

/// rust-analyzer's edition for cargo's; one newer than it knows is read as the newest it does.
fn edition(edition: cargo_metadata::Edition) -> Edition {
	match edition {
		cargo_metadata::Edition::E2015 => Edition::Edition2015,
		cargo_metadata::Edition::E2018 => Edition::Edition2018,
		cargo_metadata::Edition::E2021 => Edition::Edition2021,
		_ => Edition::Edition2024,
	}
}
