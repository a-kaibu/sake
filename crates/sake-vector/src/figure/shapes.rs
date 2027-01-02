//! 矩形、角の丸い矩形などの輪郭を作る。

use sake_geom::FillRule;
use sake_num::{Absent, OrAbsent as _};
use crate::arc::{Arc, raised_quadratic};
use crate::cover::Edges;
use crate::marks::Flags;
use crate::real::{Double, Real};
use super::{Contour, Kind, Outline, Piece, Point};

impl Piece {
    /// 点ごとに `change` した線。
    ///
    /// # 契約
    /// - 後: 種類は変わらず、どの点も `change` の答え @kani(d2d_pieces_change_every_point)
    #[must_use]
    pub fn map<F: Fn(Point) -> Point>(self, change: F) -> Piece {
        match self {
            Piece::Line(to) => Piece::Line(change(to)),
            Piece::Curve(points) => Piece::Curve(points.map(change)),
        }
    }

    /// 終わりの点。
    ///
    /// # 契約
    /// - 後: 続く線の始めの点 @kani(d2d_pieces_change_every_point)
    #[must_use]
    pub const fn last(&self) -> Point {
        match self {
            Piece::Line(to) | Piece::Curve([_, _, to]) => *to,
        }
    }

    /// 点の並び。
    ///
    /// # 契約
    /// - 後: 引く点と終わりの点を順に @kani(d2d_pieces_change_every_point)
    #[must_use]
    pub const fn points(&self) -> &[Point] {
        match self {
            Piece::Line(to) => core::slice::from_ref(to),
            Piece::Curve(points) => points,
        }
    }
}

/// 角の丸い長方形の、丸い角の曲線が角の点から離れる割合 (1 - 円に近いベジェの定数)。
const INNER: Double = Double::from_bits(0x3FDC_A75D_DD59_6BBC);

/// 長方形 `rect` に入るように、半径 `radii` を縮めた半径。
///
/// # 契約
/// - 後: 辺の半分より大きい半径は辺の半分 @kani(d2d_radii_fit_sides)
#[must_use]
pub fn fitting([left, top, right, bottom]: Edges, [across, down]: Point) -> Point {
    let most = |radius: Real, side: Real| if (Real::HALF * side).below(radius) { Real::HALF * side } else { radius };
    [most(across, right - left), most(down, bottom - top)]
}

/// 長方形 `rect` (左、上、右、下) と、辺の半分までの半径 `radii` の、角の丸い輪郭。
///
/// # 契約
/// - 前: 左と上は右と下より大きくない @caller
/// - 後: 左の辺の上の端から時計回りに、角ごとの曲線と辺ごとの線 @test(sake::guests d2dgeom::the_default_host_matches_windows)
#[must_use]
pub fn rounded([left, top, right, bottom]: Edges, [across, down]: Point) -> Contour {
    let [x, y] = [across, down].map(|radius| (Double::of(radius) * INNER).real());
    let corner = |a: Point, b: Point, c: Point| Piece::Curve([a, b, c]);
    let pieces = vec![
        corner([left, top + y], [left + x, top], [left + across, top]),
        Piece::Line([right - across, top]),
        corner([right - x, top], [right, top + y], [right, top + down]),
        Piece::Line([right, bottom - down]),
        corner([right, bottom - y], [right - x, bottom], [right - across, bottom]),
        Piece::Line([left + across, bottom]),
        corner([left + x, bottom], [left, bottom - y], [left, bottom - down]),
    ];
    Contour { start: [left, top + down], pieces, marks: Vec::new(), closed: true, filled: true }
}

/// 左と上が右と下より大きくないように並べた長方形。
///
/// # 契約
/// - 後: 逆さまの向きの二つの縁を入れ替えた長方形 @kani(d2d_ordered_rectangles)
#[must_use]
pub const fn ordered([left, top, right, bottom]: Edges) -> Edges {
    [left.smaller(right), top.smaller(bottom), left.larger(right), top.larger(bottom)]
}

/// 口が描く輪郭。
impl Outline {
    /// 何も無い輪郭。
    #[must_use]
    pub const fn empty() -> Outline {
        Outline { rule: FillRule::Alternate, kind: Kind::Path, mark: Flags::PLAIN, contours: Vec::new() }
    }

    /// 点 `start` から一続きの輪郭を始める。
    ///
    /// # 契約
    /// - 後: 線の無い輪郭が一つ増える @test(sake::guests d2dgeom::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, [Real; 2], bool))]
    pub fn begin(&mut self, start: Point, filled: bool) {
        self.contours.push(Contour { start, pieces: Vec::new(), marks: Vec::new(), closed: false, filled });
    }

    /// 今の輪郭に線 `piece` を足す。
    ///
    /// # 契約
    /// - 前: 輪郭の途中 @caller
    /// - 後: 終わりに、今の旗の線が一つ増える @test(sake::guests d2dgeom::the_default_host_matches_windows)
    pub fn add(&mut self, piece: Piece) {
        if let Some(contour) = self.contours.last_mut() {
            contour.pieces.push(piece);
            contour.marks.push(self.mark);
        }
    }

    /// 今の輪郭の終わりの点。
    ///
    /// # 契約
    /// - 拒む: 輪郭が無ければ `None`
    /// - 後: 最後の線の終わりの点。線が無ければ始めの点 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn at(&self) -> Option<Point> {
        let contour = self.contours.last()?;
        Some(contour.pieces.last().map(Piece::last).absent(Absent::Empty, contour.start))
    }

    /// 今の輪郭に三次のベジェを足す。
    ///
    /// # 契約
    /// - 後: 三つの点の曲線が一つ増える @test(sake::guests d2dgeom::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, [Real; 6]))]
    pub fn bend(&mut self, [ax, ay, bx, by, x, y]: [Real; 6]) {
        self.add(Piece::Curve([[ax, ay], [bx, by], [x, y]]));
    }

    /// 今の輪郭に二次のベジェ (引く点と終わりの点) を足す。
    ///
    /// # 契約
    /// - 後: 同じ形の三次のベジェが一つ増える @test(sake::guests d2dgeom::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, [[Real; 2]; 2]))]
    pub fn pull(&mut self, points: [Point; 2]) {
        if let Some(at) = self.at() {
            self.add(raised_quadratic(at, points));
        }
    }

    /// 今の輪郭に弧 (D2D1_ARC_SEGMENT の 7 語) を足す。
    ///
    /// # 契約
    /// - 後: [`Arc::pieces`] の線が増える @test(sake::guests d2dgeom::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, [u32; 7]))]
    pub fn turn(&mut self, words: [u32; 7]) {
        let [x, y, across, down, angle, sweep, size] = words;
        let [x, y, across, down, angle] = [x, y, across, down, angle].map(Real::from_bits);
        let arc = Arc { end: [x, y], radii: [across, down], angle, clockwise: sweep != 0, large: size != 0 };
        for piece in self.at().map(|at| arc.pieces(at)).absent_with(Absent::Unset, Vec::new) {
            self.add(piece);
        }
    }

    /// 今の輪郭を終える。
    ///
    /// # 契約
    /// - 後: `closed` なら、今の旗の線で始めの点へつなぎ、始めの点の角を丸めるかも今の旗で決める @test(sake::guests d2dgeom::the_default_host_matches_windows)
    pub fn end(&mut self, closed: bool) {
        if let Some(contour) = self.contours.last_mut() {
            contour.closed = closed;
            contour.marks.push(self.mark);
            if closed && let Some(first) = contour.marks.first_mut() {
                first.round = self.mark.round;
            }
        }
    }
}
