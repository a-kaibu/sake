//! `hash_create`・`hash_search` の表、`arc4random_uniform` の決まり。実機の記録は kikizake の mac/objc/strhash。

/// `hash_create(0)` の列の数。
const DEFAULT: u32 = 97;

/// `hash_create(size)` の列の数。負なら表を作らない。
///
/// # 契約
/// - 後: 0 は 97、正はそのまま @test(a_table_has_the_recorded_sizes)
#[must_use]
pub fn columns(size: i32) -> Option<u32> {
    match u32::try_from(size) {
        Ok(0) => Some(DEFAULT),
        Ok(size) => Some(size),
        Err(_) => None,
    }
}

/// `key` を置く列の番号。バイトは符号なしで足し、値は 32 ビットで溢れる。列が無ければ `None`。
///
/// # 契約
/// - 後: 記録の番号 @test(keys_go_to_the_recorded_columns)
#[must_use]
pub fn column(key: &[u8], columns: u32) -> Option<u32> {
    let value = key.iter().fold(0_u32, |value, &byte| (value << 1) ^ (value ^ u32::from(byte)));
    value.checked_rem(columns)
}

/// `arc4random_uniform` の上限と、引いた乱数。
#[derive(Clone, Copy, Debug)]
pub struct Draw {
    /// 答えはこの値より小さい。
    pub bound: u32,
    /// 引いた 32 ビット。
    pub drawn: u32,
}

/// `arc4random_uniform(bound)` が、引いた乱数 `drawn` を使うときの答え。偏らないよう、引き直すなら `None`。
///
/// # 契約
/// - 後: 2 未満の `bound` では 0。答えはどれも同じ数の `drawn` から出る @test(every_answer_comes_from_as_many_draws)
#[must_use]
pub fn uniform(Draw { bound, drawn }: Draw) -> Option<u32> {
    if bound < 2 {
        return Some(0);
    }
    // (2^32 を `bound` で割った余りの数だけ、小さい方を捨てる)
    let spare = bound.wrapping_neg().checked_rem(bound)?;
    if drawn < spare { None } else { drawn.checked_rem(bound) }
}

#[cfg(test)]
mod tests;
