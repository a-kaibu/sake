//! ポインタを動かす `WarpPointer` と、子の重なりを回す `CirculateWindow`。順と出来事は Xorg の `dix` に合わせる。

use crate::server::input::Origin;
use sake_geom::{Point, Rect};

use crate::server::id::WindowId;
use crate::server::{Code, Fail, Server};
use crate::wire::Fields;

/// 下の子を上げる向き。
const RAISE_LOWEST: u8 = 0;

impl Server {
    /// `WarpPointer`: 元のウィンドウの指定があれば、ポインタがその範囲の見えている所にあるときだけ動かす。先の指定が無ければ
    /// 今の位置からの差で動かす。
    pub(super) fn warp_pointer(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let source = fields.u32()?;
        let destination = fields.u32()?;
        let from = fields.point()?;
        let size = fields.size()?;
        let to = fields.point()?;
        fields.done()?;
        let base = if destination == 0 {
            self.pointer.at
        } else {
            let destination = WindowId(destination);
            self.window(destination)?;
            self.windows.origin(destination)
        };
        if source != 0 {
            let source = WindowId(source);
            self.window(source)?;
            let origin = self.windows.origin(source);
            let at = self.pointer.at;
            let left = origin.x.saturating_add(from.x);
            let top = origin.y.saturating_add(from.y);
            // 幅と高さの 0 は端まで。端の上の点は中。
            let beyond = (size.width != 0 && left.saturating_add(size.width) < at.x) || (size.height != 0 && top.saturating_add(size.height) < at.y);
            let spot = Rect { left: at.x, top: at.y, right: at.x.saturating_add(1), bottom: at.y.saturating_add(1) };
            let hidden = !self.windows.viewable(source) || self.windows.border_clip(source).intersection(&crate::region::Region::new(spot)).is_empty();
            if at.x < left || at.y < top || beyond || hidden {
                return Ok(());
            }
        }
        let limit = |value: i32, size: u16| value.clamp(0, i32::from(size).saturating_sub(1).max(0));
        let at = Point { x: limit(base.x.saturating_add(to.x), self.screen.width), y: limit(base.y.saturating_add(to.y), self.screen.height) };
        self.move_pointer(at, Origin::Warp).map_err(Fail::Unsupported)
    }

    /// `CirculateWindow`: 他の子に覆われている一番下の子を一番上へ、または他の子を覆う一番上の子を一番下へ移す。
    pub(super) fn circulate_window(&mut self, direction: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let parent = WindowId(fields.u32()?);
        fields.done()?;
        if direction > 1 {
            return Err(Fail::Error(Code::Value, u32::from(direction)));
        }
        let children = self.window(parent)?.children.clone();
        let Some(moved) = self.occluded(&children, direction) else { return Ok(()) };
        let mut order: Vec<WindowId> = children.into_iter().filter(|child| *child != moved).collect();
        let place = if direction == RAISE_LOWEST {
            order.push(moved);
            0_u8
        } else {
            order.insert(0, moved);
            1_u8
        };
        self.announce(moved, 26, |out| out.u32(parent.0).u8(place));
        self.repaint(|server| {
            if let Some(window) = server.windows.get_mut(parent) {
                window.children = order;
            }
        });
        Ok(())
    }

    /// `children` (下から上) の中で回す子。
    fn occluded(&self, children: &[WindowId], direction: u8) -> Option<WindowId> {
        let shown = |id: WindowId| self.windows.get(id).filter(|window| window.mapped).and_then(|_| self.windows.outer(id));
        let meets = |a: WindowId, b: WindowId| shown(a).zip(shown(b)).is_some_and(|(a, b)| !a.intersect(b).is_empty());
        let covered = |at: usize, id: WindowId| children.iter().skip(at.saturating_add(1)).any(|&above| meets(above, id));
        let covers = |at: usize, id: WindowId| children.iter().take(at).any(|&below| meets(below, id));
        if direction == RAISE_LOWEST {
            children.iter().copied().enumerate().find(|&(at, id)| covered(at, id)).map(|(_, id)| id)
        } else {
            let highest = children.iter().copied().enumerate().rev().find(|&(at, id)| covers(at, id));
            highest.map(|(_, id)| id)
        }
    }
}
