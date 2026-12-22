//! 図形の輪郭: 線と曲線でつないだ点の並びと、変換と、塗る先の画素の細かい格子への丸め。
//!
//! 楕円と角の丸い長方形は、四つの曲線と四つの線の輪郭になる (guest/d2dshape.golden の ellipse.*、guest/d2dgeom.golden の shape.*)。

use super::arc::{Arc, raised_quadratic};
use super::cover::{Edges, moved, raised};
use super::flat::{Mark, flattened};
use super::marks::Flags;
use super::matrix::{IDENTITY, Matrix, product};
use super::strip::{diagonal, held, polygon, turned};
use crate::win::cases::D2d1Case;
use crate::win::real::{Double, Real};

#[cfg(kani)]
mod proofs;

/// 点 (横、縦)。
pub(super) type Point = [Real; 2];

/// 輪郭の一つの線。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    /// 点までの直線。
    Line(Point),
    /// 二つの点に引かれて、終わりの点までの三次のベジェ。
    Curve([Point; 3]),
}

/// 一続きの輪郭。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Contour {
    /// 始めの点。
    pub(super) start: Point,
    /// 続く線。
    pub(super) pieces: Vec<Piece>,
    /// 線ごとの旗。閉じる線の旗は最後の線の次。旗を置かない輪郭では空。
    pub(super) marks: Vec<Flags>,
    /// 終わりを始めの点へつなぐか。
    pub(super) closed: bool,
    /// 塗るか。
    pub(super) filled: bool,
}

/// 輪郭を作った形。線を引くときの角と、線の縁の作り方が変わる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// 口が描いた道。
    Path,
    /// 長方形 (縁は渡された順)。
    Rectangle(Edges),
    /// 角の丸い長方形か楕円。縁は小さい順で、半径は辺の半分まで。
    Round(Edges, Point),
}

/// 図形の輪郭の全て。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Outline {
    /// 巻き数が 0 でない所を塗るか。そうでなければ奇数の所を塗る。
    pub(super) winding: bool,
    /// 作った形。
    pub(super) kind: Kind,
    /// 次に足す線の旗。
    pub(super) mark: Flags,
    /// 輪郭の並び。
    pub(super) contours: Vec<Contour>,
}

impl Piece {
    /// 点ごとに `change` した線。
    ///
    /// # 契約
    /// - 後: 種類は変わらず、どの点も `change` の答え @kani(d2d_pieces_change_every_point)
    pub(super) fn map<F: Fn(Point) -> Point>(self, change: F) -> Piece {
        match self {
            Piece::Line(to) => Piece::Line(change(to)),
            Piece::Curve(points) => Piece::Curve(points.map(change)),
        }
    }

    /// 終わりの点。
    ///
    /// # 契約
    /// - 後: 続く線の始めの点 @kani(d2d_pieces_change_every_point)
    ///
    /// 篩型で絞らない: 数はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> [Real; 2])]
    pub(super) const fn last(&self) -> Point {
        match self {
            Piece::Line(to) | Piece::Curve([_, _, to]) => *to,
        }
    }

    /// 点の並び。
    ///
    /// # 契約
    /// - 後: 引く点と終わりの点を順に @kani(d2d_pieces_change_every_point)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self) -> &[[Real; 2]])]
    pub(super) const fn points(&self) -> &[Point] {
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
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn([Real; 4], [Real; 2]) -> [Real; 2])]
pub(super) fn fitting([left, top, right, bottom]: Edges, [across, down]: Point) -> Point {
    let most = |radius: Real, side: Real| if (Real::HALF * side).below(radius) { Real::HALF * side } else { radius };
    [most(across, right - left), most(down, bottom - top)]
}

/// 長方形 `rect` (左、上、右、下) と、辺の半分までの半径 `radii` の、角の丸い輪郭。
///
/// # 契約
/// - 前: 左と上は右と下より大きくない @caller
/// - 後: 左の辺の上の端から時計回りに、角ごとの曲線と辺ごとの線 @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn([Real; 4], [Real; 2]) -> Contour)]
pub(super) fn rounded([left, top, right, bottom]: Edges, [across, down]: Point) -> Contour {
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
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn([Real; 4]) -> [Real; 4])]
pub(super) const fn ordered([left, top, right, bottom]: Edges) -> Edges {
    [left.smaller(right), top.smaller(bottom), left.larger(right), top.larger(bottom)]
}

/// 口が描く輪郭。
impl Outline {
    /// 何も無い輪郭。
    ///
    /// # 契約
    /// - 後: 奇数の所を塗る、線の無い輪郭
    pub(super) const fn empty() -> Outline {
        Outline { winding: false, kind: Kind::Path, mark: Flags::PLAIN, contours: Vec::new() }
    }

    /// 点 `start` から一続きの輪郭を始める。
    ///
    /// # 契約
    /// - 後: 線の無い輪郭が一つ増える @test(sake::guests d2dgeom::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, [Real; 2], bool))]
    pub(super) fn begin(&mut self, start: Point, filled: bool) {
        self.contours.push(Contour { start, pieces: Vec::new(), marks: Vec::new(), closed: false, filled });
    }

    /// 今の輪郭に線 `piece` を足す。
    ///
    /// # 契約
    /// - 前: 輪郭の途中 @caller
    /// - 後: 終わりに、今の旗の線が一つ増える @test(sake::guests d2dgeom::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) fn add(&mut self, piece: Piece) {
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
        Some(contour.pieces.last().map_or(contour.start, Piece::last))
    }

    /// 今の輪郭に三次のベジェを足す。
    ///
    /// # 契約
    /// - 後: 三つの点の曲線が一つ増える @test(sake::guests d2dgeom::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, [Real; 6]))]
    pub(super) fn bend(&mut self, [ax, ay, bx, by, x, y]: [Real; 6]) {
        self.add(Piece::Curve([[ax, ay], [bx, by], [x, y]]));
    }

    /// 今の輪郭に二次のベジェ (引く点と終わりの点) を足す。
    ///
    /// # 契約
    /// - 後: 同じ形の三次のベジェが一つ増える @test(sake::guests d2dgeom::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&mut Self, [[Real; 2]; 2]))]
    pub(super) fn pull(&mut self, points: [Point; 2]) {
        if let Some(at) = self.at() {
            self.add(raised_quadratic(at, points));
        }
    }

    /// 今の輪郭に弧 (D2D1_ARC_SEGMENT の 7 語) を足す。
    ///
    /// # 契約
    /// - 後: [`Arc::pieces`] の線が増える @test(sake::guests d2dgeom::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn(&mut Self, [u32; 7]))]
    pub(super) fn turn(&mut self, [x, y, across, down, angle, sweep, size]: [u32; 7]) {
        let [x, y, across, down, angle] = [x, y, across, down, angle].map(Real::from_bits);
        let arc = Arc { end: [x, y], radii: [across, down], angle, clockwise: sweep != 0, large: size != 0 };
        for piece in self.at().map_or_else(Vec::new, |at| arc.pieces(at)) {
            self.add(piece);
        }
    }

    /// 今の輪郭を終える。
    ///
    /// # 契約
    /// - 後: `closed` なら、今の旗の線で始めの点へつなぎ、始めの点の角を丸めるかも今の旗で決める @test(sake::guests d2dgeom::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) fn end(&mut self, closed: bool) {
        if let Some(contour) = self.contours.last_mut() {
            contour.closed = closed;
            contour.marks.push(self.mark);
            if closed && let Some(first) = contour.marks.first_mut() {
                first.round = self.mark.round;
            }
        }
    }
}

/// 決まった形の輪郭と、その変換。
impl Outline {
    /// 長方形の輪郭。
    ///
    /// # 契約
    /// - 後: 左上から時計回りの、閉じた三つの線 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (写すだけ)
    #[flux_rs::spec(fn([Real; 4]) -> Outline)]
    pub(super) fn rectangle([left, top, right, bottom]: Edges) -> Outline {
        let pieces = [[right, top], [right, bottom], [left, bottom]].map(Piece::Line).to_vec();
        Outline { winding: false, kind: Kind::Rectangle([left, top, right, bottom]), mark: Flags::PLAIN, contours: vec![Contour { start: [left, top], pieces, marks: Vec::new(), closed: true, filled: true }] }
    }

    /// 角の丸い長方形 (長方形と、横と縦の半径) の輪郭。
    ///
    /// # 契約
    /// - 後: 縁を順に並べ、半径を大きさにした [`rounded`] の輪郭 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn([Real; 6]) -> Outline)]
    pub(super) fn rounded([left, top, right, bottom, across, down]: [Real; 6]) -> Outline {
        Outline::curled(ordered([left, top, right, bottom]), [across.abs(), down.abs()])
    }

    /// 楕円 (中心と、横と縦の半径) の輪郭。
    ///
    /// # 契約
    /// - 後: 楕円を囲む長方形の、辺の半分の半径の [`rounded`] の輪郭 @test(sake::guests d2dshape::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn([Real; 4]) -> Outline)]
    pub(super) fn ellipse([x, y, across, down]: [Real; 4]) -> Outline {
        let (across, down) = (across.abs(), down.abs());
        Outline::curled([x - across, y - down, x + across, y + down], [across, down])
    }

    /// 小さい順の縁 `rect` の、半径 `radii` の角の丸い輪郭。
    ///
    /// # 契約
    /// - 後: [`fitting`] の半径の [`rounded`] の輪郭 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn([Real; 4], [Real; 2]) -> Outline)]
    fn curled(rect: Edges, radii: Point) -> Outline {
        let radii = fitting(rect, radii);
        Outline { winding: false, kind: Kind::Round(rect, radii), mark: Flags::PLAIN, contours: vec![rounded(rect, radii)] }
    }

    /// `matrix` で移した輪郭。
    ///
    /// # 契約
    /// - 後: どの点も [`moved`] の点 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (計算するだけ)
    #[flux_rs::spec(fn(&Self, [Real; 6]) -> Outline)]
    pub(super) fn through(&self, matrix: Matrix) -> Outline {
        let contours = self.contours.iter().map(|contour| Contour {
            start: moved(matrix, contour.start),
            pieces: contour.pieces.iter().map(|piece| piece.map(|point| moved(matrix, point))).collect(),
            marks: contour.marks.clone(),
            closed: contour.closed,
            filled: contour.filled,
        });
        Outline { winding: self.winding, kind: self.kind, mark: self.mark, contours: contours.collect() }
    }

    /// 塗らない輪郭も含めて、点の全てが有限か。
    ///
    /// # 契約
    /// - 後: 無限大も NaN も無ければ `true` @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn finite(&self) -> bool {
        self.contours.iter().all(|contour| finite(&[contour.start]) && contour.pieces.iter().all(|piece| finite(piece.points())))
    }

    /// 塗る輪郭の並び。
    ///
    /// # 契約
    /// - 後: 塗らない輪郭は無い @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn filled(&self) -> Vec<&Contour> {
        self.contours.iter().filter(|contour| contour.filled).collect()
    }

    /// 塗る輪郭の点の全て。
    ///
    /// # 契約
    /// - 後: 塗らない輪郭の点は無い @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn points(&self) -> Vec<Point> {
        let mut points = Vec::new();
        for contour in self.filled() {
            points.push(contour.start);
            for piece in &contour.pieces {
                points.extend(piece.points());
            }
        }
        points
    }

    /// 曲線を持つか。
    ///
    /// # 契約
    /// - 後: 塗る輪郭に曲線が一つでもあれば `true` @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn curved(&self) -> bool {
        self.filled().iter().any(|contour| contour.pieces.iter().any(|piece| matches!(piece, Piece::Curve(_))))
    }
}

/// 直線だけの輪郭の点を置ける、画素の座標の大きさの限り。これより遠い線は、この縁で切る。
pub(super) const GUARD: Real = Real::of(524_287.0);
/// 曲線の点を置ける、画素の座標の大きさの限り。
const REACH: Real = Real::of(8_388_608.0);
/// 画素の座標を 1/16 画素にする数。
const GRID: Real = Real::of(16.0);
/// 一画素の半分の、1/16 画素の数。
const MIDDLE: Real = Real::of(8.0);

/// 画素の座標の点を 1/16 画素の格子に置く決まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grid {
    /// 滑らかに塗る点: 半画素引いて切り上げ、7 を足す。
    Smooth,
    /// 滑らかに塗る、遠くで切った線の点: 切り上げて 1 を引く。
    SmoothCut,
    /// 画素ごとに塗る点: 真ん中を整数の画素として切り上げる。
    Whole,
    /// 画素ごとに塗る、半画素引いてある点: 切り上げる。
    Shifted,
}

impl Grid {
    /// 点 `point` の格子の点。
    ///
    /// # 契約
    /// - 後: 決まりごとに切り上げた点 @kani(d2d_grid_points) @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (32 ビットの端で止まる)
    #[flux_rs::spec(fn(Self, [Real; 2]) -> [i32; 2])]
    fn mark(self, point: Point) -> Mark {
        point.map(|at| match self {
            Grid::Smooth => raised(at * GRID - MIDDLE).saturating_add(7),
            Grid::SmoothCut => raised(at * GRID).saturating_sub(1),
            Grid::Whole => raised(at * GRID).saturating_sub(8),
            Grid::Shifted => raised(at * GRID),
        })
    }
}

/// 閉じた線の並び `points` の、一方の向き (`down` なら縦) が [`GUARD`] の中にある部分。
///
/// # 契約
/// - 拒む: 縁を横切る位置の計算があふれれば `WideDrawing`
/// - 後: 外の点を除き、縁を横切る所に点を足した並び @test(sake::guests d2dshape::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Point], bool) -> Result<Vec<Point>, D2d1Case>)]
fn guarded(points: &[Point], down: bool) -> Result<Vec<Point>, D2d1Case> {
    let turned = |[x, y]: Point| if down { [y, x] } else { [x, y] };
    let mut kept = Vec::new();
    for (from, to) in points.iter().zip(points.iter().skip(1).chain(points.first())) {
        let ([a, u], [b, v]) = (turned(*from), turned(*to));
        let bounds = if a.below(b) { [-GUARD, GUARD] } else { [GUARD, -GUARD] };
        for bound in bounds {
            if a.smaller(b).below(bound) && bound.below(a.larger(b)) {
                let other = (u * (bound - b) - v * (bound - a)) / (a - b);
                if !other.is_finite() || !(a - b).is_finite() {
                    return Err(D2d1Case::WideDrawing);
                }
                kept.push(turned([bound, other]));
            }
        }
        if b.abs().at_most(GUARD) {
            kept.push(*to);
        }
    }
    Ok(kept)
}

/// 塗る図形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Figure {
    /// 変換する前の輪郭と、内側から順の変換。
    pub(super) parts: Vec<(Outline, Vec<Matrix>)>,
    /// 巻き数が 0 でない所を塗るか。そうでなければ奇数の所を塗る。
    pub(super) winding: bool,
}

impl Figure {
    /// 一つの輪郭の図形。
    ///
    /// # 契約
    /// - 後: 変換の無い `outline` を、その塗り方で塗る図形
    pub(super) fn of(outline: Outline) -> Figure {
        let winding = outline.winding;
        Figure { parts: vec![(outline, Vec::new())], winding }
    }

    /// 塗る先の画素の座標にある、線の縁の輪郭 `contours` を格子に置いた多角形。`smooth` なら滑らかに塗り、`seen` は塗る先の画素の幅と高さ。
    ///
    /// # 契約
    /// - 拒む: 有限でないか、切る計算があふれるほど遠い点があれば `WideDrawing`
    /// - 後: 輪郭ごとの、曲線を線に分けた多角形。横も縦も [`GUARD`] を超える輪郭は先に線に分けて切る @test(sake::guests d2dstroke::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (遠ければ断る)
    #[flux_rs::spec(fn(Vec<Contour>, bool, [u32; 2]) -> Result<Vec<Vec<[i32; 2]>>, D2d1Case>)]
    pub(super) fn traced(contours: Vec<Contour>, smooth: bool, seen: [u32; 2]) -> Result<Vec<Vec<Mark>>, D2d1Case> {
        let outline = Outline { contours, ..Outline::empty() };
        let stages = (&[][..], IDENTITY);
        let points = outline.points();
        let far = |down: bool| points.iter().any(|point| {
            let [along, _] = turned(*point, down);
            GUARD.below(along.abs())
        });
        if finite(&points) && far(false) && far(true) {
            return fenced(&outline, if smooth { Grid::SmoothCut } else { Grid::Whole });
        }
        let made = if beyond(&points, REACH) && !outline.curved() { straight(&outline, stages, smooth)? } else { bent(&outline, stages, smooth, seen) };
        made.ok_or(D2d1Case::WideDrawing)
    }

    /// 行列 `matrix` の後の、塗る先の格子に置いた多角形。`smooth` なら滑らかに塗り、`seen` は塗る先の画素の幅と高さ。
    ///
    /// # 契約
    /// - 拒む: 曲線の点か、切る計算があふれるほど遠い線は `WideDrawing`
    /// - 後: 塗る輪郭ごとの多角形。直線だけなら掛け合わせた行列で一度に移し、曲線があれば変換を一つずつ掛ける。有限でない点があれば空 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (有限でなければ空)
    #[flux_rs::spec(fn(&Self, [Real; 6], bool, [u32; 2]) -> Result<Vec<Vec<[i32; 2]>>, D2d1Case>)]
    pub(super) fn polygons(&self, matrix: Matrix, smooth: bool, seen: [u32; 2]) -> Result<Vec<Vec<Mark>>, D2d1Case> {
        let mut made = Vec::new();
        for (outline, stages) in &self.parts {
            let placed = if outline.curved() { bent(outline, (stages, matrix), smooth, seen) } else { straight(outline, (stages, matrix), smooth)? };
            let Some(placed) = placed else { return Ok(Vec::new()) };
            made.extend(placed);
        }
        Ok(made)
    }
}

/// 同じ点か (0 は符号によらない)。
///
/// # 契約
/// - 後: 横も縦も同じ値なら `true` @kani(d2d_ordered_rectangles)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn([Real; 2], [Real; 2]) -> bool)]
pub(super) const fn same([x, y]: Point, [across, down]: Point) -> bool {
    x.equals(across) && y.equals(down)
}

/// 点の並びが全て有限か。
///
/// # 契約
/// - 後: 無限大も NaN も無ければ `true` @kani(d2d_ordered_rectangles)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(&[[Real; 2]]) -> bool)]
fn finite(points: &[Point]) -> bool {
    points.iter().flatten().all(|at| at.is_finite())
}

/// 点の並びのどれかが、原点から `most` より遠いか。
///
/// # 契約
/// - 後: 横か縦の大きさが `most` より大きい点があれば `true` @kani(d2d_ordered_rectangles)
///
/// 篩型で絞らない: 数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(&[[Real; 2]], Real) -> bool)]
fn beyond(points: &[Point], most: Real) -> bool {
    points.iter().flatten().any(|at| most.below(at.abs()))
}

/// 塗る先の格子の多角形。有限でない点があれば `None`。
type Laid = Option<Vec<Vec<Mark>>>;

/// 直線だけの輪郭 `outline` を、変換 (内側から順の行列と、最後の行列) の後の格子に置く。
///
/// # 契約
/// - 拒む: [`guarded`] の断る線は `WideDrawing`
/// - 後: 滑らかなら掛け合わせた行列の点。画素ごとなら、図形の変換の後で、移動から半画素引いた最後の行列の点。遠い輪郭は [`GUARD`] で切る @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (有限でなければ `None`)
#[flux_rs::spec(fn(&Outline, (&[[Real; 6]], [Real; 6]), bool) -> Result<Laid, D2d1Case>)]
fn straight(outline: &Outline, (stages, last): (&[Matrix], Matrix), smooth: bool) -> Result<Laid, D2d1Case> {
    let own = stages.iter().copied().reduce(product);
    let whole = own.map_or(last, |own| product(own, last));
    let shapes: Vec<Vec<Point>> = outline.filled().into_iter().map(|contour| {
        core::iter::once(contour.start).chain(contour.pieces.iter().map(Piece::last)).collect()
    }).collect();
    let through = |points: &[Point], matrix: Matrix| -> Vec<Point> { points.iter().map(|point| moved(matrix, *point)).collect() };
    let placed: Vec<Vec<Point>> = shapes.iter().map(|points| through(points, whole)).collect();
    if !placed.iter().all(|points| finite(points)) {
        return Ok(None);
    }
    let marks = |points: Vec<Point>, grid: Grid| -> Vec<Mark> { points.into_iter().map(|point| grid.mark(point)).collect() };
    if placed.iter().any(|points| beyond(points, REACH)) {
        let cut = placed.iter().map(|points| {
            Ok(marks(guarded(&guarded(points, true)?, false)?, if smooth { Grid::SmoothCut } else { Grid::Whole }))
        });
        return cut.collect::<Result<_, _>>().map(Some);
    }
    if smooth {
        return Ok(Some(placed.into_iter().map(|points| marks(points, Grid::Smooth)).collect()));
    }
    let own: Vec<Vec<Point>> = shapes.into_iter().map(|points| own.map_or_else(|| points.clone(), |own| through(&points, own))).collect();
    let far = placed.iter().any(|points| beyond(points, GUARD));
    let [xx, xy, yx, yy, x, y] = last;
    let (last, grid) = if far { (last, Grid::Whole) } else { ([xx, xy, yx, yy, x - Real::HALF, y - Real::HALF], Grid::Shifted) };
    Ok(Some(own.iter().map(|points| marks(through(points, last), grid)).collect()))
}

/// 塗る先の画素の座標の輪郭 `outline` を、曲線を先に線に分けてから [`GUARD`] で切り、決まり `grid` の格子に置いた多角形。
///
/// # 契約
/// - 拒む: [`guarded`] の断る線は `WideDrawing`
/// - 後: 塗る輪郭ごとの、縦、横の順に切った多角形 @test(sake::guests d2dedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Outline, Grid) -> Result<Vec<Vec<[i32; 2]>>, D2d1Case>)]
fn fenced(outline: &Outline, grid: Grid) -> Result<Vec<Vec<Mark>>, D2d1Case> {
    outline.filled().into_iter().map(|contour| {
        Ok(guarded(&guarded(&polygon(contour), true)?, false)?.into_iter().map(|point| grid.mark(point)).collect())
    }).collect()
}

/// 曲線のある輪郭 `outline` を、変換 (内側から順の行列と、最後の行列) の後の格子に置く。
///
/// # 契約
/// - 拒む: 有限でない点か、切れない遠い輪郭があれば `None`
/// - 後: 変換を一つずつ掛けた点を格子に置き、曲線を [`flattened`] の線に分けた多角形。[`REACH`] より遠い輪郭は先に [`held`] で切り、切れなければ `None` @test(sake::guests d2dgeom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (有限でなければ `None`)
#[flux_rs::spec(fn(&Outline, (&[[Real; 6]], [Real; 6]), bool, [u32; 2]) -> Laid)]
fn bent(outline: &Outline, (stages, last): (&[Matrix], Matrix), smooth: bool, seen: [u32; 2]) -> Laid {
    let mut placed = outline.clone();
    for matrix in stages.iter().chain(core::iter::once(&last)) {
        placed = placed.through(*matrix);
    }
    let points = placed.points();
    if !finite(&points) {
        return None;
    }
    let wide = beyond(&points, REACH);
    let cut = if smooth { Grid::SmoothCut } else { Grid::Whole };
    if wide && diagonal(&points, REACH) {
        return fenced(&placed, cut).ok();
    }
    if wide {
        placed.contours = held(placed.contours, REACH);
        if beyond(&placed.points(), REACH + REACH) {
            return None;
        }
    }
    let grid = if smooth && !wide { Grid::Smooth } else { cut };
    let edge = if smooth { 8 } else { 0 };
    let [right, bottom] = seen.map(|side| side.min(i32::MAX.cast_unsigned()).cast_signed().saturating_mul(16).saturating_add(edge));
    let polygons = placed.filled().into_iter().map(|contour| {
        let mut at = grid.mark(contour.start);
        let mut points = vec![at];
        for piece in &contour.pieces {
            match piece {
                Piece::Line(to) => points.push(grid.mark(*to)),
                Piece::Curve([first, second, to]) => points.extend(flattened([at, grid.mark(*first), grid.mark(*second), grid.mark(*to)], [edge, edge, right, bottom])),
            }
            at = points.last().copied().unwrap_or(at);
        }
        points
    });
    Some(polygons.collect())
}
