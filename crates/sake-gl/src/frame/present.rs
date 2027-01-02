//! 入れ替えの知らせのある入れ替え: 裏の面の知らせた四角だけを、見えている面に写す。

use core::ops::Range;
use core::slice::ChunksExact;

use sake_save::Save;

use crate::hint::HintRect;

use super::{Frame, Plane};

#[cfg(test)]
mod tests;

/// 下の行から順に続けて並べた、幅の揃った行の画素。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Strip {
    /// 一行の画素の数。
    pub wide: usize,
    /// 行の順の、左からの画素の値。
    pub pixels: Vec<u32>,
}

impl Strip {
    /// 行。
    ///
    /// # 契約
    /// - 後: [`Strip::wide`] 個ずつの行の順 @test(seated_rows_read_back)
    pub fn rows(&self) -> ChunksExact<'_, u32> {
        self.pixels.chunks_exact(self.wide.max(1))
    }
}

impl Frame {
    /// 面 `plane` の、下から数えた行 `rows` の写し。置き場 `pixels` の中身は捨てて使い回す。
    ///
    /// # 契約
    /// - 後: 行の順の [`Frame::line`] @test(seated_rows_read_back)
    #[must_use]
    pub fn strip(&self, plane: Plane, rows: Range<u32>, mut pixels: Vec<u32>) -> Strip {
        pixels.clear();
        let mut wide = 0;
        for y in rows {
            let line = self.line(plane, y);
            wide = line.len();
            pixels.extend_from_slice(line);
        }
        Strip { wide, pixels }
    }

    /// 前の面の行 `rows` を、下の行から順の画素 `held` にする。`held` に無い行 (見えていないウィンドウ) は 0。
    ///
    /// # 契約
    /// - 後: 行が `held` か 0 になる @test(seated_rows_read_back)
    pub fn seat(&mut self, rows: Range<u32>, held: Vec<Vec<u32>>) {
        let mut held = held.into_iter();
        for y in rows {
            let line = self.line_mut(Plane::Front, y);
            match held.next() {
                Some(row) => line.iter_mut().zip(row).for_each(|(to, from)| *to = from),
                None => line.fill(0),
            }
        }
    }

    /// 知らせた四角 `rects` の、裏の面の画素を見えている面に写す。
    ///
    /// # 契約
    /// - 拒む: 窓に掛かる四角が一つも無ければ、何も写さず `None` (呼び出し元は全面を入れ替える)
    /// - 後: 四角の中の画素だけが裏の面の値になる。答えは、写した四角を全て含む行の範囲 @test(only_the_hinted_pixels_move)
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
