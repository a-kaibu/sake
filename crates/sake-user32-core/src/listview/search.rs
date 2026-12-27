//! SysListView32 に文字を打って項目を探す入力の規則。
//!
//! Windows 実機 (guest/listtype.golden) で測った決まり:
//! - フォーカスの無い一覧は、文字で何もしない。
//! - 打った字は、前の字の時刻 (メッセージの時刻) から二度押しの時間の 2 倍を超えると消える。測った所では 900 ミリ秒で続き、1100 ミリ秒で消える。
//! - Ctrl を押した字と 0x20 より小さい字は、打った字を消して何もしない (Ctrl と空白は空白の動き)。
//! - 打った字が全て同じなら、その 1 字をフォーカスのある項目の次から探す。そうでなければ打った字の並びをフォーカスのある項目から探す。
//!   どちらも端まで行けば先頭へ回る。項目の文字の先頭を、大文字と小文字を区別せずに比べる。繰り返しかどうかは区別して比べる。
//! - 打った字の無いときの空白は、探さずに空白の動きをする。

use sake_kernel32_core::ctype::upper;
use super::keys::{Held, Listing, Pressed, moved};
use super::{FOCUSED, next};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 空白の字。
const SPACE: u16 = 0x20;

/// 打った字と、最後に打った時刻。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Search {
    text: Vec<u16>,
    at: u32,
}

/// 一字を打ったときの様子。
#[derive(Clone, Copy, Debug)]
pub struct Typed {
    /// 打った字。
    pub unit: u16,
    /// そのメッセージの時刻。
    pub time: u32,
    /// 二度押しの時間。
    pub double_click: u32,
    /// Ctrl を押しているか。
    pub control: bool,
}

/// 探し方。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Query {
    /// 親に知らせる、打った字の並び。
    pub typed: Vec<u16>,
    /// 項目の先頭と比べる字。
    pub needle: Vec<u16>,
    /// フォーカスのある項目の次から探すか (そうでなければその項目から)。
    pub after: bool,
}

/// 打った字ですること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 何もしない。
    Nothing,
    /// 空白の動きをする。
    Space,
    /// 項目を探す。
    Search(Query),
}

impl Search {
    /// 打った字を消す (移るキーとフォーカスを失うとき)。
    ///
    /// # 契約
    /// - 後: 次の字は一字目になる @test(a_reset_search_starts_over)
    pub fn reset(&mut self) {
        self.text.clear();
    }

    /// 一字を打った後にすること。
    ///
    /// # 契約
    /// - 後: 上の決まりの探し方。覚える字は、探すなら打った字の並び、空白の動きと何もしないときは空 @test(a_run_of_one_letter_looks_after_the_focus) @test(a_late_letter_starts_over) @test(control_and_low_letters_clear_the_search) @test(sake::guests listtype::the_default_host_matches_windows)
    pub fn typed(&mut self, typed: Typed) -> Outcome {
        let Typed { unit, time, double_click, control } = typed;
        if unit == SPACE && control {
            self.text.clear();
            return Outcome::Space;
        }
        if unit < SPACE || control {
            self.text.clear();
            return Outcome::Nothing;
        }
        if time.wrapping_sub(self.at) > double_click.saturating_mul(2) {
            self.text.clear();
        }
        if unit == SPACE && self.text.is_empty() {
            return Outcome::Space;
        }
        self.text.push(unit);
        self.at = time;
        Outcome::Search(self.query())
    }

    /// 覚えている打った字の探し方。
    ///
    /// # 契約
    /// - 後: 打った字が全て同じなら 1 字を次から、そうでなければ全てをその項目から @test(a_run_of_one_letter_looks_after_the_focus)
    #[must_use]
    pub fn query(&self) -> Query {
        let first = self.text.first().copied();
        let repeated = self.text.iter().all(|&held| Some(held) == first);
        let needle = self.text.iter().copied().take(if repeated { 1 } else { self.text.len() }).collect();
        Query { typed: self.text.clone(), needle, after: repeated }
    }
}

/// 探し始める所。
#[derive(Clone, Copy, Debug)]
pub struct From {
    /// 項目の数。
    pub count: u32,
    /// フォーカスのある項目。
    pub focus: u32,
}

/// 一覧の項目を、フォーカスのある項目から探す順。
///
/// # 契約
/// - 後: 全ての項目を一度ずつ、`after` なら `focus` の次から、そうでなければ `focus` から回る順 @test(the_order_visits_every_item_once)
#[must_use]
pub fn order(From { count, focus }: From, after: bool) -> Vec<u32> {
    let start = if after { focus.saturating_add(1) } else { focus };
    let start = start.checked_rem(count).absent(Absent::Unset, 0);
    (start..count).chain(0..start).collect()
}

/// 項目の文字 `text` が、探す字 `needle` で始まるか。
///
/// # 契約
/// - 後: 大文字と小文字を区別せずに先頭が同じなら真 @test(a_prefix_matches_without_case)
#[must_use]
pub fn starts(text: &[u16], needle: &[u16]) -> bool {
    text.len() >= needle.len() && needle.iter().zip(text).all(|(&want, &held)| upper(want) == upper(held))
}

/// 探し当てた項目 `to` へ、修飾キーの無い移るキーと同じに移る手順。
///
/// # 契約
/// - 後: フォーカスと選びは `to` だけになる手順 @test(going_to_an_item_selects_only_it) @test(sake::guests listtype::the_default_host_matches_windows)
#[must_use]
pub fn go(list: Listing<'_>, to: u32) -> Pressed {
    let focus = next(list.states, None, FOCUSED);
    moved(list, focus, to, Held { shift: false, control: false })
}
