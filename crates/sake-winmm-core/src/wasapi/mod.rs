//! WASAPI の計算: 音の形式 ([`format`])、用意の受け方 ([`request`])、変換する流れの数え方 ([`convert`])、共有モードの出力の流れ ([`stream`]) と知らせの時計 ([`beat`])。

pub mod audio;
pub mod beat;
pub mod calls;
pub mod convert;
pub mod endpoint;
pub mod format;
pub mod objects;
pub mod request;
pub mod stream;

/// 二つの 32 ビットの引数で渡る 64 ビットの値 (REFERENCE_TIME)。
#[derive(Clone, Copy, Debug)]
pub struct Halves {
    /// 下の 32 ビット。
    pub low: u32,
    /// 上の 32 ビット。
    pub high: u32,
}

impl Halves {
    /// 64 ビットの値 `value` の下の語と上の語。
    ///
    /// # 契約
    /// - 後: [`Halves::joined`] の逆 @test(halves_join_into_the_wide_value)
    #[must_use]
    pub const fn of(value: u64) -> Self {
        Self { low: sake_num::low_word(value), high: sake_num::low_word(value >> 32) }
    }

    /// 64 ビットの値。
    ///
    /// # 契約
    /// - 後: 下の語と上の語を並べた値 @test(halves_join_into_the_wide_value)
    #[must_use]
    pub fn joined(self) -> u64 {
        u64::from(self.low) | (u64::from(self.high) << 32)
    }
}

#[cfg(test)]
mod tests {
    use super::Halves;

    proptest::proptest! {
        #[test]
        fn halves_join_into_the_wide_value(value: u64) {
            let [b0, b1, b2, b3, b4, b5, b6, b7] = value.to_le_bytes();
            let halves = Halves { low: u32::from_le_bytes([b0, b1, b2, b3]), high: u32::from_le_bytes([b4, b5, b6, b7]) };
            proptest::prop_assert_eq!(halves.joined(), value);
            let of = Halves::of(value);
            proptest::prop_assert_eq!((of.low, of.high), (halves.low, halves.high));
        }
    }
}
