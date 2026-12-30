//! 64 ビットの値と、二つの語。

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
    #[must_use]
    pub const fn of(value: u64) -> Self {
        let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
        Self { low: u32::from_le_bytes([a, b, c, d]), high: u32::from_le_bytes([e, f, g, h]) }
    }

    /// 二つの語を並べた値。
    ///
    /// # 契約
    /// - 後: `low` が下の 32 ビット、`high` が上の 32 ビット @test(halves::tests::a_value_and_its_halves_name_each_other)
    #[must_use]
    pub const fn whole(self) -> u64 {
        let ([a, b, c, d], [e, f, g, h]) = (self.low.to_le_bytes(), self.high.to_le_bytes());
        u64::from_le_bytes([a, b, c, d, e, f, g, h])
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Halves;

    proptest! {
        #[test]
        fn a_value_and_its_halves_name_each_other(value in any::<u64>()) {
            let halves = Halves::of(value);
            prop_assert_eq!(halves.whole(), value);
            prop_assert_eq!(u64::from(halves.low) | u64::from(halves.high) << 32, value);
        }
    }
}
