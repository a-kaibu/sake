//! 源から行を引いて変える写しの、行の進み。

use crate::grid::Grid;

#[cfg(test)]
mod tests;

/// 呼んだ側の頼んだ矩形と、次に源から読む行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pull {
    /// 頼んだ矩形の左。
    pub x: u32,
    /// 頼んだ矩形の上。
    pub y: u32,
    /// 次に読む行。
    pub down: u32,
    /// 残りの行の数。
    pub left: u32,
    /// 源が WIC のビットマップか。そのビットマップは、前の行と頼んだ行をそれぞれ一度の呼び出しで読む。
    pub at_once: bool,
}

impl Pull {
    /// 今の行が、頼んだ矩形より前の行か (位置は符号の無い語なので、差の符号で見る)。
    ///
    /// # 契約
    /// - 後: 前の行なら真 @test(rows_before_the_rectangle_are_read_from_the_left_edge)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub const fn before(self) -> bool {
        self.down.wrapping_sub(self.y).cast_signed() < 0
    }

    /// 今の行を読む左の端: 頼んだ行より前の行は 0。
    ///
    /// # 契約
    /// - 後: 0 か頼んだ矩形の左の端 @test(rows_before_the_rectangle_are_read_from_the_left_edge)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub const fn start(self) -> u32 {
        if self.before() { 0 } else { self.x }
    }

    /// 次の一回の読みの行の数: 一度に読む源は、前の行か頼んだ行の残りの全て。他は 1 行。
    ///
    /// # 契約
    /// - 後: 前の行を一度に読む時は頼んだ矩形の手前まで @test(rows_before_the_rectangle_are_read_from_the_left_edge)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub const fn count(self) -> u32 {
        if !self.at_once {
            1
        } else if self.before() {
            self.y.wrapping_sub(self.down)
        } else {
            self.left
        }
    }

    /// 今の読みの `index` 行目の進み。
    ///
    /// # 契約
    /// - 後: 行の番号だけを進める @test(a_read_advances_by_its_rows)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[must_use]
    pub const fn line(self, index: u32) -> Pull {
        Pull { down: self.down.wrapping_add(index), ..self }
    }

    /// [`Pull::count`] 行を読み終えた進み。
    ///
    /// # 契約
    /// - 後: 次の行は読んだ分だけ先、残りはその分少ない @test(a_read_advances_by_its_rows)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub const fn advanced(self) -> Pull {
        let rows = self.count();
        Pull { down: self.down.wrapping_add(rows), left: self.left.wrapping_sub(rows), ..self }
    }

    /// 呼んだ側の置き場 `buffer` の、今の行の番地。
    ///
    /// # 契約
    /// - 後: 頼んだ矩形の上の端が一行目 @test(a_read_advances_by_its_rows)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[must_use]
    pub const fn written(self, buffer: Grid) -> u32 {
        buffer.row(self.down.wrapping_sub(self.y))
    }
}

/// 写しで頼まれた行と、誤差を進めるために読み始める行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// 頼んだ矩形の上。
    pub y: u32,
    /// 頼んだ行の数。
    pub height: u32,
    /// 読み始める行。
    pub lead: u32,
}

impl Wanted {
    /// 読む行の数: 読み始める行から頼んだ矩形の下の端まで。
    ///
    /// # 契約
    /// - 後: 前の行の数と頼んだ行の数の和 (32 ビットで回る) @test(the_wanted_rows_include_the_lead)
    ///
    /// 篩型で絞らない: 行はどの値でも
    #[must_use]
    pub const fn count(self) -> u32 {
        self.y.wrapping_add(self.height).wrapping_sub(self.lead)
    }

    /// 一度に読む源の置き場の大きさ: 前の行と頼んだ行の多い方の、幅 `row` バイトの行。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 一度の読みがどれも収まる @test(the_wanted_rows_include_the_lead)
    ///
    /// 篩型で絞らない: 行はどの値でも (拒む)
    #[must_use]
    pub fn room(self, row: u32) -> Option<u32> {
        row.checked_mul(self.height.max(self.y.wrapping_sub(self.lead)))
    }
}
