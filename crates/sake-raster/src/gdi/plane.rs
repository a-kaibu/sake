//! 論理の座標から装置の座標への、点と箱の写し方。写像と DC のモードで決まる (guest/pathmap.golden)。
//!
//! GM_COMPATIBLE では点を画素へ丸め、GM_ADVANCED では点を 28.4 のまま残す。箱は、GM_ADVANCED か、世界の変換を使ったことのある DC
//! ([`Mapping::worn`]) では右と下の縁まで入り、そうでなければ右と下の画素を除く (guest/pathstate.golden)。

use super::arc::{ArcBox, Reach, Turn};
use super::figure::{Spot, whole};
use super::map::{Bits, Graphics, Mapping};
use super::region::Area;
use crate::geom::{Point, Size};

mod inside;

/// 点の写し方。
#[derive(Clone, Copy, Debug)]
pub enum Plane {
    /// 画素の平行移動 (GM_COMPATIBLE で伸縮の無い写像)。
    Shift(Point<i64>),
    /// 点ごとに画素へ丸める写像 (GM_COMPATIBLE)。
    Pixels(Mapping, Bits),
    /// 箱が右と下の縁まで入る写像 (GM_ADVANCED か、世界の変換を使ったことのある DC)。
    World(Mapping, Bits, Grain),
}

/// 図形の箱を決める、対角の二つの論理の点。どちらがどの角でもよいので、順は意味を持たない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corners(pub Point<i32>, pub Point<i32>);

/// 点を丸める単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grain {
    /// 画素 (GM_COMPATIBLE)。
    Pixel,
    /// 1/16 画素 (GM_ADVANCED)。
    Sixteenth,
}

/// 図形の箱: 角度と角の比を測る論理の矩形と、装置の箱。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// 論理の矩形 `[左, 上, 右, 下]`。左右と上下の順は装置の箱に合わせる。
    pub(super) rect: [i32; 4],
    /// Rectangle の装置の箱。
    pub(super) edges: ArcBox,
    /// 曲線の図形の装置の箱。
    pub(super) oval: ArcBox,
    /// 箱の取り方。楕円の点の出し方が変わる。
    pub(super) boxing: Boxing,
}

/// 装置の箱の取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Boxing {
    /// 写像の平行四辺形。
    Mapped,
    /// 画素の箱 (GM_COMPATIBLE) の矩形と取り方と向き。
    Pixels(Area, Reach, Turn),
    /// 太い PS_INSIDEFRAME のペンの中心線が通る、28.4 の `[左, 上, 右, 下]` と向き。
    Inside([i32; 4], Turn),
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
        let boxed = |reach| ArcBox::new(reach, [area.left, area.top, area.right, area.bottom], turn);
        Some(Frame { rect: turned(rect, turn), edges: boxed(Reach::Framed), oval: boxed(reach), boxing: Boxing::Pixels(area, reach, turn) })
    }
}

impl Frame {
    /// 枠を引かない曲線の図形の箱が、幅か高さが 1 画素で裏返るか。その図形は何も記録しない (guest/pathbare.golden)。
    pub(super) const fn inverted(&self) -> bool {
        match self.boxing {
            Boxing::Pixels(area, Reach::Filled, _) => area.right.saturating_sub(area.left) == 1 || area.bottom.saturating_sub(area.top) == 1,
            Boxing::Pixels(_, Reach::Framed, _) | Boxing::Inside(..) | Boxing::Mapped => false,
        }
    }
}

impl Plane {
    /// 写像 `map` の下で線と図形を記録するときの写し方。
    #[must_use]
    pub fn of(map: &Mapping, bits: Bits) -> Plane {
        let mut settled = *map;
        settled.settle();
        match (map.graphics(), map.shift()) {
            (Graphics::Advanced, _) => Plane::World(settled, bits, Grain::Sixteenth),
            (Graphics::Compatible, _) if map.worn() => Plane::World(settled, bits, Grain::Pixel),
            (Graphics::Compatible, Some(by)) => Plane::Shift(by),
            (Graphics::Compatible, None) => Plane::Pixels(settled, bits),
        }
    }

    /// 画素の点。
    fn pixel(&self, at: Point<i32>) -> Point<i64> {
        match self {
            Plane::Shift(by) => Point { x: i64::from(at.x).saturating_add(by.x), y: i64::from(at.y).saturating_add(by.y) },
            Plane::Pixels(map, bits) | Plane::World(map, bits, _) => {
                let Point { x, y } = map.to_device(at, *bits);
                Point { x: i64::from(x), y: i64::from(y) }
            }
        }
    }

    /// 論理の点の 28.4 の点。
    ///
    /// # 契約
    /// - 後: GM_COMPATIBLE なら画素の点、GM_ADVANCED なら 1/16 画素へ丸めた点 @test(spots_keep_the_fraction_only_in_the_advanced_mode)
    #[must_use]
    pub fn spot(&self, at: Point<i32>) -> Spot {
        match self {
            Plane::World(map, bits, Grain::Sixteenth) => map.to_fixed(at, *bits),
            Plane::Shift(..) | Plane::Pixels(..) | Plane::World(_, _, Grain::Pixel) => whole(self.pixel(at)),
        }
    }

    /// 論理の対角の二点 `corners` (どの順でもよい) の図形の箱。右と下の画素を除く写像で幅か高さが 0 画素なら `None`。
    ///
    /// # 契約
    /// - 後: 縁まで入る写像 ([`Plane::World`]) なら角を写した平行四辺形、他の写像なら右と下の画素を除いた箱 @test(boxes_lose_an_edge_only_in_the_compatible_mode)
    #[must_use]
    pub fn frame(&self, corners: Corners, reach: Reach, turn: Turn) -> Option<Frame> {
        if let Plane::World(map, _, grain) = self {
            // GM_COMPATIBLE では、ページの写像が裏返す軸も装置の小さい側から並べる。
            let (flipped, upturned) = if *grain == Grain::Pixel { map.page_mirrors() } else { (false, false) };
            let along = |from: i32, to: i32, mirrored: bool| if mirrored { (from.max(to), from.min(to)) } else { (from.min(to), from.max(to)) };
            let Corners(Point { x: x0, y: y0 }, Point { x: x1, y: y1 }) = corners;
            let ((left, right), (top, bottom)) = (along(x0, x1, flipped), along(y0, y1, upturned));
            let rect = turned([left, top, right, bottom], turn);
            let [left, top, right, bottom] = rect;
            let edges = ArcBox::spanned(self.spot(Point { x: right, y: top }), self.spot(Point { x: left, y: top }), self.spot(Point { x: left, y: bottom }));
            let oval = match reach {
                Reach::Framed => edges,
                Reach::Filled => edges.grown(),
            };
            return Some(Frame { rect, edges, oval, boxing: Boxing::Mapped });
        }
        let Corners(one, other) = corners;
        let (from, to) = (self.pixel(one), self.pixel(other));
        let ((left, right), (l, r)) = ordered((one.x, from.x), (other.x, to.x));
        let ((top, bottom), (t, b)) = ordered((one.y, from.y), (other.y, to.y));
        Frame::on_pixels([left, top, right, bottom], Area { left: l, top: t, right: r, bottom: b }, reach, turn)
    }

    /// 論理の中心 `center`、半径 `radius` の円の箱 (AngleArc)。向きは論理の座標の `turn`。端が 32 ビットに入らなければ `None`。
    ///
    /// # 契約
    /// - 後: 箱は端の点をそのまま結び、右と下の画素も除かない。28.4 にすると 32 ビットに入らない端は折り返す @test(super::figure::tests::angle_arcs_match_the_measured_paths)
    #[must_use]
    pub(super) fn circle(&self, Point { x, y }: Point<i32>, radius: i64, turn: Turn) -> Option<Circle> {
        let edge = |center: i32, reach: i64| i32::try_from(i64::from(center).saturating_add(reach)).ok();
        let fixed = |at: i64| i32::try_from(at).ok().map(|at| i64::from(at.wrapping_mul(16)));
        let back = radius.saturating_neg();
        let [left, top, right, bottom] = match self {
            Plane::Shift(..) => {
                let Point { x, y } = self.pixel(Point { x, y });
                let across = [fixed(x.saturating_add(back))?, fixed(x.saturating_add(radius))?];
                let down = [fixed(y.saturating_add(back))?, fixed(y.saturating_add(radius))?];
                [across[0], down[0], across[1], down[1]]
            }
            Plane::Pixels(..) => {
                let from = self.pixel(Point { x: edge(x, back)?, y: edge(y, back)? });
                let to = self.pixel(Point { x: edge(x, radius)?, y: edge(y, radius)? });
                [fixed(from.x)?, fixed(from.y)?, fixed(to.x)?, fixed(to.y)?]
            }
            Plane::World(..) => {
                let [left, top, right, bottom] = turned([edge(x, back)?, edge(y, back)?, edge(x, radius)?, edge(y, radius)?], turn);
                return Some(Circle(ArcBox::spanned(self.spot(Point { x: right, y: top }), self.spot(Point { x: left, y: top }), self.spot(Point { x: left, y: bottom }))));
            }
        };
        Some(Circle(match turn {
            Turn::Counterclockwise => ArcBox::around([left, top, right, bottom]),
            Turn::Clockwise => ArcBox::around([left, bottom, right, top]),
        }))
    }
}

/// PatBlt が塗る形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Patch {
    /// 画素の矩形。右と下の縁は入らない。
    Upright(Area),
    /// 28.4 の走査で塗る平行四辺形の角。
    Slanted([Spot; 4]),
}

impl Patch {
    /// 論理の点 `at` から大きさ `size` (負なら点の反対の側) の、写像 `map` の下の PatBlt の形。
    ///
    /// # 契約
    /// - 後: 回転も傾けも無ければ、二つの角をそれぞれ画素へ写した矩形で、写して向きが逆になる軸は小さい側から大きい側まで。他は DC のモードによらず、三つの角を 1/16 画素へ写した平行四辺形 @test(a_slanted_patch_closes_from_three_corners) @test(sake::guests patworld::the_default_host_matches_windows) @test(sake::guests mapdraw::the_default_host_matches_windows)
    #[must_use]
    pub fn of(map: &Mapping, bits: Bits, Point { x, y }: Point<i32>, Size { width, height }: Size<i32>) -> Patch {
        let mut map = *map;
        map.settle();
        let (right, bottom) = (x.wrapping_add(width), y.wrapping_add(height));
        if map.upright() {
            let plane = Plane::Pixels(map, bits);
            let (from, to) = (plane.pixel(Point { x, y }), plane.pixel(Point { x: right, y: bottom }));
            return Patch::Upright(Area { left: from.x.min(to.x), top: from.y.min(to.y), right: from.x.max(to.x), bottom: from.y.max(to.y) });
        }
        let ArcBox { a, b, c, d, .. } = ArcBox::spanned(map.to_fixed(Point { x: right, y }, bits), map.to_fixed(Point { x, y }, bits), map.to_fixed(Point { x, y: bottom }, bits));
        Patch::Slanted([b, a, d, c])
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
        map.set_mode(Mode::Anisotropic, Size { width: 1024, height: 768 });
        map.set_extent(Side::Window, Size { width: 3, height: 3 }).unwrap();
        map.set_extent(Side::Viewport, Size { width: 2, height: 2 }).unwrap();
        map.set_graphics(graphics);
        map
    }

    /// guest/patworld.golden の value の 4 番目の変換。四つ目の角を写すと (328, 312) になる。
    #[test]
    fn a_slanted_patch_closes_from_three_corners() {
        for graphics in [Graphics::Advanced, Graphics::Compatible] {
            let mut map = Mapping::INITIAL;
            map.set_graphics(Graphics::Advanced);
            assert!(map.set_world([1.7, 0.3, -0.4, 1.9, 5.0, 1.0]));
            map.set_graphics(graphics);
            assert_eq!(Patch::of(&map, Bits::Narrow, Point { x: 2, y: 2 }, Size { width: 9, height: 6 }), Patch::Slanted([(122, 86), (366, 130), (327, 313), (83, 269)]));
        }
    }

    #[test]
    fn spots_keep_the_fraction_only_in_the_advanced_mode() {
        let spot = |graphics| Plane::of(&shrunk(graphics), Bits::Wide).spot(Point { x: 1, y: 2 });
        assert_eq!(spot(Graphics::Compatible), (16, 16));
        assert_eq!(spot(Graphics::Advanced), (11, 21));
    }

    #[test]
    fn boxes_lose_an_edge_only_in_the_compatible_mode() {
        let corner = |graphics| Plane::of(&shrunk(graphics), Bits::Wide).frame(Corners(Point { x: 9, y: 6 }, Point { x: 3, y: 30 }), Reach::Framed, Turn::Counterclockwise).map(|frame| (frame.oval.b, frame.oval.d));
        assert_eq!(corner(Graphics::Compatible), Some(((32, 64), (80, 304))));
        assert_eq!(corner(Graphics::Advanced), Some(((32, 64), (96, 320))));
    }

    #[test]
    fn a_flat_box_is_kept_only_in_the_advanced_mode() {
        let frame = |graphics| Plane::of(&shrunk(graphics), Bits::Wide).frame(Corners(Point { x: 9, y: 6 }, Point { x: 9, y: 30 }), Reach::Framed, Turn::Clockwise);
        assert_eq!(frame(Graphics::Compatible), None);
        assert!(frame(Graphics::Advanced).is_some());
    }
}
