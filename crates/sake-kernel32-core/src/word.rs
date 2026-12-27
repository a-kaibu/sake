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
    #[save(1)]
    Narrow,
    /// 8 バイト (x64 のプログラム)。
    #[save(2)]
    Wide,
}

impl Word {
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
            prop_assert_eq!(word.ones().trailing_ones(), word.size().saturating_mul(8));
            prop_assert_eq!(word.ones().count_ones(), word.size().saturating_mul(8));
        }
    }
}
