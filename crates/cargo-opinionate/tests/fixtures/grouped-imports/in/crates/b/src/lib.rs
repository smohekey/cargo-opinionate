//! `use`s from one module, split.

pub mod gated;
pub mod shapes;
pub mod untouched;

#[cfg(unix)]
use self::gated::Unix;
#[cfg(windows)]
use self::gated::Windows;
pub use self::shapes::Circle;
pub(crate) use self::shapes::Square;
use std::collections::BTreeMap;
// Kept apart: this comment would be lost.
use std::collections::HashMap;
use std::fmt::Debug;
use std::fmt::Display;
use std::io::{self, Write};
use std::string::String;
use std::{rc::Rc, string::ToString};

pub   fn   run() {
    use std::cmp::max;
    use std::cmp::min;
    let _ = (max(1, 2), min(1, 2));
}
