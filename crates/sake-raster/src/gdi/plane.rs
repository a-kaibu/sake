//! 論理の座標から装置の座標への、点と箱の写し方。写像と DC のモードで決まる (guest/pathmap.golden)。
//!
//! GM_COMPATIBLE では点を画素へ丸め、箱は右と下の画素を除く。GM_ADVANCED では点を 28.4 のまま残し、箱は右と下の縁まで入る。

use super::arc::{ArcBox, Reach, Turn};
use super::figure::{Spot, whole};
use super::map::{Bits, Graphics, Mapping};
use super::region::Area;

/// 点の写し方。
#[derive(Clone, Copy, Debug)]
pub enum Plane {
    /// 画素の平行移動 (GM_COMPATIBLE で伸縮の無い写像)。
    Shift(i64, i64),
    /// 点ごとに画素へ丸める写像 (GM_COMPATIBLE)。
    Pixels(Mapping, Bits),
    /// 28.4 のまま残す写像 (GM_ADVANCED)。
    World(Mapping, Bits),
}

/// 図形の箱: 角度と角の比を測る論理の矩形と、装置の箱。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// 論理の矩形 `[左, 上, 右, 下]`。左右と上下の順は装置の箱に合わせる。
    pub(super) rect: [i32; 4],
    /// 装置の箱。
    pub(super) oval: ArcBox,
    /// 画素の箱 (GM_COMPATIBLE) なら、その矩形と取り方と向き。
    pub(super) pixels: Option<(Area, Reach, Turn)>,
}

/// 時計回りなら上下を入れ替えた矩形。
const fn turned([left, top, right, bottom]: [i32; 4], turn: Turn) -> [i32; 4] {
    match turn {
        Turn::Counterclockwise => [left, top, right, bottom],
        Turn::Clockwise => [left, bottom, right, top],
    }
}

/// 論理の両端を、装置の両端の小さい順に並べたもの。
const fn ordered((from, at): (i32, i64), (to, until): (i32, i64)) -> ((i32, i32), (i64, i64)) {
    if at <= until { ((from, to), (at, until)) } else { ((to, from), (until, at)) }
}

impl Frame {
    /// 画素の箱 `area` の図形の箱。幅か高さが 0 なら `None`。
    #[must_use]
    pub fn of_pixels(area: Area, reach: Reach, turn: Turn) -> Option<Frame> {
        use sake_num::Clamped;
        let edges = [area.left, area.top, area.right, area.bottom].map(i32::clamped);
        Frame::on_pixels(edges, area, reach, turn)
    }

    /// 論理の矩形 `rect` が写る画素の箱 `area` の図形の箱。幅か高さが 0 なら `None`。
    fn on_pixels(rect: [i32; 4], area: Area, reach: Reach, turn: Turn) -> Option<Frame> {
        if area.left >= area.right || area.top >= area.bottom {
            return None;
        }
        let oval = ArcBox::new(reach, [area.left, area.top, area.right, area.bottom], turn);
        Some(Frame { rect: turned(rect, turn), oval, pixels: Some((area, reach, turn)) })
    }
}

impl Plane {
    /// 写像 `map` の下で線と図形を記録するときの写し方。
    #[must_use]
    pub fn of(map: &Mapping, bits: Bits) -> Plane {
        let mut settled = *map;
        settled.settle();
        match (map.graphics(), map.shift()) {
            (Graphics::Advanced, _) => Plane::World(settled, bits),
            (Graphics::Compatible, Some((across, down))) => Plane::Shift(across, down),
            (Graphics::Compatible, None) => Plane::Pixels(settled, bits),
        }
    }

    /// 画素の点。
    fn pixel(&self, at: (i32, i32)) -> (i64, i64) {
        match self {
            Plane::Shift(across, down) => (i64::from(at.0).saturating_add(*across), i64::from(at.1).saturating_add(*down)),
            Plane::Pixels(map, bits) | Plane::World(map, bits) => {
                let (x, y) = map.to_device(at, *bits);
                (i64::from(x), i64::from(y))
            }
        }
    }

    /// 論理の点の 28.4 の点。
    ///
    /// # 契約
    /// - 後: GM_COMPATIBLE なら画素の点、GM_ADVANCED なら 1/16 画素へ丸めた点 @test(spots_keep_the_fraction_only_in_the_advanced_mode)
    #[must_use]
    pub fn spot(&self, at: (i32, i32)) -> Spot {
        match self {
            Plane::Shift(..) | Plane::Pixels(..) => whole(self.pixel(at)),
            Plane::World(map, bits) => map.to_fixed(at, *bits),
        }
    }

    /// 論理の対角の二点 (どの順でもよい) の図形の箱。GM_COMPATIBLE で幅か高さが 0 画素なら `None`。
    ///
    /// # 契約
    /// - 後: GM_COMPATIBLE なら右と下の画素を除いた箱、GM_ADVANCED なら角を写した平行四辺形 @test(boxes_lose_an_edge_only_in_the_compatible_mode)
    #[must_use]
    pub fn frame(&self, [x0, y0, x1, y1]: [i32; 4], reach: Reach, turn: Turn) -> Option<Frame> {
        if let Plane::World(map, bits) = self {
            let rect = turned([x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)], turn);
            let [left, top, right, bottom] = rect;
            let corner = |x, y| map.to_fixed((x, y), *bits);
            let oval = ArcBox::spanned(corner(right, top), corner(left, top), corner(left, bottom));
            return Some(Frame { rect, oval, pixels: None });
        }
        let (from, to) = (self.pixel((x0, y0)), self.pixel((x1, y1)));
        let ((left, right), (l, r)) = ordered((x0, from.0), (x1, to.0));
        let ((top, bottom), (t, b)) = ordered((y0, from.1), (y1, to.1));
        Frame::on_pixels([left, top, right, bottom], Area { left: l, top: t, right: r, bottom: b }, reach, turn)
    }

    /// 論理の中心 `(x, y)`、半径 `radius` の円の箱 (AngleArc)。向きは論理の座標の `turn`。端が 32 ビットに入らなければ `None`。
    ///
    /// # 契約
    /// - 後: 箱は端の点をそのまま結び、右と下の画素も除かない。28.4 にすると 32 ビットに入らない端は折り返す @test(super::figure::tests::angle_arcs_match_the_measured_paths)
    #[must_use]
    pub fn circle(&self, (x, y): (i32, i32), radius: i64, turn: Turn) -> Option<Circle> {
        let edge = |center: i32, reach: i64| i32::try_from(i64::from(center).saturating_add(reach)).ok();
        let fixed = |at: i64| i32::try_from(at).ok().map(|at| i64::from(at.wrapping_mul(16)));
        let back = radius.saturating_neg();
        let [left, top, right, bottom] = match self {
            Plane::Shift(..) => {
                let (x, y) = self.pixel((x, y));
                let across = [fixed(x.saturating_add(back))?, fixed(x.saturating_add(radius))?];
                let down = [fixed(y.saturating_add(back))?, fixed(y.saturating_add(radius))?];
                [across[0], down[0], across[1], down[1]]
            }
            Plane::Pixels(..) => {
                let from = self.pixel((edge(x, back)?, edge(y, back)?));
                let to = self.pixel((edge(x, radius)?, edge(y, radius)?));
                [fixed(from.0)?, fixed(from.1)?, fixed(to.0)?, fixed(to.1)?]
            }
            Plane::World(map, bits) => {
                let rect = turned([edge(x, back)?, edge(y, back)?, edge(x, radius)?, edge(y, radius)?], turn);
                let corner = |x, y| map.to_fixed((x, y), *bits);
                return Some(Circle(ArcBox::spanned(corner(rect[2], rect[1]), corner(rect[0], rect[1]), corner(rect[0], rect[3]))));
            }
        };
        Some(Circle(match turn {
            Turn::Counterclockwise => ArcBox::around([left, top, right, bottom]),
            Turn::Clockwise => ArcBox::around([left, bottom, right, top]),
        }))
    }
}

/// AngleArc の円の箱。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Circle(pub(super) ArcBox);

#[cfg(test)]
mod tests {
    use super::super::map::{Mode, Side};
    use super::*;

    /// 3 : 2 に縮める写像。
    fn shrunk(graphics: Graphics) -> Mapping {
        let mut map = Mapping::INITIAL;
        map.set_mode(Mode::Anisotropic, (1024, 768));
        map.set_extent(Side::Window, (3, 3)).unwrap();
        map.set_extent(Side::Viewport, (2, 2)).unwrap();
        map.set_graphics(graphics);
        map
    }

    #[test]
    fn spots_keep_the_fraction_only_in_the_advanced_mode() {
        let spot = |graphics| Plane::of(&shrunk(graphics), Bits::Wide).spot((1, 2));
        assert_eq!(spot(Graphics::Compatible), (16, 16));
        assert_eq!(spot(Graphics::Advanced), (11, 21));
    }

    #[test]
    fn boxes_lose_an_edge_only_in_the_compatible_mode() {
        let corner = |graphics| Plane::of(&shrunk(graphics), Bits::Wide).frame([9, 6, 3, 30], Reach::Framed, Turn::Counterclockwise).map(|frame| (frame.oval.b, frame.oval.d));
        assert_eq!(corner(Graphics::Compatible), Some(((32, 64), (80, 304))));
        assert_eq!(corner(Graphics::Advanced), Some(((32, 64), (96, 320))));
    }

    #[test]
    fn a_flat_box_is_kept_only_in_the_advanced_mode() {
        let frame = |graphics| Plane::of(&shrunk(graphics), Bits::Wide).frame([9, 6, 9, 30], Reach::Framed, Turn::Clockwise);
        assert_eq!(frame(Graphics::Compatible), None);
        assert!(frame(Graphics::Advanced).is_some());
    }
}
