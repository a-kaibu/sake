//! プログラムの番地の幅。kernel32 の状態のうち、ゲストのメモリに欄を持つもの (クリティカルセクション・TLS) と、ヒープの揃えが、これで決まる。

use sake_save::Save;

/// BOOL の真。
pub const TRUE: u32 = 1;
/// BOOL の偽。
pub const FALSE: u32 = 0;

/// 番地の幅の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Word {
    /// 4 バイト (32 ビットのプログラム)。
    Narrow,
    /// 8 バイト (x64 のプログラム)。
    Wide,
}

impl Word {
    /// 幅の全て。
    pub const EACH: [Self; 2] = [Self::Narrow, Self::Wide];

    /// バイト数。
    ///
    /// # 契約
    /// - 後: 4 か 8 @test(the_word_has_two_sizes)
    #[flux_rs::spec(fn(Self) -> u32{len: len == 4 || len == 8})]
    #[must_use]
    pub const fn size(self) -> u32 {
        match self {
            Self::Narrow => 4,
            Self::Wide => 8,
        }
    }

    /// x64 のプログラムの幅か。
    ///
    /// # 契約
    /// - 後: 8 バイトのときだけ真 @test(the_word_has_two_sizes)
    #[must_use]
    pub const fn is_wide(self) -> bool {
        matches!(self, Self::Wide)
    }

    /// 番地 `at` を、この幅でゲストのメモリに書くバイト。
    ///
    /// # 契約
    /// - 後: 幅のバイト数で、下の 4 バイトが番地、上は 0 @test(an_address_fills_the_word)
    #[must_use]
    pub fn address(self, at: u32) -> Vec<u8> {
        let wide = u64::from(at).to_le_bytes();
        match self {
            Self::Narrow => wide.into_iter().take(4).collect(),
            Self::Wide => wide.to_vec(),
        }
    }

    /// 全てのビットが 1 の値。
    ///
    /// # 契約
    /// - 後: 幅いっぱいの -1 @test(the_word_has_two_sizes)
    #[must_use]
    pub const fn ones(self) -> u64 {
        match self {
            Self::Narrow => 0xFFFF_FFFF,
            Self::Wide => u64::MAX,
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Word;

    proptest! {
        /// 語は 4 バイトか 8 バイトで、全てのビットが 1 の値はその幅をちょうど埋める。
        #[test]
        fn the_word_has_two_sizes(wide in any::<bool>()) {
            let word = if wide { Word::Wide } else { Word::Narrow };
            prop_assert_eq!(word.size(), if wide { 8 } else { 4 });
            prop_assert_eq!(word.is_wide(), wide);
            prop_assert_eq!(word.ones().trailing_ones(), word.size().saturating_mul(8));
            prop_assert_eq!(word.ones().count_ones(), word.size().saturating_mul(8));
        }

        /// 番地を書くと幅の長さになり、下の 4 バイトが番地で上は 0。
        #[test]
        fn an_address_fills_the_word(wide in any::<bool>(), at in any::<u32>()) {
            let word = if wide { Word::Wide } else { Word::Narrow };
            let bytes = word.address(at);
            prop_assert_eq!(u32::try_from(bytes.len()).ok(), Some(word.size()));
            prop_assert_eq!(bytes.first_chunk::<4>(), Some(&at.to_le_bytes()));
            prop_assert!(bytes.iter().skip(4).all(|byte| *byte == 0));
        }
    }
}
