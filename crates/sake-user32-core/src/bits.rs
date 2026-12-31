//! 語の組と、資源・時刻・待ちの番号の計算。

#[cfg(test)]
mod tests;

/// 上位と下位の語の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 上位の語にする値。
    pub high: u32,
    /// 下位の語にする値。
    pub low: u32,
}

impl Pair {
    /// 組を一つの値にする。
    ///
    /// # 契約
    /// - 後: どちらも下位の 16 ビットだけを使う @test(a_pair_packs_low_words)
    #[must_use]
    pub const fn value(self) -> u32 {
        (self.high & 0xFFFF) << 16 | (self.low & 0xFFFF)
    }
}

/// 文字列の資源の番号 `id` の、表の中の束の番号 (1 から) と束の中の位置。
///
/// # 契約
/// - 後: 下位の語を 16 で割った商の次と、番号を 16 で割った余り @test(a_string_id_names_a_block)
#[must_use]
pub const fn string_block(id: u32) -> (u32, u32) {
    (((id & 0xFFFF) / 16).saturating_add(1), id % 16)
}

/// 二つの時刻 (32 ビットで回る、ミリ秒)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// 先の時刻。
    pub first: u32,
    /// 後の時刻。
    pub second: u32,
}

impl Times {
    /// 間が `limit` 以下か。
    ///
    /// # 契約
    /// - 後: 回った差が `limit` 以下なら真 @test(times_wrap_around)
    #[must_use]
    pub const fn within(self, limit: u32) -> bool {
        self.second.wrapping_sub(self.first) <= limit
    }
}

/// 待ちの解けた対象の番号 `index` の戻り値 (WAIT_OBJECT_0 からの番号)。
///
/// # 契約
/// - 後: WAIT_OBJECT_0 は 0 なので番号のまま @test(a_wait_answer_counts_from_zero)
#[must_use]
pub const fn wait_object(index: u32) -> u32 {
    index
}

/// ハンドル `count` 個の並びのバイトの数。
///
/// # 契約
/// - 後: 4 倍 (端で止まる) @test(a_handle_array_takes_four_bytes_each)
#[must_use]
pub const fn handle_bytes(count: usize) -> usize {
    count.saturating_mul(4)
}
