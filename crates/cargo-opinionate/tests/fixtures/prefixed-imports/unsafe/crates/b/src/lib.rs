//! Local paths without a prefix, and the names the rule can't place.

pub mod one;
pub mod two;

use self::Kind::Big;
use self::one::First;
use self::two::{Second, Third};
use a::Shared;
use fmt::Debug;
use std::fmt;

pub enum Kind {
    Big,
    Small,
}

macro_rules! noisy {
    () => {};
}
pub(crate) use noisy;

pub fn run() {
    mod local {
        pub struct Here;
    }
    use self::one::First as Again;
    use local::Here;
    let _ = (Here, Again, Shared, First, Second, Third, Big, Kind::Small);
    let _: Option<&dyn Debug> = None;
    noisy!();
}
