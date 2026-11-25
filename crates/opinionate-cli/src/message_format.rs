use clap::ValueEnum;

/// How diagnostics are written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub(crate) enum MessageFormat {
	/// rustc-style text, on stderr.
	#[default]
	Human,
	/// One rustc diagnostic JSON object per line, on stdout.
	Json,
}
