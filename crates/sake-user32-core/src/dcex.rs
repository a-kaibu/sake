//! `GetDCEx` の旗の読み方 (Windows 実機 guest/dcex.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::Point;
use sake_save::Save;

/// DCX_WINDOW。
const WINDOW: u32 = 0x1;
/// DCX_CACHE。
const CACHE: u32 = 0x2;
/// DCX_NORESETATTRS。
const NO_RESET: u32 = 0x4;
/// DCX_CLIPCHILDREN。
const CHILDREN: u32 = 0x8;
/// DCX_CLIPSIBLINGS。
const SIBLINGS: u32 = 0x10;
/// DCX_PARENTCLIP。
const PARENT: u32 = 0x20;
/// DCX_EXCLUDERGN。
const EXCLUDE: u32 = 0x40;
/// DCX_INTERSECTRGN。
const INTERSECT: u32 = 0x80;
/// 描ける範囲を変えない旗: DCX_LOCKWINDOWUPDATE・DCX_VALIDATE と、意味の無い 0x10000。
const IGNORED: u32 = 0x400 | 0x0020_0000 | 0x0001_0000;
/// 読める旗の全て。
const KNOWN: u32 = WINDOW | CACHE | NO_RESET | CHILDREN | SIBLINGS | PARENT | EXCLUDE | INTERSECT | IGNORED;

/// 渡した領域の使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Cut {
    /// 領域の中だけに描く。
    Intersect,
    /// 領域の外だけに描く。
    Exclude,
}

/// 旗の求める DC。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Wanted {
    /// 枠を含むウィンドウの全体。
    pub window: bool,
    /// 子の所を除く。
    pub children: bool,
    /// 兄弟の所を除く。
    pub siblings: bool,
    /// 親の描ける所まで広げる。
    pub parent: bool,
    /// 渡した領域の使い方。
    pub cut: Option<Cut>,
}

/// 旗 `flags` の求め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// DCX_CACHE の DC。
    Cached(Wanted),
    /// DCX_CACHE が無い (CS_OWNDC でも CS_CLASSDC でもないウィンドウには DC が無い)。
    Uncached,
    /// 測っていない旗。
    Unmeasured,
}

/// 旗を読む。
///
/// # 契約
/// - 後: 知らないビットがあるか、領域の二つの使い方の両方があれば [`Read::Unmeasured`]。CACHE が無ければ [`Read::Uncached`]
///   @kani(user_dcex_flags) @test(sake::guests dcex::the_default_host_matches_windows)
#[must_use]
pub const fn read(flags: u32) -> Read {
    if flags & !KNOWN != 0 || (flags & EXCLUDE != 0 && flags & INTERSECT != 0) {
        return Read::Unmeasured;
    }
    if flags & CACHE == 0 {
        return Read::Uncached;
    }
    let cut = if flags & INTERSECT != 0 {
        Some(Cut::Intersect)
    } else if flags & EXCLUDE != 0 {
        Some(Cut::Exclude)
    } else {
        None
    };
    Read::Cached(Wanted { window: flags & WINDOW != 0, children: flags & CHILDREN != 0, siblings: flags & SIBLINGS != 0, parent: flags & PARENT != 0, cut })
}

/// 画面の座標の領域を、`corner` を左上にした座標へ移すずれ。
///
/// # 契約
/// - 後: 左上の符号を反転した値 @test(a_region_moves_by_the_opposite_of_the_corner) @kani(user_dcex_shift)
#[must_use]
pub fn shift(corner: Point<i32>) -> Point<i64> {
    Point { x: i64::from(corner.x).saturating_neg(), y: i64::from(corner.y).saturating_neg() }
}
