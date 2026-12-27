//! 再生の時刻と音の流れの番号の計算。時刻と長さはナノ秒。

#[cfg(test)]
mod tests;

/// 鳴っている再生: 時刻 `anchor` に音楽の時刻が `from` で、音楽の長さは `length`。
#[derive(Clone, Copy, Debug)]
pub struct Running {
    /// 鳴り始めた時刻。
    pub anchor: u64,
    /// 鳴り始めた音楽の時刻。
    pub from: u64,
    /// 音楽の長さ。
    pub length: u64,
}

impl Running {
    /// 時刻 `now` の音楽の時刻 (終わりを超えない)。
    #[must_use]
    pub fn position(self, now: u64) -> u64 {
        self.from.saturating_add(now.saturating_sub(self.anchor)).min(self.length)
    }

    /// 終わりに着く時刻。
    #[must_use]
    pub const fn end(self) -> u64 {
        self.anchor.saturating_add(self.length.saturating_sub(self.from))
    }
}

/// 番号の間隔と余りで分けた流れの番号の、作った数 `made` 番目。使い切れば `None`。
#[must_use]
pub const fn numbered(made: u32) -> Option<u32> {
    match made.checked_mul(16) {
        Some(spread) => spread.checked_add(4),
        None => None,
    }
}
