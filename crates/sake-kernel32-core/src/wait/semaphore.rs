//! セマフォの数の検査。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 始めの数 `first` と最大の数 `most` のセマフォを作れるか (どちらも符号つき)。
///
/// # 契約
/// - 後: 最大の数が正で、始めの数が 0 から最大の数までにあれば真 @kani(semaphore_counts) @test(counts_match_wide_signed_numbers)
///
/// 篩型で絞らない: 数はゲストの値で、u32 の全ての値をとる
#[must_use]
pub const fn countable(first: u32, most: u32) -> bool {
    let (first, most) = (first.cast_signed(), most.cast_signed());
    most > 0 && first >= 0 && first <= most
}
