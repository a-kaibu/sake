//! 入れ替えの知らせのある入れ替え: 裏の面の知らせた四角だけを、見えている面に写す。

use core::ops::Range;

use crate::hint::HintRect;

use super::{Frame, Plane};

#[cfg(test)]
mod tests;

impl Frame {
    /// 知らせた四角 `rects` の、裏の面の画素を見えている面に写す。
    ///
    /// # 契約
    /// - 拒む: 窓に掛かる四角が一つも無ければ、何も写さず `None` (呼び出し元は全面を入れ替える)
    /// - 後: 四角の中の画素だけが裏の面の値になる。答えは、写した四角を全て含む行の範囲 @test(only_the_hinted_pixels_move)
    /// - 変える: self
    pub fn present(&mut self, rects: &[HintRect]) -> Option<Range<u32>> {
        let mut touched: Option<Range<u32>> = None;
        let size = self.size();
        for covered in rects.iter().filter_map(|rect| rect.covered(size)) {
            let columns = crate::number::index(covered.columns.start)..crate::number::index(covered.columns.end);
            for y in covered.rows.clone() {
                let line = self.line(Plane::Back, y).get(columns.clone()).map(<[u32]>::to_vec);
                if let Some((from, to)) = line.zip(self.line_mut(Plane::Front, y).get_mut(columns.clone())) {
                    to.iter_mut().zip(from).for_each(|(to, from)| *to = from);
                }
            }
            touched = Some(match touched {
                Some(rows) => rows.start.min(covered.rows.start)..rows.end.max(covered.rows.end),
                None => covered.rows,
            });
        }
        touched
    }
}
