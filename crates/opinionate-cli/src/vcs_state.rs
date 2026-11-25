/// What version control says about a workspace's files, before `fix` rewrites them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VcsState {
	/// The workspace isn't in a git repository.
	Untracked,
	/// Nothing is changed, staged or untracked.
	Clean,
	/// What's changed, staged or untracked, as `git status --porcelain` lines.
	Dirty(Vec<String>),
	/// Folders of the workspace (paths from the workspace root) that the status doesn't cover:
	/// outside the work tree, or in another repository nested inside it that isn't a submodule.
	OutsideWorkTree {
		outside: Vec<String>,
		nested: Vec<String>,
	},
}
