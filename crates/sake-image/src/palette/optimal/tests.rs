//! 絵の色から選ぶパレットの試験。

use super::Census;
use super::super::tests::mark;

/// 測定用のゲスト (guest/wicoptimal.c) の slope と同じ、64x48 の滑らかな絵を数えたもの。
fn slope() -> Census {
    let mut census = Census::default();
    for y in 0..48_u32 {
        let mut row = Vec::new();
        for x in 0..64_u32 {
            row.extend([(x.wrapping_add(y), 112), (y, 48), (x, 64)].map(|(at, whole)| u8::try_from(at.wrapping_mul(255).div_euclid(whole)).unwrap()));
            row.push(0xff);
        }
        census.count_row(&row);
    }
    census
}

/// 入り切る色は、初めて出た順にそのまま入る。絵の透明度は見ず、透明な色は終わりに足す。
#[test]
fn optimal_palettes_hold_few_colors_as_they_are() {
    let mut census = Census::default();
    assert_eq!(census.palette(2, false).unwrap().colors(), [0_u32; 0]);
    census.count_row(&[3, 2, 1, 0, 9, 9, 9, 7, 3, 2, 1, 255, 5, 5]);
    let shown = [0xff01_0203_u32, 0xff09_0909];
    assert_eq!(census.palette(2, false).unwrap().colors(), shown);
    assert_eq!(census.palette(3, true).unwrap().colors(), [shown[0], shown[1], 0]);
    assert_eq!(census.palette(300, false).unwrap().kind(), None);
    let mut many = Census::default();
    for color in 0..256_u32 {
        many.count_row(&(color * 0x01_0101).to_le_bytes());
    }
    assert_eq!(many.palette(256, false).unwrap().colors().len(), 256);
    assert_eq!(many.palette(256, false).unwrap().colors().last(), Some(&0xffff_ffff));
    // 257 色以上のパレットは無い。
    assert_eq!(many.palette(257, true), None);
}

/// 入り切らない色は、長さと重みの積の最も大きい辺から切る。
#[test]
fn optimal_palettes_cut_the_heaviest_side() {
    let census = slope();
    assert_eq!(census.palette(4, false).unwrap().colors(), [0xff3a_3a73_u32, 0xffbd_3a7b, 0xff3a_bd7b, 0xffbd_bd84]);
    let measured = [
        (2, false, 0xe7d2_6f60),
        (3, true, 0x127b_7ca0),
        (16, false, 0x0fb3_7953),
        (16, true, 0x1b6a_0118),
        (255, true, 0xcc3c_f73c),
        (256, false, 0x47a4_0b78),
        (256, true, 0x541f_795e),
    ];
    for (count, transparent, hash) in measured {
        assert_eq!(mark(&census.palette(count, transparent).unwrap()), (count, hash), "{count} {transparent}");
    }
}

proptest::proptest! {
    /// 選んだパレットは頼んだ数を超えず、透明を頼めば終わりが透明な黒。
    #[test]
    fn optimal_palettes_hold_no_more_than_asked(pixels in proptest::collection::vec(proptest::num::u8::ANY, 0..2048), count in 2_usize..300, transparent: bool) {
        let mut census = Census::default();
        census.count_row(&pixels);
        let Some(palette) = census.palette(count, transparent) else { return Ok(()) };
        proptest::prop_assert!(palette.colors().len() <= count);
        proptest::prop_assert_eq!(palette.colors().last() == Some(&0), transparent);
    }
}
