//! 整数の幅の変換と、語の中の欄の取り出し。
//!
//! `From` は const fn で呼べず Flux も値を追えないので、広げ方と切り詰め方をここ一箇所に置く。

/// 64 ビットの下位 32 ビット。
///
/// # 契約
/// - 後: `value` の下位 32 ビット @test(widths_keep_the_low_bits)
///
/// 篩型で絞らない: ビットの並びの切り詰めで、どの値もありうる
#[must_use]
pub const fn low32(value: u64) -> u32 {
    let [b0, b1, b2, b3, _, _, _, _] = value.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// 32 ビットを 0 拡張する。
///
/// # 契約
/// - 後: `value` を 0 拡張した値 @test(widths_keep_the_low_bits)
///
/// 篩型で絞らない: ビットの並びの広げ方で、どの値もありうる
#[must_use]
pub const fn wide(value: u32) -> u64 {
    let [b0, b1, b2, b3] = value.to_le_bytes();
    u64::from_le_bytes([b0, b1, b2, b3, 0, 0, 0, 0])
}

/// 128 ビットの下位 64 ビット。
///
/// # 契約
/// - 後: `value` の下位 64 ビット @test(widths_keep_the_low_bits)
///
/// 篩型で絞らない: ビットの並びの切り詰めで、どの値もありうる
#[must_use]
pub const fn low64(value: u128) -> u64 {
    let [b0, b1, b2, b3, b4, b5, b6, b7, _, _, _, _, _, _, _, _] = value.to_le_bytes();
    u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7])
}

/// 64 ビットを 128 ビットへ 0 拡張する。
///
/// # 契約
/// - 後: `value` を 0 拡張した値 @test(widths_keep_the_low_bits)
///
/// 篩型で絞らない: ビットの並びの広げ方で、どの値もありうる
#[must_use]
pub const fn wide128(value: u64) -> u128 {
    let [b0, b1, b2, b3, b4, b5, b6, b7] = value.to_le_bytes();
    u128::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7, 0, 0, 0, 0, 0, 0, 0, 0])
}

/// 64 ビットを 128 ビットへ符号拡張する。
///
/// # 契約
/// - 後: `value` を符号つきの数として広げた値 (2 の補数) @test(widths_keep_the_low_bits)
///
/// 篩型で絞らない: ビットの並びの広げ方で、どの値もありうる
#[must_use]
pub(crate) const fn signed128(value: u64) -> u128 {
    wide128(value).wrapping_shl(64).cast_signed().wrapping_shr(64).cast_unsigned()
}

/// `value` の下位 `bits` ビットを符号つきとして 64 ビットへ広げる。
///
/// # 契約
/// - 前: `bits` は 1 から 64 @flux
/// - 後: 下位 `bits` ビットの符号つきの値 (2 の補数) @test(sign_extension_copies_the_top_bit)
///
/// 篩型で絞らない: 値はビットの並びで、広げた結果はどの値もありうる
#[flux_rs::spec(fn(value: u64, bits: u32{1 <= bits && bits <= 64}) -> u64)]
#[must_use]
pub const fn sign_extend(value: u64, bits: u32) -> u64 {
    let unused = 64u32.wrapping_sub(bits);
    value.wrapping_shl(unused).cast_signed().wrapping_shr(unused).cast_unsigned()
}

/// 下位 `count` ビットが 1 のマスク (64 以上なら全て 1)。
///
/// # 契約
/// - 後: 下位 `count` ビットが 1 で、他が 0 の値 @test(masks_have_exactly_the_asked_bits)
///
/// 篩型で絞らない: マスクはビットの並びで、値の範囲に意味は無い
#[must_use]
pub const fn ones(count: u32) -> u64 {
    match 1u64.checked_shl(count) {
        Some(bit) => bit.wrapping_sub(1),
        None => u64::MAX,
    }
}

/// 命令の語 `word` の、ビット `low` から 5 ビットの欄 (レジスタの番号)。
///
/// # 契約
/// - 後: ビット `low` から 5 ビットの値 (0 から 31) @flux @test(fields_come_from_their_bit_positions)
#[flux_rs::spec(fn(word: u32, low: u32) -> u8{v: v < 32})]
#[must_use]
pub const fn field5(word: u32, low: u32) -> u8 {
    word.wrapping_shr(low).to_le_bytes()[0] % 32
}

/// 命令の語 `word` の、ビット `low` から `count` ビット。
///
/// # 契約
/// - 後: ビット `low` から `count` ビットの値 @test(fields_come_from_their_bit_positions)
///
/// 篩型で絞らない: 欄の値は語のビットそのもので、範囲は `count` のビット演算で決まる
#[must_use]
pub const fn field(word: u32, low: u32, count: u32) -> u32 {
    word.wrapping_shr(low) & low32(ones(count))
}

/// 命令の語 `word` のビット `at` が 1 か。
///
/// # 契約
/// - 後: ビット `at` が 1 なら `true` @test(fields_come_from_their_bit_positions)
///
/// 篩型で絞らない: 語はビットの並びで、位置は 32 を法とする
#[must_use]
pub const fn flag(word: u32, at: u32) -> bool {
    word.wrapping_shr(at) & 1 != 0
}

/// 命令の語 `word` の、ビット `low` から `count` ビットを符号つきで 64 ビットへ広げた値。
///
/// # 契約
/// - 前: `count` は 1 から 64 @flux
/// - 後: 欄の符号つきの値 (2 の補数) @test(fields_come_from_their_bit_positions)
///
/// 篩型で絞らない: 欄の値は語のビットそのもので、どの値もありうる
#[flux_rs::spec(fn(word: u32, low: u32, count: u32{1 <= count && count <= 64}) -> u64)]
#[must_use]
pub const fn signed_field(word: u32, low: u32, count: u32) -> u64 {
    sign_extend(wide(field(word, low, count)), count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// 欄はビットごとに元の語の同じ場所から来て、符号の拡張は欄の最上位のビットを上へ並べる。
        #[test]
        fn fields_match_their_bits(word: u32, low in 0u32..32, count in 0u32..=32) {
            let taken = field(word, low, count);
            for at in 0..32 {
                let from = low.saturating_add(at);
                prop_assert_eq!(flag(taken, at), at < count && from < 32 && word & 1u32.unbounded_shl(from) != 0);
            }
        }

        #[test]
        fn sign_extension_matches_its_bits(value: u64, bits in 1u32..=64) {
            let top = bits.saturating_sub(1);
            for at in 0..64 {
                prop_assert_eq!(sign_extend(value, bits) >> at & 1, value >> at.min(top) & 1);
            }
        }
    }

    #[test]
    fn widths_keep_the_low_bits() {
        assert_eq!(low32(0x0123_4567_89AB_CDEF), 0x89AB_CDEF);
        assert_eq!(wide(0x89AB_CDEF), 0x89AB_CDEF);
        assert_eq!(low64(0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210), 0xFEDC_BA98_7654_3210);
        assert_eq!(wide128(0xFEDC_BA98_7654_3210), 0xFEDC_BA98_7654_3210);
        assert_eq!(signed128(0xFEDC_BA98_7654_3210), 0xFFFF_FFFF_FFFF_FFFF_FEDC_BA98_7654_3210);
        assert_eq!(signed128(0x7EDC_BA98_7654_3210), 0x7EDC_BA98_7654_3210);
    }

    #[test]
    fn sign_extension_copies_the_top_bit() {
        assert_eq!(sign_extend(0x80, 8), 0xFFFF_FFFF_FFFF_FF80);
        assert_eq!(sign_extend(0xFF7F, 8), 0x7F);
        assert_eq!(sign_extend(1, 1), u64::MAX);
        assert_eq!(sign_extend(0x8000_0000_0000_0000, 64), 0x8000_0000_0000_0000);
    }

    #[test]
    fn masks_have_exactly_the_asked_bits() {
        for count in 0..=64 {
            assert_eq!(ones(count).count_ones(), count);
            assert_eq!(ones(count).trailing_ones(), count);
        }
        assert_eq!(ones(65), u64::MAX);
    }

    #[test]
    fn fields_come_from_their_bit_positions() {
        let word = 0b1010_0000_0000_0000_0000_0011_1010_0001;
        assert_eq!(field5(word, 5), 0b11101);
        assert_eq!(field5(word, 0), 1);
        assert_eq!(field(word, 28, 4), 0b1010);
        assert_eq!(field(word, 0, 32), word);
        assert!(flag(word, 31) && !flag(word, 30));
        assert_eq!(signed_field(word, 28, 4), 0xFFFF_FFFF_FFFF_FFFA);
        assert_eq!(signed_field(word, 0, 6), 0xFFFF_FFFF_FFFF_FFE1);
    }
}
