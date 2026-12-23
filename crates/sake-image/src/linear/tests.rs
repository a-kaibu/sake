//! 灰色の計算の試験: 全ての 8 ビットの色の答えを、Windows の全ての答えの指紋と比べる。

use super::{Curve, color_word, gray_word};

/// FNV-1a の一歩。
fn hashed(hash: u64, byte: u8) -> u64 {
    (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
}

/// 全ての 2^24 色 (赤・緑・青の順) の 8 ビットの灰色を、Windows の 24bppBGR から 8bppGray への変換の全ての答えと比べる。
#[test]
fn bytes_and_words_match_the_measured_grays() {
    let curve = Curve::new();
    let mut hash = 0xcbf2_9ce4_8422_2325;
    for color in 0..1_u32 << 24 {
        let [b, g, r, _] = color.to_le_bytes();
        hash = hashed(hash, curve.gray(r, g, b));
    }
    assert_eq!(hash, 0xd239_e34e_bb1e_0e4f);
    // 16 ビットの灰色は、三色の一つだけを動かした値を比べる。
    let word = |value: u8| u16::from_le_bytes([value, value]);
    let mut hash = 0xcbf2_9ce4_8422_2325;
    for value in 0..=255 {
        for [r, g, b] in [[value, 0, 0], [0, value, 0], [0, 0, value], [value, 255 - value, 128]] {
            for byte in gray_word(word(r), word(g), word(b)).to_le_bytes() {
                hash = hashed(hash, byte);
            }
        }
    }
    assert_eq!(hash, 0x9d91_21bf_c93c_3a65);
}

/// 灰色の語は線形の値を通って、変わらないか 1 だけ動く。
#[test]
fn gray_words_pass_through_light() {
    assert_eq!([0, 1, 255, 256, 257, 32_767, 65_535].map(color_word), [0, 1, 254, 255, 257, 32_766, 65_535]);
}

/// 16 ビットの灰色の 8 ビットの値は、257 倍の値では元の値で、間では一度だけ上がる。
#[test]
fn gray_words_narrow_at_the_measured_steps() {
    let curve = Curve::new();
    let mut last = 0;
    for word in 0..=u16::MAX {
        let byte = curve.byte_of_word(word);
        assert!(byte == last || byte == last + 1);
        if word % 257 == 0 {
            assert_eq!(u16::from(byte) * 257, word);
        }
        last = byte;
    }
    assert_eq!(last, 255);
}
