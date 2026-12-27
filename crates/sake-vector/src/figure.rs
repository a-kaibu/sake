//! 図形の輪郭: 線と曲線でつないだ点の並びと、変換と、塗る先の画素の細かい格子への丸め。
//!
//! 楕円と角の丸い長方形は、四つの曲線と四つの線の輪郭になる (guest/d2dshape.golden の ellipse.*、guest/d2dgeom.golden の shape.*)。

use sake_save::Save;
use super::cover::{Edges, moved};
use super::marks::Flags;
use super::matrix::Matrix;
use crate::real::Real;
use self::fence::finite;

#[cfg(kani)]
use self::fence::{GRID, Grid, beyond};
mod shapes;
mod fence;
pub use shapes::{fitting, rounded, ordered};
pub use fence::{GUARD, Figure, same};

#[cfg(kani)]
mod proofs;

/// 点 (横、縦)。
pub type Point = [Real; 2];

/// 輪郭の一つの線。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Piece {
    /// 点までの直線。
    #[save(1)]
    Line(#[save(1)] Point),
    /// 二つの点に引かれて、終わりの点までの三次のベジェ。
    #[save(2)]
    Curve(#[save(1)] [Point; 3]),
}

/// 一続きの輪郭。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Contour {
    /// 始めの点。
    #[save(1)]
    pub start: Point,
    /// 続く線。
    #[save(2)]
    pub pieces: Vec<Piece>,
    /// 線ごとの旗。閉じる線の旗は最後の線の次。旗を置かない輪郭では空。
    #[save(3)]
    pub marks: Vec<Flags>,
    /// 終わりを始めの点へつなぐか。
    #[save(4)]
    pub closed: bool,
    /// 塗るか。
    #[save(5)]
    pub filled: bool,
}

/// 輪郭を作った形。線を引くときの角と、線の縁の作り方が変わる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// 口が描いた道。
    #[save(1)]
    Path,
    /// 長方形 (縁は渡された順)。
    #[save(2)]
    Rectangle(#[save(1)] Edges),
    /// 角の丸い長方形か楕円。縁は小さい順で、半径は辺の半分まで。
    #[save(3)]
    Round(#[save(1)] Edges, #[save(2)] Point),
    /// DrawLine の一本の線。両端が平らか角なら、道の線と違って一つの長い四角形にする。
    #[save(4)]
    Segment,
}

/// 図形の輪郭の全て。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Outline {
    /// 巻き数が 0 でない所を塗るか。そうでなければ奇数の所を塗る。
    #[save(1)]
    pub winding: bool,
    /// 作った形。
    #[save(2)]
    pub kind: Kind,
    /// 次に足す線の旗。
    #[save(3)]
    pub mark: Flags,
    /// 輪郭の並び。
    #[save(4)]
    pub contours: Vec<Contour>,
}

/// 決まった形の輪郭と、その変換。
impl Outline {
    /// 長方形の輪郭。
    ///
    /// # 契約
    /// - 後: 左上から時計回りの、閉じた三つの線 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    pub fn rectangle([left, top, right, bottom]: Edges) -> Outline {
        let pieces = [[right, top], [right, bottom], [left, bottom]].map(Piece::Line).to_vec();
        Outline { winding: false, kind: Kind::Rectangle([left, top, right, bottom]), mark: Flags::PLAIN, contours: vec![Contour { start: [left, top], pieces, marks: Vec::new(), closed: true, filled: true }] }
    }

    /// 点 `from` から `to` への、閉じない一本の線の輪郭。
    ///
    /// # 契約
    /// - 後: 線の一つの開いた輪郭 @test(sake::guests d2dline::the_default_host_matches_windows)
    #[must_use]
    pub fn segment(from: Point, to: Point) -> Outline {
        let contour = Contour { start: from, pieces: vec![Piece::Line(to)], marks: vec![Flags::PLAIN; 2], closed: false, filled: false };
        Outline { winding: false, kind: Kind::Segment, mark: Flags::PLAIN, contours: vec![contour] }
    }

    /// 長方形の全ての、巻き数で塗る輪郭 (重なる所は一度だけ塗る)。
    ///
    /// # 契約
    /// - 後: 長方形ごとの閉じた線。全て同じ向き @test(sake::guests d2dtext::the_default_host_matches_windows)
    #[must_use]
    pub fn rectangles(rects: &[Edges]) -> Outline {
        let contours = rects.iter().flat_map(|&rect| Outline::rectangle(rect).contours).collect();
        Outline { winding: true, kind: Kind::Path, mark: Flags::PLAIN, contours }
    }

    /// 角の丸い長方形 (長方形と、横と縦の半径) の輪郭。
    ///
    /// # 契約
    /// - 後: 縁を順に並べ、半径を大きさにした [`rounded`] の輪郭 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    #[must_use]
    pub fn rounded([left, top, right, bottom, across, down]: [Real; 6]) -> Outline {
        Outline::curled(ordered([left, top, right, bottom]), [across.abs(), down.abs()])
    }

    /// 楕円 (中心と、横と縦の半径) の輪郭。
    ///
    /// # 契約
    /// - 後: 楕円を囲む長方形の、辺の半分の半径の [`rounded`] の輪郭 @test(sake::guests d2dshape::the_default_host_matches_windows)
    #[must_use]
    pub fn ellipse([x, y, across, down]: [Real; 4]) -> Outline {
        let (across, down) = (across.abs(), down.abs());
        Outline::curled([x - across, y - down, x + across, y + down], [across, down])
    }

    /// 小さい順の縁 `rect` の、半径 `radii` の角の丸い輪郭。
    ///
    /// # 契約
    /// - 後: [`fitting`] の半径の [`rounded`] の輪郭 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    fn curled(rect: Edges, radii: Point) -> Outline {
        let radii = fitting(rect, radii);
        Outline { winding: false, kind: Kind::Round(rect, radii), mark: Flags::PLAIN, contours: vec![rounded(rect, radii)] }
    }

    /// `matrix` で移した輪郭。
    ///
    /// # 契約
    /// - 後: どの点も [`moved`] の点 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    #[must_use]
    pub fn through(&self, matrix: Matrix) -> Outline {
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
    #[must_use]
    pub fn finite(&self) -> bool {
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

#[cfg(test)]
mod tests;
