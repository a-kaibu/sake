//! ゲストの番地の並びと、装置の番号から作る音の流れの番号。

#[cfg(kani)]
mod proofs;

/// 大きさ `room` 文字の UTF-16 の入れ物の、番地 `at`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WideBuffer {
    /// 先頭の番地。
    pub at: u32,
    /// 最後の文字の番号。
    pub last: u32,
}

impl WideBuffer {
    /// 最後の文字の番地。
    ///
    /// # 契約
    /// - 後: 先頭から番号の 2 倍だけ先 (32 ビットで回る) @kani(winmm_wide_buffer_ends)
    #[must_use]
    pub const fn last_at(self) -> u32 {
        self.at.wrapping_add(self.last.wrapping_mul(2))
    }
}

/// MCI の装置の番号 `id` の音の流れの番号。
///
/// # 契約
/// - 後: 番号ごとに違う、16 で割って 2 余る値 @kani(mci_streams)
#[must_use]
pub const fn mci_stream(id: u32) -> u32 {
    id.wrapping_mul(16).wrapping_sub(14)
}
