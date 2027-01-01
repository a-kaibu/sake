//! 道へ線とベジエを足し、図形を区切る (guest/gdippthb.golden)。

use super::{BEZIER, CLOSE, LINE, Node, Path, START};
use crate::Point;
use crate::status::Status;
use super::arc::Arc;
use sake_vector::real::Real;

impl Path {
    /// 次に足す点から新しい図形を始める (GdipStartPathFigure)。
    ///
    /// # 契約
    /// - 後: 点は変わらず、次の [`Path::join`] は図形を始める @proptest(sake_gdiplus_rules::path::tests::a_started_figure_begins_anew)
    pub const fn start_figure(&mut self) {
        self.fresh = true;
    }

    /// 終わりの図形を閉じる (GdipClosePathFigure)。
    ///
    /// # 契約
    /// - 後: 点があれば終わりの点は閉じる印を持つ @proptest(sake_gdiplus_rules::path::tests::a_closed_path_starts_the_next_figure)
    pub fn close_figure(&mut self) {
        if let Some(last) = self.nodes.last_mut() {
            last.kind |= CLOSE;
        }
    }

    /// 全ての図形を閉じる (GdipClosePathFigures)。
    ///
    /// # 契約
    /// - 後: どの図形の終わりの点も閉じる印を持つ @proptest(sake_gdiplus_rules::path::tests::closing_all_closes_every_figure)
    pub fn close_figures(&mut self) {
        let mut ends = true;
        for node in self.nodes.iter_mut().rev() {
            if ends {
                node.kind |= CLOSE;
            }
            ends = node.kind & super::KIND == START;
        }
    }

    /// 開いた図形があればその続きに、無ければ新しい図形として、`points` を種類 `kind` で足す。
    /// 続きに足すときは、始めの点が今の終わりの点と同じなら重ねず、違えば直線で結ぶ。
    pub(super) fn join(&mut self, points: &[Point], kind: u8) {
        let Some((first, rest)) = points.split_first() else { return };
        let last = self.nodes.last().filter(|last| !self.fresh && last.kind & CLOSE == 0);
        match last {
            None => self.nodes.push(Node { at: *first, kind: START }),
            Some(last) if last.at.x.equals(first.x) && last.at.y.equals(first.y) => {}
            Some(_) => self.nodes.push(Node { at: *first, kind: LINE }),
        }
        self.nodes.extend(rest.iter().map(|at| Node { at: *at, kind }));
        self.fresh = false;
    }

    /// 点を直線で結んで足す (GdipAddPathLine2)。
    ///
    /// # 契約
    /// - 後: 点が無ければ InvalidParameter で変わらず、他は続きの直線 @proptest(sake_gdiplus_rules::path::tests::lines_keep_their_points)
    #[must_use]
    pub fn add_lines(&mut self, points: &[Point]) -> Status {
        if points.is_empty() {
            return Status::InvalidParameter;
        }
        self.join(points, LINE);
        Status::Ok
    }

    /// 三次ベジエの並びを足す (GdipAddPathBeziers)。
    ///
    /// # 契約
    /// - 後: 点の数が 4 以上で 3 の倍数より 1 多くなければ InvalidParameter で変わらず、他は続きのベジエ @proptest(sake_gdiplus_rules::path::tests::beziers_come_in_threes)
    #[must_use]
    pub fn add_beziers(&mut self, points: &[Point]) -> Status {
        if points.len() < 4 || points.len() % 3 != 1 {
            return Status::InvalidParameter;
        }
        self.join(points, BEZIER);
        Status::Ok
    }

    /// 楕円の弧を足す (GdipAddPathArc)。
    ///
    /// # 契約
    /// - 後: 幅か高さが空なら InvalidParameter で変わらず、他は [`Arc::points`] のベジエを続きに足し、1 周以上なら閉じる @proptest(sake_gdiplus_rules::path::tests::a_pie_starts_at_the_center)
    #[must_use]
    pub fn add_arc(&mut self, arc: &Arc) -> Status {
        let Some(points) = arc.points() else { return Status::InvalidParameter };
        self.join(&points, BEZIER);
        if arc.closes() {
            self.close_figure();
        }
        Status::Ok
    }

    /// 中心から始まる扇形を足す (GdipAddPathPie)。
    ///
    /// # 契約
    /// - 後: 中心、弧、閉じる印の図形。幅か高さが空なら中心だけを足して InvalidParameter (実機のとおり) @proptest(sake_gdiplus_rules::path::tests::a_pie_starts_at_the_center)
    #[must_use]
    pub fn add_pie(&mut self, arc: &Arc) -> Status {
        let [x, y, width, height] = arc.rect;
        self.start_figure();
        self.join(&[Point { x: width * Real::HALF + x, y: height * Real::HALF + y }], LINE);
        let points = arc.points();
        if let Some((first, rest)) = points.as_deref().and_then(<[Point]>::split_first) {
            self.join(&[*first], LINE);
            self.nodes.extend(rest.iter().map(|at| Node { at: *at, kind: BEZIER }));
        }
        self.close_figure();
        if points.is_some() { Status::Ok } else { Status::InvalidParameter }
    }
}
