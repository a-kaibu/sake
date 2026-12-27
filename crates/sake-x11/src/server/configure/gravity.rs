//! gravity に従う子の動き。

use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent as _};

use super::{NONE, STATIC};
use crate::server::Server;
use crate::server::id::WindowId;

/// 大きさが `grown` 増えたとき、`gravity` (1 が NorthWest、9 が SouthEast) の指す所が動く量。
pub(super) fn pull(gravity: u8, grown: Size<i32>) -> Point<i32> {
    let along = |step: u8, grown: i32| match step {
        0 => 0,
        1 => grown / 2,
        _ => grown,
    };
    let cell = gravity.saturating_sub(1);
    Point { x: along(cell % 3, grown.width), y: along(cell / 3, grown.height) }
}

impl Server {
    /// win-gravity が Unmap の子を隠す。
    pub(super) fn unmap_by_gravity(&mut self, parent: WindowId) {
        if !self.windows.viewable(parent) {
            return;
        }
        let children = self.windows.get(parent).map(|window| window.children.clone()).absent_default(Absent::NotFound);
        for &child in children.iter().rev() {
            if self.windows.get(child).is_some_and(|window| window.mapped && window.kept.win_gravity == NONE) {
                // UnmapNotify の from-configure。
                self.structure(child, 18, &[1]);
                if let Some(window) = self.windows.get_mut(child) {
                    window.mapped = false;
                }
            }
        }
    }

    /// 大きさの変わった `parent` の子を、win-gravity に従って動かす。上の子から順。
    pub(super) fn gravitate(&mut self, parent: WindowId, grown: Size<i32>, back: Point<i32>) {
        let children = self.windows.get(parent).map(|window| window.children.clone()).absent_default(Absent::NotFound);
        for &child in children.iter().rev() {
            let Some(window) = self.windows.get(child) else { continue };
            let (gravity, at) = (window.kept.win_gravity, window.at);
            if gravity == NONE {
                continue;
            }
            let by = if gravity == STATIC { back } else { pull(gravity, grown) };
            if by == (Point { x: 0, y: 0 }) {
                continue;
            }
            let to = Point { x: at.x.saturating_add(by.x), y: at.y.saturating_add(by.y) };
            if let Some(window) = self.windows.get_mut(child) {
                window.at = to;
            }
            // GravityNotify。
            self.announce(child, 24, |out| out.i16(to.x).i16(to.y));
        }
    }
}
