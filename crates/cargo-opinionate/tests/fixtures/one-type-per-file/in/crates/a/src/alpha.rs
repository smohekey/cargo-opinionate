/// Named after the file, so it keeps it.
pub struct Alpha;

impl Alpha {}

/// Has impls: it needs a file of its own.
pub struct Extra;

impl Extra {}

/// A `cfg` pair is one type.
#[cfg(unix)]
pub struct Gated;

#[cfg(not(unix))]
pub struct Gated;

impl Gated {}
