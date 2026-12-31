//! ウィンドウの値 (GetWindowLong・GetWindowLongPtr) の幅の計算。

pub mod get;
pub mod set;

pub use sake_num::Halves;

/// LONG の値を、符号で LONG_PTR に伸ばしたもの。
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
