mod child;

pub use self::Kind::Big;
pub use self::child::Pulled;
pub use self::child::grandchild::Skipped;
pub use crate::other::Elsewhere;
pub(crate) use noisy;
pub use std::fmt::Debug;

pub enum Kind {
    Big,
}

macro_rules! noisy {
    () => {};
}
