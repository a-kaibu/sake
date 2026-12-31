//! 一覧のコントロールの状態: 項目と、行の高さと、左ボタンの押し方、縦の棒を出せるか、前に溢れたか、点線の印を出し始めたか。

use core::num::TryFromIntError;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use super::ListBox;

/// クライアントで左ボタンを押してから離すまで。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Press {
    /// 押していない。
    #[default]
    Up,
    /// 項目の無い所で押した (離しても知らせない。guest/listplain.golden)。
    Missed,
    /// 項目を押した (離すと LBN_SELCHANGE)。
    Hit,
}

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
    /// 点線の印を出し始めたか (guest/listplain.golden: 見える前に受けたフォーカスの一覧は、選びを替えるまで印を描かない)。
    caret: bool,
    /// 左ボタンの押し方。
    pub press: Press,
}

impl Standard {
    /// 行の高さ `height` の、縦の棒を出せる (`scrolls`) 空の一覧。
    ///
    /// # 契約
    /// - 後: 項目の無い一覧 @test(an_add_that_first_overflows_still_clears_the_error)
    #[must_use]
    pub fn new(height: u32, scrolls: bool) -> Standard {
        Standard { list: ListBox::default(), height, scrolls, overflowed: false, caret: false, press: Press::Up }
    }

    /// クライアントの高さ `client` に丸ごと入る行の数。
    ///
    /// # 契約
    /// - 後: 高さの商 (行の高さ 0 は 0) @test(rows_are_whole_lines)
    #[must_use]
    pub fn rows(&self, client: u32) -> usize {
        match usize::try_from(client.checked_div(self.height).absent(Absent::DividedByZero, 0)) {
            Ok(rows) => rows,
            Err(TryFromIntError { .. }) => usize::MAX,
        }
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

    /// 点線の印を出し始めているか。
    ///
    /// # 契約
    /// - 後: 最後の [`Standard::light`] の後で [`Standard::douse`] していなければ真 @test(the_caret_lights_only_where_it_is_seen)
    #[must_use]
    pub const fn caret(&self) -> bool {
        self.caret
    }

    /// フォーカスか選びが動いた。`seen` (フォーカスのある見える一覧) なら点線の印を出し始める。
    ///
    /// # 契約
    /// - 後: 見えていれば印を出す。見えていなければ変えない @test(the_caret_lights_only_where_it_is_seen)
    pub const fn light(&mut self, seen: bool) {
        self.caret |= seen;
    }

    /// フォーカスを失った。
    ///
    /// # 契約
    /// - 後: 印を出さない @test(the_caret_lights_only_where_it_is_seen)
    pub const fn douse(&mut self) {
        self.caret = false;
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
