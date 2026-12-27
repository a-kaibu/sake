//! DrawIcon の、システムのアイコンの大きさ (32x32) への引き伸ばし (Windows 実機 guest/drawicon.golden・drawsize.golden)。
//!
//! 32 より小さい辺は、描く画素の中央に写る画素を選ぶ (16 は二倍になる)。32 より大きい辺は、描く画素に入る画素 (元の画素 `a` が
//! 描く画素 `(32a + 16) ÷ 辺` に入る) の面を論理積で畳む (GDI の BLACKONWHITE)。

use sake_num::Clamped;
use std::ops::Range;

#[cfg(test)]
mod tests;

/// DrawIcon の描く幅と高さ (SM_CXICON・SM_CYICON)。
pub const DRAWN: u32 = 32;

/// 中央の式の除数 (描く幅の二倍)。
const TWICE: u64 = 64;

/// アイコンの一辺 (幅か高さ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side(pub u32);

/// 描く画素の列か行 `at` に写る、辺 `side` のアイコンの列か行の区間。
///
/// # 契約
/// - 後: 32 以下の辺は中央の一つ、大きい辺は中央の写る全て。描く画素が [`DRAWN`] の内なら区間は空でなく辺の内 @test(tests::every_drawn_pixel_takes_pixels_of_the_icon) @test(tests::a_small_icon_is_doubled)
#[must_use]
pub fn source(at: u32, Side(side): Side) -> Range<u32> {
    let drawn = u64::from(DRAWN);
    let (at, side) = (u64::from(at), u64::from(side));
    if side <= drawn {
        let one = u32::clamped(at.saturating_mul(2).saturating_add(1).saturating_mul(side) / TWICE);
        return one..one.saturating_add(1);
    }
    // (32a + 16) ÷ 辺 = 描く画素 となる `a` の最初。
    let first = |at: u64| u32::clamped(at.saturating_mul(side).saturating_sub(drawn / 2).div_ceil(drawn));
    first(at)..first(at.saturating_add(1))
}

/// 元の画素の区間。
#[derive(Clone, Debug)]
pub struct Cells {
    /// 列の区間。
    pub columns: Range<u32>,
    /// 行の区間。
    pub lines: Range<u32>,
}

/// `cells` の画素の面の値の論理積。どれかの画素が無ければ `None`。
///
/// # 契約
/// - 拒む: `bit` が値を返さない画素があれば `None`
/// - 後: 全ての画素が立っていれば真 @test(tests::a_folded_bit_is_set_only_when_all_are)
pub fn folded(Cells { columns, lines }: Cells, bit: impl Fn(u32, u32) -> Option<bool>) -> Option<bool> {
    let mut all = true;
    for y in lines {
        for x in columns.clone() {
            all &= bit(x, y)?;
        }
    }
    Some(all)
}
