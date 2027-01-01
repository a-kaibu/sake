//! 資源の像と CreateIconIndirect の面から作ったものを表に置く。

use super::{Cursor, Cursors, Picture, Xor};
use crate::iconres::{Icons, Made, Plane};

/// 作った像のカーソル。
impl From<Made> for Cursor {
    fn from(made: Made) -> Self {
        let xor = match made.xor {
            Plane::Mono(plane) => Xor::Mono(plane),
            Plane::Color(colors) => Xor::Color(colors),
            Plane::Alpha(colors) => Xor::Solid(colors),
        };
        Self { hot: made.hot, size: made.size, and: made.and, xor, odd: false }
    }
}

impl Icons for Cursors {
    fn keep(&mut self, icon: bool, made: Made) -> Option<u32> {
        let cursor = Cursor::from(made);
        let handle = if icon { self.create_icon(Picture::Indirect(cursor)) } else { self.insert(cursor) };
        handle.map(|handle| handle.0)
    }
}
