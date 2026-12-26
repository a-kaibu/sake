//! `VirtualAlloc` の引数の解釈と、置く所の計算。

use std::ops::Range;
use sake_geom::Span;
use super::pages::Pages;

/// MEM_COMMIT
pub const MEM_COMMIT: u32 = 0x1000;
/// MEM_RESERVE
pub const MEM_RESERVE: u32 = 0x2000;
/// MEM_RESET
pub const MEM_RESET: u32 = 0x8_0000;
/// MEM_TOP_DOWN
pub const MEM_TOP_DOWN: u32 = 0x10_0000;
/// MEM_WRITE_WATCH
pub const MEM_WRITE_WATCH: u32 = 0x20_0000;
/// MEM_PHYSICAL
pub const MEM_PHYSICAL: u32 = 0x40_0000;
/// MEM_RESET_UNDO
pub const MEM_RESET_UNDO: u32 = 0x100_0000;
/// MEM_LARGE_PAGES
pub const MEM_LARGE_PAGES: u32 = 0x2000_0000;
/// 予約の先頭が揃う大きさ。
pub const GRANULE: u32 = 0x1_0000;

/// `VirtualAlloc` の確保の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllocKind {
    /// 予約だけ。
    Reserve,
    /// 予約済みの範囲を確定する。アドレスが NULL なら、予約して確定する。
    Commit,
    /// 予約して確定する。
    ReserveCommit,
}

/// 場所を任された確保を、利用者の範囲のどちらの端に近い空きへ置くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 最も低い空き。
    Low,
    /// 最も高い空き (MEM_TOP_DOWN)。
    High,
}

/// 確保の種類の解釈。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 扱える指定と、場所を任されたときの探し方。
    Valid(AllocKind, Side),
    /// Windows が `ERROR_INVALID_PARAMETER` で拒む指定。
    Invalid,
    /// 特別な指定 (MEM_RESET・MEM_RESET_UNDO・MEM_WRITE_WATCH・MEM_PHYSICAL・MEM_LARGE_PAGES)。Windows は受け付けるものがある。
    Special,
}

/// `MEM_*` の値を解釈する。
///
/// # 契約
/// - 後: `MEM_*` の値の解釈 (予約、確定、両方は扱い、MEM_TOP_DOWN が付けば上から探す。他の特別な指定は [`Kind::Special`]、他は無効) @kani(alloc_kinds_keep_every_bit) @test(alloc_kinds_accept_only_reserve_and_commit) @test(sake::guests valloctop::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
pub const fn alloc_kind(value: u32) -> Kind {
    let special = MEM_RESET | MEM_RESET_UNDO | MEM_WRITE_WATCH | MEM_PHYSICAL | MEM_LARGE_PAGES;
    if value & special != 0 && value & !(special | MEM_TOP_DOWN | MEM_COMMIT | MEM_RESERVE) == 0 {
        return Kind::Special;
    }
    let side = if value & MEM_TOP_DOWN == 0 { Side::Low } else { Side::High };
    match value & !MEM_TOP_DOWN {
        MEM_RESERVE => Kind::Valid(AllocKind::Reserve, side),
        MEM_COMMIT => Kind::Valid(AllocKind::Commit, side),
        0x3000 => Kind::Valid(AllocKind::ReserveCommit, side),
        _ => Kind::Invalid,
    }
}

/// 空き `gap` の中で、`len` バイトが入る最も高い、確保の粒度に揃った先頭。入らなければ `None`。
///
/// # 契約
/// - 拒む: `先頭 + len` が空きの終わりを越えず、空きの始まり以上の 64 KiB の倍数が無ければ `None`
/// - 後: それを満たす最も大きい先頭 @kani(top_of_gap_is_the_highest_fit)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[must_use]
pub const fn top_of_gap(gap: &Range<u32>, len: u32) -> Option<u32> {
    match gap.end.checked_sub(len) {
        Some(room) => {
            let base = room & !GRANULE.wrapping_sub(1);
            if base < gap.start { None } else { Some(base) }
        }
        None => None,
    }
}

/// 番地を指した予約を置けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 終わりがアドレス空間を越える。
    Wraps,
    /// 終わりが利用者の範囲を越える。
    Outside,
}

/// `asked` を指した予約の先頭と長さ。先頭は [`GRANULE`] へ下げ、終わりはページへ上げる。
///
/// # 契約
/// - 前: 長さは 0 でない @caller
/// - 拒む: 終わりがアドレス空間を越えるか、最後のバイトが `last` より上
/// - 後: `asked` を含む範囲 @test(placed_covers_what_was_asked)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
pub fn placed(asked: Span<u32>, last: u32) -> Result<Span<u32>, Refused> {
    let start = asked.start & !GRANULE.wrapping_sub(1);
    let pages = Pages::covering(asked).ok_or(Refused::Wraps)?;
    if pages.end.wrapping_sub(1) > last {
        return Err(Refused::Outside);
    }
    Ok(Span { start, len: pages.end.wrapping_sub(start) })
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
