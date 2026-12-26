//! 書体の代わりの表の、文字の引き方。

/// 組の番号のビットの数 (build/dwfall.rs の `GROUP_BITS`)。
const GROUP_BITS: u32 = 11;

/// 範囲の語の並び `runs` (文字の順) の中の、`point` の組。
///
/// # 契約
/// - 拒む: 初めの範囲より前なら `None`
/// - 後: `point` を含む範囲の組 @kani(dwrite_fallback_groups) @test(a_point_takes_the_group_of_the_last_range_before_it)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[must_use]
pub fn group_at(runs: &[[u8; 4]], point: u32) -> Option<usize> {
    let after = runs.partition_point(|word| u32::from_le_bytes(*word) >> GROUP_BITS <= point);
    let word = u32::from_le_bytes(*runs.get(after.checked_sub(1)?)?);
    usize::try_from(word & !(u32::MAX << GROUP_BITS)).ok()
}

/// 入る所と出る所の文字の並び `edges` (文字の順) の範囲のどれかに、`point` が入るか。
///
/// # 契約
/// - 後: `point` 以下の端の数が奇数なら真 @kani(dwrite_fallback_lacks) @test(an_odd_number_of_edges_below_is_inside)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[must_use]
pub fn within(edges: &[[u8; 4]], point: u32) -> bool {
    edges.partition_point(|word| u32::from_le_bytes(*word) <= point) & 1 == 1
}

#[cfg(test)]
mod tests;
