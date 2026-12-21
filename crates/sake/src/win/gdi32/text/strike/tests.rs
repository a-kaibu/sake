//! 埋め込みのビットマップの読み出しを、別の読み手 (fontTools 4.69) で読んだ値と比べる。

use super::{Bitmap, unpacked};
use crate::win::gdi32::text::sysface::{Face, FontFile};

/// msgothic.ttc を読む (scripts/ci/fonts.sh が target/fonts に置く)。
fn gothic() -> FontFile {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let (_, bytes) = fonts.into_iter().find(|(name, _)| *name == "msgothic.ttc").unwrap();
    FontFile::parse(&bytes).unwrap()
}

/// 面 `face` の文字 `ch` の、em が `ppem` 画素の大きさのビットマップ。
fn letter(file: &FontFile, face: &Face, ppem: u32, ch: char) -> Option<Bitmap> {
    let glyph = face.cmap.iter().find(|(code, _)| *code == u32::from(ch)).unwrap().1;
    file.bitmap(face, ppem, glyph)
}

#[test]
fn every_menu_letter_matches_the_other_reader() {
    // 面ごとの、10 から 22 画素の大きさの、文字ごとの (幅, horiBearingX, horiBearingY, horiAdvance, 点) の FNV-1a。
    const DIGESTS: [[u32; 13]; 3] = [
        [0xd05c4073, 0x58462ce1, 0xbb1fe92f, 0x54d78f20, 0x366c1e9a, 0x68ab9a7c, 0x82694785, 0x61ed9505, 0x01fe9e88, 0xc8f1ed32, 0xb251c6da, 0xedca2d3a, 0x1c5769fb],
        [0x00bf770f, 0xb6b82262, 0xa446a917, 0xf768cb8b, 0x7a8469ec, 0x0394885c, 0x1c453927, 0x93e15b7b, 0x2ea111c0, 0x513c5f08, 0x96a05bde, 0xf05dd28a, 0x576366f2],
        [0xaa0d6626, 0x67b8442d, 0x5d3052aa, 0xdac0dd0d, 0xadcfd260, 0x4ff97380, 0xf2fbf3a0, 0x4d0bd37c, 0xc250ae2f, 0x32009f87, 0x788a9748, 0x00061af4, 0xf9508b94],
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
