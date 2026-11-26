//! Local paths without a prefix, and the names the rule can't place.

pub mod one;
pub mod two;

use Kind::Big;
use a::Shared;
use fmt::Debug;
use one::First;
use std::fmt;
use two::{Second, Third};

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
    use local::Here;
    use one::First as Again;
    let _ = (Here, Again, Shared, First, Second, Third, Big, Kind::Small);
    let _: Option<&dyn Debug> = None;
    noisy!();
}
