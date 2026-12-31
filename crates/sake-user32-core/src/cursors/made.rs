//! 資源の像と CreateIconIndirect の面から作ったものを表に置く。

use super::{Cursor, Cursors, Picture, Xor};
use crate::iconres::{Icons, Made, Plane};

impl Icons for Cursors {
    fn keep(&mut self, icon: bool, made: Made) -> Option<u32> {
        let xor = match made.xor {
            Plane::Mono(plane) => Xor::Mono(plane),
            Plane::Color(colors) => Xor::Color(colors),
            Plane::Alpha(colors) => Xor::Solid(colors),
        };
        let cursor = Cursor { hot: made.hot, size: made.size, and: made.and, xor, odd: false };
        let handle = if icon { self.create_icon(Picture::Indirect(cursor)) } else { self.insert(cursor) };
        handle.map(|handle| handle.0)
    }
}
