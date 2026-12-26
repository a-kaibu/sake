//! ウィンドウの値 (GetWindowLong・GetWindowLongPtr) の幅の計算。

/// 64 ビットの値の、二つの語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Halves {
    /// 下の 32 ビット。
    pub low: u32,
    /// 上の 32 ビット。
    pub high: u32,
}

impl Halves {
    /// 値を語に分ける。
    ///
    /// 篩型で絞らない: 値はどれでも (写すだけ)
    #[must_use]
    pub const fn of(value: u64) -> Self {
        let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
        Self { low: u32::from_le_bytes([a, b, c, d]), high: u32::from_le_bytes([e, f, g, h]) }
    }

    /// 二つの語を並べた値。
    ///
    /// 篩型で絞らない: 値はどれでも (写すだけ)
    #[must_use]
    pub const fn whole(self) -> u64 {
        let ([a, b, c, d], [e, f, g, h]) = (self.low.to_le_bytes(), self.high.to_le_bytes());
        u64::from_le_bytes([a, b, c, d, e, f, g, h])
    }
}

/// LONG の値を、符号で LONG_PTR に伸ばしたもの。
///
/// 篩型で絞らない: 値はどれでも (写すだけ)
#[must_use]
pub const fn sign_extended(value: u32) -> u64 {
    Halves { low: value, high: if value.cast_signed() < 0 { u32::MAX } else { 0 } }.whole()
}

/// 関数が読み書きする幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// LONG (GetWindowLong・SetWindowLong)。
    Long,
    /// LONG_PTR (GetWindowLongPtr・SetWindowLongPtr)。
    LongPtr,
}

impl Reach {
    /// バイト数。
    ///
    /// 篩型で絞らない: 二つの値のどちらか
    #[must_use]
    pub const fn bytes(self) -> usize {
        match self {
            Self::Long => 4,
            Self::LongPtr => 8,
        }
    }
}

/// 追加のバイト `extra` の `offset` からの、幅 `reach` の値を読み、`value` があればその下の `reach` の分で書き換える。読んだ値は前の値を
/// 0 で伸ばしたもの。
///
/// 値が追加のバイトの外にかかれば `None` で、何も変えない。
///
/// 篩型で絞らない: 位置と値はどの値でも (範囲の外は `None`)
pub fn extra_exchanged(extra: &mut [u8], offset: u32, reach: Reach, value: Option<u64>) -> Option<u64> {
    let slot = extra.get_mut(usize::try_from(offset).ok()?..)?.get_mut(..reach.bytes())?;
    let mut old = [0; 8];
    for (to, from) in old.iter_mut().zip(slot.iter()) {
        *to = *from;
    }
    if let Some(value) = value {
        for (to, from) in slot.iter_mut().zip(value.to_le_bytes()) {
            *to = from;
        }
    }
    Some(u64::from_le_bytes(old))
}

#[cfg(test)]
mod tests;
