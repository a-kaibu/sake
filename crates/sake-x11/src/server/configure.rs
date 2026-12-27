//! `ConfigureWindow`: ウィンドウの位置・大きさ・縁・重なりの順を変える。順と出来事は Xorg の `dix/window.c` に合わせる。

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap as Map;

use super::id::WindowId;
use super::{Code, Fail, Server};
use crate::region::Region;
use crate::wire::Fields;

/// 値の旗 (x・y・幅・高さ・縁・兄弟・積み方)。
const CHANGES: u32 = 0x7F;
/// win-gravity の Unmap と、bit-gravity の Forget。
const NONE: u8 = 0;
/// 画面の上の位置を保つ gravity (Static)。
const STATIC: u8 = 10;

/// 重なりの順の変え方。
#[derive(Clone, Copy)]
enum Stacking {
    Above,
    Below,
    TopIf,
    BottomIf,
    Opposite,
}

/// ウィンドウの位置と大きさと縁。
#[derive(Clone, Copy, PartialEq, Eq)]
struct Shape {
    at: Point<i32>,
    size: Size<i32>,
    border: i32,
}

impl Shape {
    /// 縁を含む大きさ。
    const fn outer_size(self) -> Size<i32> {
        let edge = self.border.saturating_mul(2);
        Size { width: self.size.width.saturating_add(edge), height: self.size.height.saturating_add(edge) }
    }

    /// 縁を含む、親の中の長方形。
    const fn outer(self) -> Rect<i32> {
        let size = self.outer_size();
        Rect { left: 0, top: 0, right: size.width, bottom: size.height }.wrapped(self.at)
    }
}

/// 大きさが `grown` 増えたとき、`gravity` (1 が NorthWest、9 が SouthEast) の指す所が動く量。
fn pull(gravity: u8, grown: Size<i32>) -> Point<i32> {
    let along = |step: u8, grown: i32| match step {
        0 => 0,
        1 => grown / 2,
        _ => grown,
    };
    let cell = gravity.saturating_sub(1);
    Point { x: along(cell % 3, grown.width), y: along(cell / 3, grown.height) }
}

impl Server {
    pub(super) fn configure_window(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let [low, high] = fields.array()?;
        let chosen = u32::from(fields.order().u16([low, high]));
        fields.skip(2)?;
        let list = super::request::values(fields, chosen, CHANGES)?;
        let window = self.window(id)?;
        let (parent, input_only, redirect) = (window.parent, window.input_only, window.override_redirect);
        let old = Shape { at: window.at, size: window.size, border: window.border };
        let mut new = old;
        let mut sibling = None;
        let mut stacking = None;
        let signed = |value: u32| {
            let [low, high, ..] = value.to_le_bytes();
            i32::from(i16::from_le_bytes([low, high]))
        };
        let unsigned = |value: u32| {
            let [low, high, ..] = value.to_le_bytes();
            i32::from(u16::from_le_bytes([low, high]))
        };
        for (bit, value) in list {
            match bit {
                0 => new.at.x = signed(value),
                1 => new.at.y = signed(value),
                2 => new.size.width = unsigned(value),
                3 => new.size.height = unsigned(value),
                4 => new.border = unsigned(value),
                5 => sibling = Some(WindowId(value)),
                _ => {
                    stacking = Some(match value.to_le_bytes()[0] {
                        0 => Stacking::Above,
                        1 => Stacking::Below,
                        2 => Stacking::TopIf,
                        3 => Stacking::BottomIf,
                        4 => Stacking::Opposite,
                        other => return Err(Fail::Error(Code::Value, u32::from(other))),
                    });
                }
            }
        }
        // 根は変えられないが、誤りにもしない。
        let Some(parent) = parent else { return Ok(()) };
        let mismatch = Fail::Error(Code::Match, 0);
        if input_only && chosen & 0x10 != 0 {
            return Err(mismatch);
        }
        if let Some(sibling) = sibling {
            let other = self.window(sibling)?;
            if stacking.is_none() || sibling == id || other.parent != Some(parent) {
                return Err(mismatch);
            }
        }
        if new.size.width == 0 || new.size.height == 0 {
            return Err(Fail::Error(Code::Value, 0));
        }
        let children = self.windows.get(parent).map(|window| window.children.clone()).absent_default(Absent::NotFound);
        let order = stacking.map_or_else(|| children.clone(), |stacking| self.restacked((parent, &children), id, new, (stacking, sibling)));
        if new == old && order == children {
            return Ok(());
        }
        let above = order.iter().position(|child| *child == id).and_then(|at| at.checked_sub(1)).and_then(|below| order.get(below)).copied();
        self.announce(id, 22, |out| {
            out.u32(WindowId::or_none(above))
                .i16(new.at.x)
                .i16(new.at.y)
                .i16(new.size.width)
                .i16(new.size.height)
                .i16(new.border)
                .u8(u8::from(redirect))
        });
        self.reshape(id, (old, new), (parent, order));
        Ok(())
    }

    /// `children` (下から上) の中の `id` を、`stacking` で積み直した並び。
    fn restacked(&self, (parent, children): (WindowId, &[WindowId]), id: WindowId, new: Shape, (stacking, sibling): (Stacking, Option<WindowId>)) -> Vec<WindowId> {
        let shape = |child: WindowId| {
            self.windows.get(child).filter(|window| window.mapped).map(|window| Shape { at: window.at, size: window.size, border: window.border }.outer())
        };
        let mapped = self.windows.get(id).is_some_and(|window| window.mapped);
        let level = |child: WindowId| children.iter().position(|known| *known == child);
        // 兄弟を名指したときは、兄弟の親の中にある所だけと重なりを比べる。名指さなければ切り詰めない。
        let origin = self.windows.origin(parent);
        let within = sibling.map(|_| self.windows.bounds(parent).moved(Point { x: origin.x.saturating_neg(), y: origin.y.saturating_neg() }));
        let meets = |other: WindowId| {
            shape(other).is_some_and(|rect| {
                let common = rect.intersect(new.outer());
                !common.is_empty() && within.as_ref().is_none_or(|within| !within.intersection(&Region::new(common)).is_empty())
            })
        };
        // `other` が `id` を覆うか、`id` が `other` を覆うか。
        let covered_by = |other: WindowId| mapped && level(other) > level(id) && meets(other);
        let covers = |other: WindowId| mapped && level(other) < level(id) && meets(other);
        let others: Vec<WindowId> = sibling.map_or_else(|| children.iter().copied().filter(|child| *child != id).collect(), |sibling| vec![sibling]);
        let top = others.iter().any(|&other| covered_by(other));
        let bottom = others.iter().any(|&other| covers(other));
        let mut order: Vec<WindowId> = children.iter().copied().filter(|child| *child != id).collect();
        let beside = sibling.and_then(|sibling| order.iter().position(|child| *child == sibling));
        let at = match stacking {
            Stacking::Above => beside.map_or(order.len(), |at| at.saturating_add(1)),
            Stacking::Below => beside.absent(Absent::Omitted, 0),
            Stacking::TopIf | Stacking::Opposite if top => order.len(),
            Stacking::BottomIf | Stacking::Opposite if bottom => 0,
            Stacking::TopIf | Stacking::BottomIf | Stacking::Opposite => return children.to_vec(),
        };
        order.insert(at, id);
        order
    }

    /// ウィンドウの形と親の中の順を書き換えて、見えるようになった所に `Expose` を送る。大きさが変われば、子を gravity で
    /// 動かし、画素の写しで残る所を Xorg の `miResizeWindow` と同じ順で決める。
    fn reshape(&mut self, id: WindowId, (old, new): (Shape, Shape), (parent, order): (WindowId, Vec<WindowId>)) {
        let grown = Size { width: new.size.width.saturating_sub(old.size.width), height: new.size.height.saturating_sub(old.size.height) };
        let change = move |server: &mut Server| {
            if let Some(window) = server.windows.get_mut(id) {
                (window.at, window.size, window.border) = (new.at, new.size, new.border);
            }
            if let Some(window) = server.windows.get_mut(parent) {
                window.children = order;
            }
        };
        if grown.width == 0 && grown.height == 0 {
            self.repaint(change);
            return;
        }
        // 縁の内側の左上が画面の上で動く量。
        let moved = Point {
            x: new.at.x.saturating_add(new.border).saturating_sub(old.at.x.saturating_add(old.border)),
            y: new.at.y.saturating_add(new.border).saturating_sub(old.at.y.saturating_add(old.border)),
        };
        // gravity ごとの、画素が画面の上で動く量。
        let shift = move |gravity: u8| {
            if gravity == STATIC {
                return Point { x: 0, y: 0 };
            }
            let pulled = pull(gravity, grown);
            Point { x: moved.x.saturating_add(pulled.x), y: moved.y.saturating_add(pulled.y) }
        };
        let bit = self.windows.get(id).map(|window| window.kept.bit_gravity).absent(Absent::NotFound, NONE);
        let inside = self.windows.clipped_inner(id);
        let own = self.windows.visible(id);
        let mut groups: [Region; 11] = core::array::from_fn(|_| Region::default());
        let mut members: Vec<(WindowId, u8)> = Vec::new();
        for &child in self.windows.get(id).map(|window| window.children.as_slice()).absent_default(Absent::NotFound) {
            let gravity = self.windows.get(child).map(|window| window.kept.win_gravity).absent(Absent::NotFound, NONE);
            if let Some(group) = groups.get_mut(usize::from(gravity)).filter(|_| gravity != NONE) {
                *group = group.union(&self.windows.border_clip(child));
                members.push((child, gravity));
            }
        }
        self.repaint_preserving(|server| {
            change(server);
            // Unmap の子を隠してから、残りの子を動かす。上の子から順。
            server.unmap_by_gravity(id);
            let back = Point { x: moved.x.saturating_neg(), y: moved.y.saturating_neg() };
            server.gravitate(id, grown, back);
            if let Some(window) = server.windows.get_mut(id) {
                if bit == NONE {
                    window.written.clear();
                } else {
                    let by = shift(bit);
                    for written in &mut window.written {
                        written.area = written.area.wrapped(Point { x: by.x.saturating_sub(moved.x), y: by.y.saturating_sub(moved.y) });
                    }
                }
            }
            server.copied_bits(id, (groups, members), (inside, own, bit), shift)
        });
    }

    /// 画素を gravity の順に写して、写しで中身の残る所を、ウィンドウごとに画面の座標で返す。
    fn copied_bits(
        &self,
        id: WindowId,
        (mut groups, members): ([Region; 11], Vec<(WindowId, u8)>),
        (mut remaining, own, bit): (Region, Region, u8),
        shift: impl Fn(u8) -> Point<i32>,
    ) -> Map<WindowId, Region> {
        let back = |by: Point<i32>| Point { x: by.x.saturating_neg(), y: by.y.saturating_neg() };
        // 縁があれば、新しい大きさの外へは写さない。
        if self.windows.get(id).is_some_and(|window| window.border > 0) {
            let inner = self.windows.clipped_inner(id);
            for (gravity, group) in (0_u8..).zip(&mut groups) {
                *group = group.intersection(&inner.moved(back(shift(gravity))));
            }
        }
        if bit != NONE {
            // 残る所を選ぶときのずれ。Xorg は、縁のあるウィンドウでは子の組を切り詰める計算の行き先を使い回すので、
            // 組のある中で一番大きい win-gravity のずれになる。
            let bordered = self.windows.get(id).is_some_and(|window| window.border > 0);
            let last = members.iter().map(|&(_, gravity)| gravity).max().filter(|_| bordered);
            let aim = shift(last.absent(Absent::Omitted, bit));
            // ウィンドウ自身の画素は、後で写す gravity の子の (元の) 所を除く。
            let mut kept = own.moved(aim).intersection(&self.windows.visible(id));
            for later in groups.iter().skip(usize::from(bit).saturating_add(1)) {
                kept = kept.subtract(later);
            }
            if let Some(group) = groups.get_mut(usize::from(bit)) {
                *group = group.union(&kept.moved(back(aim)));
            }
        }
        let mut preserved = Map::new();
        preserved.insert(id, Region::default());
        let mut written = Region::default();
        for (gravity, group) in (0_u8..).zip(groups) {
            let by = shift(gravity);
            // 元の所のうち、まだ上書きされていない所。
            let copied = group.intersection(&remaining).subtract(&written.moved(back(by))).moved(by);
            remaining = remaining.subtract(&copied);
            for &(child, its) in &members {
                if its == gravity {
                    let valid = self.windows.border_clip(child).intersection(&copied);
                    for window in self.windows.subtree(child) {
                        preserved.insert(window, valid.clone());
                    }
                }
            }
            if gravity == bit {
                preserved.insert(id, copied.clone());
            }
            written = written.union(&copied);
        }
        preserved
    }

    /// win-gravity が Unmap の子を隠す。
    fn unmap_by_gravity(&mut self, parent: WindowId) {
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
    fn gravitate(&mut self, parent: WindowId, grown: Size<i32>, back: Point<i32>) {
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
