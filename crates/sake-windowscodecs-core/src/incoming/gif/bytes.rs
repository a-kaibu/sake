//! 窓と画面の見出しのバイトを読む小さな関数。

use core::ops::Range;

/// 失敗の HRESULT か。
///
/// # 契約
/// - 後: 上の 1 ビット @test(sake_windowscodecs_core::incoming::gif::tests::every_failure_ends_the_walk)
pub(super) const fn failed(result: u32) -> bool {
    result & 0x8000_0000 != 0
}

/// 全体のパレットの長さ。
///
/// # 契約
/// - 後: 旗が無ければ 0、あれば 2 の (下 3 ビット + 1) 乗の色の 3 バイトずつ @test(sake_windowscodecs_core::incoming::gif::tests::the_palette_size_follows_the_flags)
pub(super) const fn palette(flags: u8) -> u32 {
    if flags & 0x80 == 0 { 0 } else { 6_u32 << (flags & 7) }
}

/// 長さを位置の長さにする。
///
/// # 契約
/// - 後: 同じ値 @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
pub(super) fn wide(len: usize) -> u64 {
    match u64::try_from(len) {
        Ok(len) => len,
        Err(core::num::TryFromIntError { .. }) => u64::MAX,
    }
}

/// 位置 `from` から始まる窓 `window` の、位置の範囲 `range`。
///
/// # 契約
/// - 拒む: 窓に足りなければ `None` @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
pub(super) fn span(window: &[u8], from: u64, range: Range<u64>) -> Option<&[u8]> {
    let start = usize::try_from(range.start.checked_sub(from)?).ok()?;
    let end = usize::try_from(range.end.checked_sub(from)?).ok()?;
    window.get(start..end)
}
