//! DrawTextExA・W の DRAWTEXTPARAMS の読み方と、余白とタブの長さの計算。
//!
//! Windows 実機 (guest/drawtextex.golden) で測った規則:
//! - cbSize が 20 でなければ 0 を返し、ERROR_INVALID_PARAMETER。長方形と uiLengthDrawn は変えない。
//! - 左右の余白は画素で、大きさを測る長方形の幅に足す (負なら引く)。折り返しでは、幅から余白を引いた残りで折り返し、残りが
//!   無ければ 1 を返して何も書かない。
//! - iTabLength は DT_TABSTOP があるときだけ、平均の文字の幅の何倍ごとにタブ位置があるかになる。0 なら 8 倍。
//! - 成功すれば uiLengthDrawn は文字の数。

#[cfg(test)]
mod tests;

use crate::drawtext::TabStep;

/// DRAWTEXTPARAMS の大きさ。
pub const SIZE: usize = 20;
/// cbSize の値。
const COUNT: u32 = 20;
/// DRAWTEXTPARAMS の中の uiLengthDrawn の位置。
pub const DRAWN_AT: u32 = 16;
/// DT_CALCRECT | DT_EXPANDTABS。測った呼び方はこの二つを必ず持つ。
const MEASURE: u32 = 0x440;
/// DT_TABSTOP。
const TAB_STOP: u32 = 0x80;
/// DT_WORDBREAK。
const WORD_BREAK: u32 = 0x10;
/// DT_NOCLIP (大きさを測るときは何も変えない) と DT_NOPREFIX。
const OTHERS: u32 = 0x100 | 0x800;
/// DT_NOPREFIX。
const NO_PREFIX: u32 = 0x800;

/// 大きさを測る旗の意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags {
    /// & を下線の印にする。
    pub marks: bool,
    /// 長方形の幅で折り返す。
    pub wraps: bool,
    /// iTabLength を使う。
    pub tab_stops: bool,
}

/// 旗 `flags` の意味。
///
/// # 契約
/// - 拒む: DT_CALCRECT | DT_EXPANDTABS が無いか、DT_TABSTOP・DT_WORDBREAK・DT_NOCLIP・DT_NOPREFIX の他の旗があれば `None`
/// - 後: 旗の意味 @test(only_the_measuring_flags_are_read)
#[must_use]
pub const fn flags(flags: u32) -> Option<Flags> {
    if flags & !(TAB_STOP | WORD_BREAK | OTHERS) != MEASURE {
        return None;
    }
    Some(Flags { marks: flags & NO_PREFIX == 0, wraps: flags & WORD_BREAK != 0, tab_stops: flags & TAB_STOP != 0 })
}

/// DRAWTEXTPARAMS の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// iTabLength。
    pub tab: i32,
    /// iLeftMargin と iRightMargin の和 (32 ビットに収まらなければ `None`)。
    pub margins: Option<Margins>,
}

/// 構造体のバイト `bytes` の欄。cbSize が [`SIZE`] でなければ `None`。
#[must_use]
pub fn params(bytes: [u8; SIZE]) -> Option<Params> {
    let [s0, s1, s2, s3, t0, t1, t2, t3, l0, l1, l2, l3, r0, r1, r2, r3, ..] = bytes;
    (u32::from_le_bytes([s0, s1, s2, s3]) == COUNT).then(|| Params {
        tab: i32::from_le_bytes([t0, t1, t2, t3]),
        margins: i32::from_le_bytes([l0, l1, l2, l3]).checked_add(i32::from_le_bytes([r0, r1, r2, r3])).map(Margins),
    })
}

/// 平均の文字の幅が `average` の書体の、タブの間隔。`chars` は DT_TABSTOP のときの iTabLength。
///
/// # 契約
/// - 拒む: 負の iTabLength と、32 ビットに収まらない間隔は `None`
/// - 後: `chars` 文字分 (無いか 0 なら 8 文字分) @test(the_tab_step_follows_the_length)
#[must_use]
pub fn tab_step(average: i32, chars: Option<i32>) -> Option<TabStep> {
    match chars {
        None | Some(0) => TabStep::of(average),
        Some(chars) if chars > 0 => average.checked_mul(chars).map(TabStep::pixels),
        Some(_) => None,
    }
}

/// 左右の余白の和。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Margins(pub i32);

impl Margins {
    /// 幅 `width` から余白を引いた、折り返す幅。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 幅 - 余白 @test(margins_are_taken_from_the_room_and_added_to_the_width)
    #[must_use]
    pub const fn room(self, width: i32) -> Option<i32> {
        width.checked_sub(self.0)
    }

    /// 文字の幅 `width` に余白を足した、長方形の幅。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 幅 + 余白 @test(margins_are_taken_from_the_room_and_added_to_the_width)
    #[must_use]
    pub const fn widened(self, width: i32) -> Option<i32> {
        width.checked_add(self.0)
    }
}
