//! 名前に使えない番号 (APFS が `EILSEQ` で断る)。表は実機の記録から写した範囲。

/// 表の一行: 範囲の初めと終わり (どちらも含む)。どちらも 3 バイトの大きい桁から。順に並び、重ならない。
const ROWS: &[u8] = include_bytes!("refused.bin");
/// 一行のバイト数。
const ROW: usize = 6;

/// `code` の扱いを測ったか。初めの 4 面と、タグの区画と、最後の番号を測った。
///
/// # 契約
/// - 後: 記録を取った範囲 @test(refused_numbers_are_the_recorded_ones)
#[must_use]
pub const fn measured(code: u32) -> bool {
    matches!(code, 0..=0x3_FFFF | 0xE_0000..=0xE_0FFF | 0x10_FFFF)
}

/// `code` を名前に使えないか。
///
/// # 契約
/// - 後: 記録で断られた番号だけ @test(refused_numbers_are_the_recorded_ones)
#[must_use]
pub fn refused(code: u32) -> bool {
    let (rows, _) = ROWS.as_chunks::<ROW>();
    let number = |a, b, c| u32::from_be_bytes([0, a, b, c]);
    let after = rows.partition_point(|&[a, b, c, ..]| number(a, b, c) <= code);
    after.checked_sub(1).and_then(|at| rows.get(at)).is_some_and(|&[_, _, _, a, b, c]| code <= number(a, b, c))
}
