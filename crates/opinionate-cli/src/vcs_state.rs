/// What version control says about a workspace's files, before `fix` rewrites them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VcsState {
	/// The workspace isn't in a git repository.
	Untracked,
	/// The git repository the workspace is in ignores it: nothing in it is tracked, and the status
	/// doesn't list it as untracked. It's as good as outside version control.
	Ignored { repository: String },
	/// Nothing is changed, staged or untracked.
	Clean,
	/// What's changed, staged or untracked, as `git status --porcelain` lines.
	Dirty(Vec<String>),
	/// Folders of the workspace (paths from the workspace root) that the status doesn't cover:
	/// outside the work tree, in another repository nested inside it that isn't a submodule, or
	/// ignored by the repository while the rest of the workspace isn't.
	OutsideWorkTree {
		outside: Vec<String>,
		nested: Vec<String>,
		ignored: Vec<String>,
	},
}
