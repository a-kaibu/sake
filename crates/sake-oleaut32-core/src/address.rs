//! ゲストの番地を進める計算。

/// 番地 `base` から `by` バイト後ろ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shifted {
    /// 初めの番地。
    pub base: u32,
    /// 進めるバイトの数。
    pub by: u32,
}

impl Shifted {
    /// 進めた番地 (32 ビットで折り返す)。
    #[must_use]
    pub const fn address(self) -> u32 {
        self.base.wrapping_add(self.by)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Shifted;

    proptest! {
        #[test]
        fn a_shifted_address_wraps_at_32_bits(base: u32, by: u32) {
            let wide = u64::from(base).saturating_add(u64::from(by)) & u64::from(u32::MAX);
            prop_assert_eq!(u64::from(Shifted { base, by }.address()), wide);
        }
    }
}
