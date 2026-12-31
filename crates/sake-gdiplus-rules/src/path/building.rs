//! 道へ線とベジエを足し、図形を区切る (guest/gdippthb.golden)。

use super::{BEZIER, CLOSE, LINE, Node, Path, START};
use crate::Point;
use crate::status::Status;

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
    fn join(&mut self, points: &[Point], kind: u8) {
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
}
