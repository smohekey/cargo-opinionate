pub struct Circle;
pub struct Line;
pub struct Square;
pub struct Gated;
pub(crate) struct Other;

impl Circle {
    pub fn again() -> crate::shapes::Circle {
        Circle
    }
}
