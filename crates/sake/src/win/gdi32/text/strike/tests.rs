//! 埋め込みのビットマップの読み出しを、別の読み手 (fontTools 4.69) で読んだ値と比べる。

use super::{Bitmap, unpacked};
use crate::win::gdi32::text::sysface::{Face, FontFile, tests::gothic};

/// 面 `face` の文字 `ch` の、em が `ppem` 画素の大きさのビットマップ。
fn letter(file: &FontFile, face: &Face, ppem: u32, ch: char) -> Option<Bitmap> {
    let glyph = face.cmap.iter().find(|(code, _)| *code == u32::from(ch)).unwrap().1;
    file.bitmap(face, ppem, glyph)
}

#[test]
fn every_menu_letter_matches_the_other_reader() {
    // 面ごとの、10 から 22 画素の大きさの、文字ごとの (幅, horiBearingX, horiBearingY, horiAdvance, 点) の FNV-1a。
    const DIGESTS: [[u32; 13]; 3] = [
        [0xd05c_4073, 0x5846_2ce1, 0xbb1f_e92f, 0x54d7_8f20, 0x366c_1e9a, 0x68ab_9a7c, 0x8269_4785, 0x61ed_9505, 0x01fe_9e88, 0xc8f1_ed32, 0xb251_c6da, 0xedca_2d3a, 0x1c57_69fb],
        [0x00bf_770f, 0xb6b8_2262, 0xa446_a917, 0xf768_cb8b, 0x7a84_69ec, 0x0394_885c, 0x1c45_3927, 0x93e1_5b7b, 0x2ea1_11c0, 0x513c_5f08, 0x96a0_5bde, 0xf05d_d28a, 0x5763_66f2],
        [0xaa0d_6626, 0x67b8_442d, 0x5d30_52aa, 0xdac0_dd0d, 0xadcf_d260, 0x4ff9_7380, 0xf2fb_f3a0, 0x4d0b_d37c, 0xc250_ae2f, 0x3200_9f87, 0x788a_9748, 0x0006_1af4, 0xf950_8b94],
    ];
    let file = gothic();
    for (face, digests) in file.faces.iter().zip(DIGESTS) {
        for (ppem, digest) in (10..23).zip(digests) {
            let mut hash = 0x811C_9DC5u32;
            for ch in "起動メニュー画面設定閉じる".chars().chain(' '..='~') {
                let found = letter(&file, face, ppem, ch).unwrap();
                let metrics = [found.width, found.left.cast_unsigned(), found.above.cast_unsigned(), found.advance];
                for value in metrics.into_iter().chain(found.dots.into_iter().map(u8::from)) {
                    hash = (hash ^ u32::from(value)).wrapping_mul(0x0100_0193);
                }
            }
            assert_eq!(hash, digest, "{ppem}");
        }
    }
}

#[test]
fn the_letters_without_a_bitmap_are_refused() {
    let file = gothic();
    // 9 画素までは等幅の仮名だけ、23 画素からは無い。
    let [fixed, proportional, _] = file.faces.as_slice() else { panic!("三つの面") };
    assert!(letter(&file, fixed, 9, 'を').is_some());
    assert_eq!(letter(&file, proportional, 9, 'を'), None);
    assert_eq!(letter(&file, fixed, 9, '起'), None);
    assert_eq!(letter(&file, fixed, 23, '起'), None);
}

#[test]
fn the_dots_are_packed_across_rows() {
    let metrics = [2, 3, 0xFF, 5, 7, 0, 0, 0];
    let read = unpacked(&metrics, &[0b1010_1100]).unwrap();
    assert_eq!(read, Bitmap { width: 3, left: -1, above: 5, advance: 7, dots: vec![true, false, true, false, true, true] });
    assert_eq!(unpacked(&metrics, &[]), None);
    assert_eq!(unpacked(&metrics[..7], &[0]), None);
}
