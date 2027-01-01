//! DrawText の字の組の詰め: 詰める単位の並びと、字ごとの詰め幅の足し方 (guest/kernpair.golden)。

use sake_num::{Absent, OrAbsent as _};

use super::Piece;

#[cfg(test)]
mod tests;

/// 詰めをかける単位の、続く文字の並び。行の終わりとタブで分け、下線の印では分けない。
///
/// # 契約
/// - 後: 並びの文字を順につなぐと、全ての文字 @test(kerning_runs_keep_every_letter)
#[must_use]
pub fn kerning_runs(text: impl Iterator<Item = Piece>) -> Vec<Vec<u16>> {
    let (mut runs, mut run) = (Vec::new(), Vec::new());
    for next in text {
        match next {
            Piece::Letter(letter) => run.push(letter),
            Piece::Mark => {}
            Piece::Break | Piece::Tab => runs.push(core::mem::take(&mut run)),
        }
    }
    runs.push(run);
    runs
}

/// 文字の順の、次の字との詰め幅。
#[derive(Clone, Debug)]
pub struct Kerns(std::vec::IntoIter<i32>);

impl Kerns {
    /// 字ごとの詰め幅 `added` を順に使う。
    #[must_use]
    pub fn new(added: Vec<i32>) -> Kerns {
        Kerns(added.into_iter())
    }

    /// 次の字の詰め幅。尽きた後は 0。
    ///
    /// # 契約
    /// - 後: 並びの順の値 @test(kerns_widen_in_order)
    pub fn take(&mut self) -> i32 {
        self.0.next().absent(Absent::PastEnd, 0)
    }

    /// 次の字の幅 `width` にその詰め幅を足したもの。
    ///
    /// # 契約
    /// - 後: `width` と [`Kerns::take`] の和 @test(kerns_widen_in_order)
    pub fn widened(&mut self, width: i32) -> i32 {
        width.saturating_add(self.take())
    }

    /// 並びの幅 `width` に、残りの詰め幅の全部を足したもの。
    ///
    /// # 契約
    /// - 後: `width` と残りの詰め幅の和 @test(kerns_widen_in_order)
    #[must_use]
    pub fn total(self, width: i32) -> i32 {
        self.0.fold(width, i32::saturating_add)
    }
}
