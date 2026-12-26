//! セマフォの数の検査。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// セマフォの数 (どちらも符号つき)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    /// 始めの数。
    pub first: u32,
    /// 最大の数。
    pub most: u32,
}

/// 数 `counts` のセマフォを作れるか。
///
/// # 契約
/// - 後: 最大の数が正で、始めの数が 0 から最大の数までにあれば真 @kani(semaphore_counts) @test(counts_match_wide_signed_numbers)
///
/// 篩型で絞らない: 数はゲストの値で、u32 の全ての値をとる
#[must_use]
pub const fn countable(counts: Counts) -> bool {
    let (first, most) = (counts.first.cast_signed(), counts.most.cast_signed());
    most > 0 && first >= 0 && first <= most
}
