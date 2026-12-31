//! 一覧のコントロールの状態: 項目と、行の高さと、押したままか、縦の棒を出せるか、前に溢れたか。

use sake_save::Save;

use super::ListBox;

/// 一覧のコントロール。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Standard {
    /// 項目と選びと先頭。
    pub list: ListBox,
    /// 一行の高さ (画素)。
    pub height: u32,
    /// WS_VSCROLL を付けて作ったか (溢れたら棒を出す)。
    pub scrolls: bool,
    /// 空にしてから一度でも溢れたか。
    overflowed: bool,
    /// クライアントで左ボタンを押してまだ離していないか。
    pub pressed: bool,
}

impl Standard {
    /// 行の高さ `height` の、縦の棒を出せる (`scrolls`) 空の一覧。
    ///
    /// # 契約
    /// - 後: 項目の無い一覧 @test(an_add_that_first_overflows_still_clears_the_error)
    #[must_use]
    pub fn new(height: u32, scrolls: bool) -> Standard {
        Standard { list: ListBox::default(), height, scrolls, overflowed: false, pressed: false }
    }

    /// クライアントの高さ `client` に丸ごと入る行の数。
    ///
    /// # 契約
    /// - 後: 高さの商 (行の高さ 0 は 0) @test(rows_are_whole_lines)
    #[must_use]
    pub fn rows(&self, client: u32) -> usize {
        usize::try_from(client.checked_div(self.height).map_or(0, |rows| rows)).map_or(usize::MAX, |rows| rows)
    }

    /// 項目が `rows` 行に入らず、縦の棒を出すか。
    ///
    /// # 契約
    /// - 後: 棒を出せて、数が行の数を超えれば真 @test(rows_are_whole_lines)
    #[must_use]
    pub fn overflows(&self, rows: usize) -> bool {
        self.scrolls && self.list.items().len() > rows
    }

    /// 項目を足した後で、最後のエラーが 0 になるか (Windows は、三つ目からの、まだ一度も溢れていない一覧への追加で 0 にする。
    /// guest/listplain.golden)。`rows` は見える行の数。
    ///
    /// # 契約
    /// - 後: 足す前に溢れたことが無く数が三以上なら真。溢れたことを覚える @test(an_add_that_first_overflows_still_clears_the_error)
    pub fn added(&mut self, rows: usize) -> bool {
        let clears = !self.overflowed && self.list.items().len() >= 3;
        self.overflowed |= self.overflows(rows);
        clears
    }

    /// 全て消す。
    ///
    /// # 契約
    /// - 後: 項目が無く、溢れた覚えも無い @test(an_add_that_first_overflows_still_clears_the_error)
    pub fn reset(&mut self) {
        self.list.clear();
        self.overflowed = false;
    }
}
