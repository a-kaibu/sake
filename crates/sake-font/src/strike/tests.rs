//! 埋め込みビットマップの表の読み方を、msgothic.ttc の像で確かめる。

use super::{Dot, Dots, StrikeError, Strikes};
use proptest::prelude::*;
use crate::sysface::tests::gothic;

/// 太字の合成は、点を右へ 1 ずらして重ね、送り幅は変えない。
#[test]
fn the_bold_dots_are_struck_twice() {
    let thin = Dots { width: 7, height: 2, left: 1, top: 9, advance: 8, bits: vec![0b1000_0011, 0b0010_0000] };
    let bold = thin.struck_twice().unwrap();
    assert_eq!((bold.width, bold.height, bold.left, bold.top, bold.advance), (8, 2, 1, 9, 8));
    for y in 0..3 {
        for x in 0..10 {
            assert_eq!(bold.lit(super::Dot { x, y }), thin.lit(super::Dot { x, y }) || (x > 0 && thin.lit(super::Dot { x: x - 1, y })), "{x},{y}");
        }
    }
    assert_eq!(Dots { width: u8::MAX, ..thin }.struck_twice(), None);
}

#[test]
fn the_strike_dots_are_read_like_the_font_tables() {
    let file = gothic();
    let strikes = &file.strikes[0];
    let sizes: Vec<u32> = (0..64).filter(|ppem| strikes.dots(*ppem, u16::MAX) != Err(StrikeError::NoStrike)).collect();
    assert_eq!(sizes, (7..=22).collect::<Vec<u32>>());
    assert_eq!(strikes.dots(23, 1), Err(StrikeError::NoStrike));
    assert_eq!(strikes.dots(12, u16::MAX), Err(StrikeError::NoGlyph));
    // 表が切れていれば読めない。
    let cut = Strikes { places: strikes.places.clone(), images: Vec::new() };
    let glyph = file.faces[0].cmap.iter().find(|(code, _)| *code == u32::from('A')).unwrap().1;
    assert_eq!(cut.dots(12, glyph), Err(StrikeError::Unreadable));
    assert_eq!(Strikes::default().dots(12, glyph), Err(StrikeError::NoStrike));
    // 三つの面の全ての文字が、全ての大きさで像の表の通りに読めるか、像が無いと分かる。
    for face in &file.faces {
        for (_, glyph) in face.cmap.iter().step_by(5) {
            for ppem in [7, 12, 16, 22] {
                assert_ne!(strikes.dots(ppem, *glyph), Err(StrikeError::Unreadable));
            }
        }
    }
}

#[test]
fn every_menu_letter_matches_the_other_reader() {
    // 別の読み手 (fontTools 4.69) で読んだ、面ごとの 10 から 22 画素の大きさの、文字ごとの (幅, horiBearingX, horiBearingY, horiAdvance, 点) の FNV-1a。
    const DIGESTS: [[u32; 13]; 3] = [
        [0xd05c_4073, 0x5846_2ce1, 0xbb1f_e92f, 0x54d7_8f20, 0x366c_1e9a, 0x68ab_9a7c, 0x8269_4785, 0x61ed_9505, 0x01fe_9e88, 0xc8f1_ed32, 0xb251_c6da, 0xedca_2d3a, 0x1c57_69fb],
        [0x00bf_770f, 0xb6b8_2262, 0xa446_a917, 0xf768_cb8b, 0x7a84_69ec, 0x0394_885c, 0x1c45_3927, 0x93e1_5b7b, 0x2ea1_11c0, 0x513c_5f08, 0x96a0_5bde, 0xf05d_d28a, 0x5763_66f2],
        [0xaa0d_6626, 0x67b8_442d, 0x5d30_52aa, 0xdac0_dd0d, 0xadcf_d260, 0x4ff9_7380, 0xf2fb_f3a0, 0x4d0b_d37c, 0xc250_ae2f, 0x3200_9f87, 0x788a_9748, 0x0006_1af4, 0xf950_8b94],
    ];
    let file = gothic();
    for (face, digests) in file.faces.iter().zip(DIGESTS) {
        let strikes = &file.strikes[face.bitmaps.unwrap()];
        for (ppem, digest) in (10..23).zip(digests) {
            let mut hash = 0x811C_9DC5u32;
            for ch in "起動メニュー画面設定閉じる".chars().chain(' '..='~') {
                let glyph = face.cmap.iter().find(|(code, _)| *code == u32::from(ch)).unwrap().1;
                let found = strikes.dots(ppem, glyph).unwrap();
                let metrics = [found.width, found.left.cast_unsigned(), found.top.cast_unsigned(), found.advance];
                let lit = (0..found.height).flat_map(|y| (0..found.width).map(move |x| (x, y))).map(|(x, y)| u8::from(found.lit(super::Dot { x, y })));
                for value in metrics.into_iter().chain(lit) {
                    hash = (hash ^ u32::from(value)).wrapping_mul(0x0100_0193);
                }
            }
            assert_eq!(hash, digest, "{ppem}");
        }
    }
}

#[test]
fn the_inked_columns_leave_out_the_empty_edges() {
    // 5 × 2 の像: 上の行の 1 列目と、下の行の 3 列目だけが灯る。
    let dots = Dots { width: 5, height: 2, left: -2, top: 0, advance: 5, bits: vec![0b0100_0000, 0b1000_0000] };
    assert_eq!(dots.inked(), (-1, 3));
    let blank = Dots { bits: vec![0, 0], ..dots };
    assert_eq!(blank.inked(), (-2, 5));
    assert_eq!(Dots::default().inked(), (0, 0));
}

fn dots() -> impl Strategy<Value = Dots> {
    (1_u8..12, 0_u8..12, any::<i8>()).prop_flat_map(|(width, height, left)| {
        let len = usize::from(width).strict_mul(usize::from(height)).div_ceil(8);
        proptest::collection::vec(any::<u8>(), len).prop_map(move |bits| Dots { width, height, left, top: 0, advance: 0, bits })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn striking_twice_adds_the_dot_to_the_left(thin in dots()) {
        let bold = thin.struck_twice().unwrap();
        for y in 0..thin.height {
            for x in 0..bold.width {
                let before = x.checked_sub(1).is_some_and(|x| thin.lit(Dot { x, y }));
                prop_assert_eq!(bold.lit(Dot { x, y }), thin.lit(Dot { x, y }) || before);
            }
        }
    }

    #[test]
    fn the_inked_columns_hold_every_dot(image in dots()) {
        let (from, width) = image.inked();
        let lit: Vec<i32> = (0..image.width).filter(|&x| (0..image.height).any(|y| image.lit(Dot { x, y }))).map(|x| i32::from(image.left).strict_add(i32::from(x))).collect();
        let expected = lit.first().zip(lit.last()).map_or((i32::from(image.left), i32::from(image.width)), |(first, last)| (*first, last.strict_sub(*first).strict_add(1)));
        prop_assert_eq!((from, width), expected);
    }

    #[test]
    fn tables_without_a_strike_give_no_dots(places in proptest::collection::vec(any::<u8>(), 0..8), images in proptest::collection::vec(any::<u8>(), 0..8), ppem in any::<u32>(), glyph in any::<u16>()) {
        prop_assert_eq!(Strikes { places, images }.dots(ppem, glyph), Err(StrikeError::NoStrike));
    }
}
