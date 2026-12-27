//! far ポインター (セレクター:位置) と、16 ビットのスタックとレジスタの下の語の計算。

#[cfg(test)]
mod tests;

/// セレクターと、その中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FarPointer {
    /// セレクター (上の語)。
    pub selector: u16,
    /// 位置 (下の語)。
    pub offset: u16,
}

impl FarPointer {
    /// 32 ビットの値 (上の語がセレクター) の far ポインター。
    ///
    /// # 契約
    /// - 後: 上の語がセレクター、下の語が位置 @test(a_far_pointer_splits_into_its_words)
    ///
    /// 篩型で絞らない: 値はどれでも
    #[must_use]
    pub const fn from_u32(value: u32) -> Self {
        let [low, high, selector_low, selector_high] = value.to_le_bytes();
        Self { selector: u16::from_le_bytes([selector_low, selector_high]), offset: u16::from_le_bytes([low, high]) }
    }

    /// 32 ビットの値。
    ///
    /// # 契約
    /// - 後: [`FarPointer::from_u32`] の逆 @test(a_far_pointer_splits_into_its_words)
    ///
    /// 篩型で絞らない: 値はどれでも
    #[must_use]
    pub const fn to_u32(self) -> u32 {
        let [low, high] = self.offset.to_le_bytes();
        let [selector_low, selector_high] = self.selector.to_le_bytes();
        u32::from_le_bytes([low, high, selector_low, selector_high])
    }
}

/// 32 ビットの値の下の語。
///
/// # 契約
/// - 後: 下の 16 ビット @test(a_far_pointer_splits_into_its_words)
///
/// 篩型で絞らない: 値はどれでも
#[must_use]
pub const fn low_word(value: u32) -> u32 {
    value & 0xFFFF
}

/// レジスタと、その下の語に入れる値。
#[derive(Clone, Copy, Debug)]
pub struct LowWord {
    /// レジスタの 32 ビットの値。
    pub register: u32,
    /// 下の語に入れる値。
    pub word: u16,
}

/// 下の語だけを入れ替えた 32 ビットの値 (上の語は残る)。
///
/// # 契約
/// - 後: 上の語は `register`、下の語は `word` @test(a_low_word_keeps_the_high_word)
///
/// 篩型で絞らない: 値はどれでも
#[must_use]
pub fn with_low_word(LowWord { register, word }: LowWord) -> u32 {
    register & 0xFFFF_0000 | u32::from(word)
}

/// セグメントの基底と、その中の位置。
#[derive(Clone, Copy, Debug)]
pub struct Linear {
    /// 基底の番地。
    pub base: u32,
    /// 基底からの位置。
    pub offset: u32,
}

/// 基底に位置を足した番地 (32 ビットで回る)。
///
/// # 契約
/// - 後: `base + offset` @test(addresses_wrap_at_32_bits)
///
/// 篩型で絞らない: 値はどれでも
#[must_use]
pub const fn linear(Linear { base, offset }: Linear) -> u32 {
    base.wrapping_add(offset)
}

/// 16 ビットのスタックの位置と、動かすバイト数。
#[derive(Clone, Copy, Debug)]
pub struct Moved {
    /// 今の SP。
    pub sp: u32,
    /// バイト数。
    pub bytes: u32,
}

/// `bytes` を降ろした後の SP (16 ビットで回る)。
///
/// # 契約
/// - 後: `sp + bytes` の下の語 @test(a_stack_pointer_moves_back_after_a_push)
///
/// 篩型で絞らない: 値はどれでも
#[must_use]
pub const fn popped(Moved { sp, bytes }: Moved) -> u32 {
    low_word(sp.wrapping_add(bytes))
}

/// `bytes` を積んだ後の SP (16 ビットで回る)。
///
/// # 契約
/// - 後: `sp - bytes` の下の語 @test(a_stack_pointer_moves_back_after_a_push)
///
/// 篩型で絞らない: 値はどれでも
#[must_use]
pub const fn pushed(Moved { sp, bytes }: Moved) -> u32 {
    low_word(sp.wrapping_sub(bytes))
}

/// 値を積んだ後の SP を語の境界にそろえたもの (写しを置く所)。
///
/// # 契約
/// - 後: [`pushed`] の最下位のビットを落とした値 @test(a_stack_pointer_moves_back_after_a_push)
///
/// 篩型で絞らない: 値はどれでも
#[must_use]
pub const fn pushed_even(moved: Moved) -> u32 {
    pushed(moved) & !1
}
