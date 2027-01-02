//! 道の向きを逆にすることと、道をつなぐこと (guest/gdippthr.golden)。

use super::{CLOSE, KIND, LINE, Node, Path, START};
use crate::Point;

impl Path {
    /// 最後の点。点が無ければ `None`。
    ///
    /// # 契約
    /// - 後: 点の並びの最後の位置 @proptest(sake_gdiplus_rules::path::tests::reversing_twice_is_the_same_path)
    #[must_use]
    pub fn last_point(&self) -> Option<Point> {
        self.nodes.last().map(|node| node.at)
    }

    /// 点の順を逆にした道。図形の順も図形の中の順も逆になり、閉じた図形は閉じたまま。
    /// 閉じる印と点の種類のほかの印を持つ点があれば `None`。
    ///
    /// # 契約
    /// - 後: 上の道。二度逆にすると元に戻る @proptest(sake_gdiplus_rules::path::tests::reversing_twice_is_the_same_path)
    #[must_use]
    pub fn reversed(&self) -> Option<Path> {
        if self.nodes.iter().any(|node| node.kind & !(KIND | CLOSE) != 0) {
            return None;
        }
        let figures = self.nodes.chunk_by(|_, next| next.kind & KIND != START);
        let mut nodes = Vec::with_capacity(self.nodes.len());
        for figure in figures.rev() {
            let closed = figure.last().is_some_and(|node| node.kind & CLOSE != 0);
            let mut before = START;
            for node in figure.iter().rev() {
                nodes.push(Node { at: node.at, kind: before });
                before = node.kind & KIND;
            }
            if closed && let Some(last) = nodes.last_mut() {
                last.kind |= CLOSE;
            }
        }
        Some(Path { fill: self.fill, nodes, fresh: self.fresh })
    }

    /// 道 `added` の点を後ろに足す。`connect` なら、開いた図形の終わりと `added` の開いた最初の図形を直線でつなぐ。
    /// つなぐ二点が同じなら `added` の最初の点は足さない。
    ///
    /// # 契約
    /// - 後: 塗りの決まりは変わらない。点の数は高々二つの道の和 @proptest(sake_gdiplus_rules::path::tests::an_added_path_keeps_its_points)
    pub fn append(&mut self, added: &Path, connect: bool) {
        let open = |nodes: &[Node]| nodes.last().is_some_and(|node| node.kind & CLOSE == 0);
        let first_is_open = added.nodes.chunk_by(|_, next| next.kind & KIND != START).next().is_some_and(open);
        let joins = connect && !self.fresh && open(&self.nodes) && first_is_open;
        let mut rest = added.nodes.as_slice();
        if joins && let Some((head, tail)) = rest.split_first() {
            if self.last_point() != Some(head.at) {
                self.nodes.push(Node { at: head.at, kind: LINE });
            }
            rest = tail;
        }
        self.nodes.extend_from_slice(rest);
        self.fresh = added.fresh;
    }
}
